//! FFmpeg as Rust sees it: its functions in [`ffi`], made once from the headers of 9.1 with `media/wrapper.h`, and owners for what they give, which free
//! it by themselves. Whoever needs more than these covers offer calls `ffi` with [`Packet::as_ptr`] and the like.

#[allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, unused_imports, unnecessary_transmutes, unsafe_op_in_unsafe_fn,
    improper_ctypes)]
#[allow(clippy::all)]
pub mod ffi;
mod aes;
mod codec;
mod format;
mod owners;

pub use codec::{CodecContext, Given};
pub use format::{FormatContext, Index, Opens, Reads};
pub use owners::{BufferRef, Dictionary, Frame, Packet, Parameters};

use std::ffi::{CStr, c_char, c_int, c_void};

pub use ffi::AVCodecID::Type as CodecId;
pub use ffi::AVRational;

use crate::values::{Fault, Seconds};

// What the headers make with sums, which isn't in `ffi`.

const fn tag(letters: &[u8; 4]) -> c_int { -((letters[0] as u32 | (letters[1] as u32) << 8 | (letters[2] as u32) << 16 | (letters[3] as u32) << 24) as c_int) }
pub const ENDED: c_int = tag(b"EOF ");
/// Somebody wanted it to stop.
pub const STOPPED: c_int = tag(b"EXIT");
pub const BROKEN_DATA: c_int = tag(b"INDA");
pub const PATCH_WELCOME: c_int = tag(b"PAWE");
pub const NO_DECODER: c_int = tag(b"\xF8DEC");
pub const NOT_FOUND: c_int = tag(b"\xF8404");
/// It has to be given more before something comes out, or something has to be taken before it can be given more.
pub const AGAIN: c_int = -11;
pub const NO_MEMORY: c_int = -12;
pub const NOT_VALID: c_int = -22;
pub const IO: c_int = -5;
/// Where a time isn't known.
pub const NO_TIME: i64 = i64::MIN;

/// What FFmpeg has to say about one of its numbers.
pub fn words(error: c_int) -> String {
    let mut text = [0 as c_char; 128];
    // SAFETY: it writes no more than so many letters, and always ends them with a zero.
    unsafe {
        ffi::av_strerror(error, text.as_mut_ptr(), text.len());
        CStr::from_ptr(text.as_ptr()).to_string_lossy().into_owned()
    }
}

/// An error of FFmpeg's, or what it said if that is none.
pub fn check(answer: c_int) -> Result<c_int, c_int> { if answer < 0 { Err(answer) } else { Ok(answer) } }

/// What kind of fault a number of FFmpeg's is.
pub fn fault(error: c_int, doing: &str) -> Fault {
    match error {
        STOPPED => Fault::Stopped,
        BROKEN_DATA | PATCH_WELCOME | ENDED => Fault::Unreadable(format!("{doing}: {}", words(error))),
        NO_DECODER => Fault::Unknown(format!("{doing}: {}", words(error))),
        _ => Fault::Other(format!("{doing}: {}", words(error))),
    }
}

/// Has to be called once, before anything else of FFmpeg's: whether the libraries beside the app are those it was made for, as anybody may replace them. Says
/// what they log in our own log from then on.
pub fn is_ready() -> Result<(), Fault> {
    static READY: std::sync::OnceLock<Result<(), Fault>> = std::sync::OnceLock::new();
    READY.get_or_init(|| {
        // SAFETY: they only give a number.
        let found = unsafe { [ffi::avcodec_version() >> 16, ffi::avformat_version() >> 16, ffi::avutil_version() >> 16] };
        let wanted = [ffi::LIBAVCODEC_VERSION_MAJOR, ffi::LIBAVFORMAT_VERSION_MAJOR, ffi::LIBAVUTIL_VERSION_MAJOR];
        if found != wanted { return Err(Fault::Other(format!("the FFmpeg beside the app is {found:?} and has to be {wanted:?}"))) }
        // SAFETY: `log_line` keeps to what the callback may do: any thread, any time.
        unsafe {
            ffi::av_log_set_level(if log::log_enabled!(target: "ffmpeg", log::Level::Debug) { ffi::AV_LOG_VERBOSE as c_int } else {
                ffi::AV_LOG_WARNING as c_int });
            ffi::av_log_set_callback(Some(log_line));
        }
        Ok(())
    }).clone()
}

// `list` is an array of one on Linux and a pointer on Windows. Both are handed on as a pointer, and nobody looks at it here.
unsafe extern "C" fn log_line(who: *mut c_void, level: c_int, format: *const c_char, list: ffi::va_list) {
    // SAFETY: as FFmpeg's own callback does it, with room for one line.
    unsafe {
        if level > ffi::av_log_get_level() { return }
        let level = if level <= ffi::AV_LOG_ERROR as c_int { log::Level::Warn } else if level <= ffi::AV_LOG_WARNING as c_int { log::Level::Info } else {
            log::Level::Debug };
        if !log::log_enabled!(target: "ffmpeg", level) { return }
        let (mut line, mut prefix) = ([0 as c_char; 512], 1);
        ffi::av_log_format_line2(who, level as c_int, format, list, line.as_mut_ptr(), line.len() as c_int, &mut prefix);
        let line = CStr::from_ptr(line.as_ptr()).to_string_lossy();
        // Addresses have the viewer's keys in them.
        if line.contains("://") { return }
        log::log!(target: "ffmpeg", level, "{}", line.trim_end());
    }
}

/// So much of a second. 0 for what makes no sense.
pub fn number(of: AVRational) -> f64 { if of.den == 0 { 0.0 } else { of.num as f64 / of.den as f64 } }

/// The kinds of streams that matter to a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind { Picture, Sound, Words, /// A font, for example.
    File, Other }

/// What a file says about a stream besides its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub is_default: bool, pub is_forced: bool, pub is_original: bool, pub is_dub: bool, pub is_comment: bool,
    /// For people who don't hear well, and for those who don't see well.
    pub for_deaf: bool, pub for_blind: bool,
    pub is_lyrics: bool, pub is_karaoke: bool,
    /// The film's poster, or small pictures of it. Not the film.
    pub is_cover: bool,
}

/// One stream of a film, with all that opening a decoder for it takes. Cheap to clone, and any thread may have it.
#[derive(Clone, Debug)]
pub struct Stream {
    /// Its place among the file's streams, as in [`crate::values::Packet::stream`].
    pub index: usize,
    /// The number that the file itself gives it.
    pub id: i64,
    pub kind: Kind,
    pub setup: Parameters,
    /// What one step in its packets' own times (`pts`, `dts`) is. Those begin with the film at 0 as well, so that a decoder's times need no more than
    /// [`Stream::seconds`].
    pub time_base: AVRational,
    /// As the file writes it, such as "ger" or "pt-BR". Empty if it says nothing.
    pub language: String,
    pub name: String,
    pub flags: Flags,
    /// Pictures in a second. 0 if nobody knows.
    pub fps: f64,
    /// How wide a dot is for its height. 1 if nobody knows.
    pub dot: f64,
    /// In bits a second. 0 if nobody knows.
    pub bit_rate: i64,
    /// Where the second layer of Dolby Vision is a stream of its own (profile 7 in MP4 and TS): the stream that it belongs to.
    pub second_layer_of: Option<usize>,
}
impl Stream {
    pub fn codec(&self) -> CodecId { self.setup.raw().codec_id }
    /// As FFmpeg calls it, such as "hevc".
    pub fn codec_name(&self) -> &'static str { codec_name(self.codec()) }
    /// Which kind of that codec, such as "DTS-HD MA" or "Dolby TrueHD + Dolby Atmos". Empty if nobody knows.
    pub fn profile_name(&self) -> &'static str {
        let raw = self.setup.raw();
        // SAFETY: it gives null, or a text that stays for good, whatever the numbers are.
        unsafe { ffi::avcodec_profile_name(raw.codec_id, raw.profile).as_ref().map_or("", |name| CStr::from_ptr(name).to_str().unwrap_or("")) }
    }
    /// How many places the sound has. 0 for everything else, and if nobody knows.
    pub fn channels(&self) -> u32 { u32::try_from(self.setup.raw().ch_layout.nb_channels).unwrap_or(0) }
    /// What a decoder has to know before the first packet.
    pub fn extra(&self) -> &[u8] { self.setup.extra() }
    /// The film's moment of a time in [`Stream::time_base`].
    pub fn seconds(&self, time: i64) -> Option<Seconds> { (time != NO_TIME).then(|| time as f64 * number(self.time_base)) }
}

pub fn codec_name(codec: CodecId) -> &'static str {
    // SAFETY: it gives a text that stays for good, whatever the number is.
    unsafe { CStr::from_ptr(ffi::avcodec_get_name(codec)) }.to_str().unwrap_or("unknown")
}

/// A text of FFmpeg's. Empty for none.
///
/// # Safety
/// It has to be null, or to end with a zero.
pub(crate) unsafe fn text(from: *const c_char) -> String {
    if from.is_null() { String::new() } else { unsafe { CStr::from_ptr(from) }.to_string_lossy().into_owned() }
}

#[cfg(test)]
mod tests;
