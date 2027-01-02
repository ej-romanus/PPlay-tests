//! What opens a film and takes it apart, reading through us instead of through FFmpeg's own ways to files and servers.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{NonNull, null, null_mut};

use super::aes::Unlocked;
use super::ffi::{self, AVDiscard};
use super::owners::{entries, look_up};
use super::{Dictionary, ENDED, IO, Parameters, NO_MEMORY, NOT_VALID, Packet, STOPPED, check, text};

/// Where bytes come from. Whoever waits in here has to end it by itself when the film is closed, with [`STOPPED`]: FFmpeg can't do it from outside.
pub trait Reads: Send {
    /// At least one byte, as soon as there are some. 0 at the end. Errors are FFmpeg's numbers.
    fn read(&mut self, into: &mut [u8]) -> Result<usize, c_int>;
    /// From where the next read goes on. Only noted: nothing is asked for before that read.
    fn jump(&mut self, to: u64) -> Result<(), c_int>;
    /// `None` if nobody knows, as with live streams.
    fn length(&mut self) -> Option<u64>;
    fn can_jump(&self) -> bool { true }
}

/// Opens what a list of pieces (HLS, DASH) names.
pub trait Opens: Send {
    /// - `from`, `to`: the part of it that is wanted. `to` is the first byte that isn't any more.
    fn open(&mut self, url: &str, from: u64, to: Option<u64>) -> Result<Box<dyn Reads>, c_int>;
}

/// One of the places that are known in a stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Index { /// In the file.
    pub byte: u64, /// In the stream's own steps, as the file writes it.
    pub time: i64, pub is_key: bool }

/// So much is read at once where little is wanted. Larger pieces go past this, straight to where they belong.
const ROOM: usize = 64 << 10;

/// What the callbacks know. It stays at one place for as long as FFmpeg has its address.
struct Behind { opens: Option<Box<dyn Opens>>, is_over: Box<dyn Fn() -> bool + Send + Sync> }

/// A film that is open.
pub struct FormatContext { raw: NonNull<ffi::AVFormatContext>, main: Option<Pipe>, _behind: Box<Behind> }
// SAFETY: one thread at a time uses it, which `&mut` takes care of, and what it calls is `Send`.
unsafe impl Send for FormatContext {}

impl FormatContext {
    /// - `reads`: the film's bytes. `None` if `opens` gives them as well.
    /// - `opens`: for lists of pieces. Without it such a list can't be read, and no film gets at anything besides its own bytes. Without either FFmpeg goes to
    ///   the address by itself.
    /// - `is_over`: asked now and then while FFmpeg itself waits, such as for the next piece of a live stream.
    /// - `format`: FFmpeg's name for the kind of file, if it is known already.
    pub fn open(url: &str, reads: Option<Box<dyn Reads>>, opens: Option<Box<dyn Opens>>, is_over: Box<dyn Fn() -> bool + Send + Sync>, format: Option<&str>,
        mut options: Dictionary,
        set: impl FnOnce(&mut ffi::AVFormatContext)) -> Result<FormatContext, c_int> {
        let url = CString::new(url).map_err(|_| NOT_VALID)?;
        let main = reads.map(Pipe::new).transpose()?;
        let mut behind = Box::new(Behind { opens, is_over });
        // SAFETY: `behind` and `main` live as long as the context: both are in the same value, which closes the context before they go.
        unsafe {
            let kind = match format {
                Some(name) => { let name = CString::new(name).map_err(|_| NOT_VALID)?; ffi::av_find_input_format(name.as_ptr()) }
                None => null(),
            };
            let mut raw = ffi::avformat_alloc_context();
            let Some(context) = raw.as_mut() else { return Err(NO_MEMORY) };
            let address: *mut Behind = &mut *behind;
            context.opaque = address.cast();
            context.interrupt_callback = ffi::AVIOInterruptCB { callback: Some(is_over_for), opaque: address.cast() };
            // Without any way of ours FFmpeg finds its own, as for RTMP.
            if main.is_some() || (*address).opens.is_some() {
                context.io_open = Some(open_piece);
                context.io_close2 = Some(close_piece);
            }
            if let Some(main) = &main {
                context.pb = main.0.as_ptr();
                context.flags |= ffi::AVFMT_FLAG_CUSTOM_IO as c_int;
            }
            set(context);
            // It frees the context if this fails, but never our way of reading.
            check(options.change(|options| ffi::avformat_open_input(&mut raw, url.as_ptr(), kind, options)))?;
            Ok(FormatContext { raw: NonNull::new(raw).ok_or(NO_MEMORY)?, main, _behind: behind })
        }
    }
    pub fn raw(&self) -> &ffi::AVFormatContext { unsafe { self.raw.as_ref() } }
    pub fn raw_mut(&mut self) -> &mut ffi::AVFormatContext { unsafe { self.raw.as_mut() } }
    pub fn as_mut_ptr(&mut self) -> *mut ffi::AVFormatContext { self.raw.as_ptr() }

    /// The names of the kind of file, such as "matroska,webm".
    pub fn format(&self) -> String { unsafe { self.raw().iformat.as_ref().map_or(String::new(), |format| text(format.name)) } }
    pub fn streams(&self) -> &[&ffi::AVStream] {
        let raw = self.raw();
        // SAFETY: an array of so many pointers, none of them null, which live as long as the context. A reference is a pointer.
        if raw.streams.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(raw.streams.cast(), raw.nb_streams as usize) } }
    }
    pub fn chapters(&self) -> &[&ffi::AVChapter] {
        let raw = self.raw();
        if raw.chapters.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(raw.chapters.cast(), raw.nb_chapters as usize) } }
    }
    pub fn programs(&self) -> &[&ffi::AVProgram] {
        let raw = self.raw();
        if raw.programs.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(raw.programs.cast(), raw.nb_programs as usize) } }
    }
    pub fn stream_groups(&self) -> &[&ffi::AVStreamGroup] {
        let raw = self.raw();
        if raw.stream_groups.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(raw.stream_groups.cast(), raw.nb_stream_groups as usize) } }
    }
    /// What the file says about one of its streams, a chapter or itself, by name.
    pub fn said(&self, metadata: *const ffi::AVDictionary, name: &str) -> Option<String> { unsafe { look_up(metadata, name) } }
    pub fn all_said(&self, metadata: *const ffi::AVDictionary) -> Vec<(String, String)> { unsafe { entries(metadata) } }

    /// Reads the first packets to find out what the file doesn't say by itself.
    pub fn look_inside(&mut self) -> Result<(), c_int> { check(unsafe { ffi::avformat_find_stream_info(self.as_mut_ptr(), null_mut()) }).map(drop) }
    /// Streams that nobody wants are thrown away unread.
    pub fn use_stream(&mut self, index: usize, is_used: bool) {
        if index < self.streams().len() { unsafe { (**self.raw().streams.add(index))
            .discard = if is_used { AVDiscard::AVDISCARD_DEFAULT } else { AVDiscard::AVDISCARD_ALL } } }
    }
    /// Fills `into`, which loses what it had.
    pub fn next(&mut self, into: &mut Packet) -> Result<(), c_int> {
        into.clear();
        check(unsafe { ffi::av_read_frame(self.as_mut_ptr(), into.as_mut_ptr()) }).map(drop)
    }
    /// - `stream`: whose steps the times are in. `None`: in millionths of a second.
    /// - `most`: no further than this.
    pub fn jump(&mut self, stream: Option<usize>, least: i64, to: i64, most: i64, flags: c_int) -> Result<(), c_int> {
        let stream = stream.map_or(-1, |stream| stream as c_int);
        check(unsafe { ffi::avformat_seek_file(self.as_mut_ptr(), stream, least, to, most, flags) }).map(drop)
    }
    /// After an error a file can be read on from where it was.
    pub fn forget_error(&mut self) { if let Some(pb) = unsafe { self.raw().pb.as_mut() } { (pb.error, pb.eof_reached) = (0, 0) } }
    /// Where in the file it reads now.
    pub fn place(&self) -> Option<u64> { unsafe { self.raw().pb.as_mut() }.and_then(|pb| u64::try_from(unsafe { ffi::avio_seek(pb, 0, 1) }).ok()) }

    /// How a stream is stored.
    pub fn setup(&self, index: usize) -> Option<Parameters> {
        // SAFETY: the stream's own, which are alive as long as it is.
        self.streams().get(index).map(|stream| unsafe { Parameters::copied(stream.codecpar) })
    }
    /// Tells a stream of a place where it can start.
    pub fn know(&mut self, index: usize, place: Index) {
        let Some(stream) = self.streams().get(index).map(|stream| *stream as *const ffi::AVStream) else { return };
        let Ok(byte) = i64::try_from(place.byte) else { return };
        // SAFETY: nobody else holds on to the context's streams while it is borrowed.
        unsafe { ffi::av_add_index_entry(stream.cast_mut(), byte, place.time, 0, 0, if place.is_key { ffi::AVINDEX_KEYFRAME as c_int } else { 0 }); }
    }

    pub fn index_count(&self, stream: usize) -> usize { self.streams().get(stream)
        .map_or(0, |stream| unsafe { ffi::avformat_index_get_entries_count(*stream) }.max(0) as usize) }
    /// The places that are known in a stream by now.
    pub fn index(&self, stream: usize) -> impl Iterator<Item = Index> + '_ {
        let count = self.index_count(stream);
        let stream = self.streams().get(stream).map_or(null(), |stream| *stream as *const ffi::AVStream);
        // SAFETY: the stream is the context's own, and only looked at.
        (0..count).filter_map(move |place| unsafe { ffi::avformat_index_get_entry(stream.cast_mut(), place as c_int).as_ref() })
            .filter(|entry| entry.pos >= 0)
            .map(|entry| Index { byte: entry.pos as u64, time: entry.timestamp, is_key: entry.flags() & ffi::AVINDEX_KEYFRAME as c_int != 0 })
    }
}
impl Drop for FormatContext {
    fn drop(&mut self) {
        let mut raw = self.raw.as_ptr();
        // `main` goes after this, when nobody reads any more.
        unsafe { ffi::avformat_close_input(&mut raw) }
        self.main = None;
    }
}

// Our ways of reading as FFmpeg's `AVIOContext`

/// It has a `Box<Box<dyn Reads>>` as its `opaque`.
struct Pipe(NonNull<ffi::AVIOContext>);

impl Pipe {
    fn new(reads: Box<dyn Reads>) -> Result<Pipe, c_int> {
        let can_jump = reads.can_jump();
        let behind = Box::into_raw(Box::new(reads));
        // SAFETY: the callbacks get `behind`, which is freed after the context that calls them.
        unsafe {
            let buffer = ffi::av_malloc(ROOM);
            let raw = if buffer.is_null() { null_mut() } else { ffi::avio_alloc_context(buffer.cast(), ROOM as c_int, 0, behind.cast(), Some(read), None,
                Some(jump)) };
            let Some(pipe) = NonNull::new(raw) else {
                ffi::av_free(buffer);
                drop(Box::from_raw(behind));
                return Err(NO_MEMORY);
            };
            if !can_jump { (*raw).seekable = 0 }
            Ok(Pipe(pipe))
        }
    }
}
impl Drop for Pipe {
    fn drop(&mut self) {
        let mut raw = self.0.as_ptr();
        // SAFETY: FFmpeg may have taken another buffer than the one it got, so it is the one that is there now that goes.
        unsafe {
            let behind: *mut Box<dyn Reads> = (*raw).opaque.cast();
            ffi::av_freep((&raw mut (*raw).buffer).cast());
            ffi::avio_context_free(&mut raw);
            drop(Box::from_raw(behind));
        }
    }
}

/// Nothing of ours may fall through C.
fn guarded<T>(otherwise: T, work: impl FnOnce() -> T) -> T { catch_unwind(AssertUnwindSafe(work)).unwrap_or(otherwise) }

unsafe extern "C" fn read(behind: *mut c_void, into: *mut u8, size: c_int) -> c_int {
    if size <= 0 { return NOT_VALID }
    // SAFETY: `behind` is what `Pipe::new` gave, and `into` has room for `size` bytes.
    let (reads, into) = unsafe { (&mut *behind.cast::<Box<dyn Reads>>(), std::slice::from_raw_parts_mut(into, size as usize)) };
    guarded(IO, || match reads.read(into) { Ok(0) => ENDED, Ok(count) => count as c_int, Err(error) => error.min(-1) })
}

unsafe extern "C" fn jump(behind: *mut c_void, to: i64, how: c_int) -> i64 {
    // SAFETY: as in `read`.
    let reads = unsafe { &mut *behind.cast::<Box<dyn Reads>>() };
    guarded(IO as i64, || match how & !(ffi::AVSEEK_FORCE as c_int) {
        how if how == ffi::AVSEEK_SIZE as c_int => reads.length().map_or(NOT_VALID as i64, |length| length as i64),
        0 if to >= 0 => reads.jump(to as u64).map_or_else(i64::from, |()| to),
        _ => NOT_VALID as i64,
    })
}

unsafe extern "C" fn is_over_for(behind: *mut c_void) -> c_int {
    // SAFETY: `FormatContext::open` gave it, and it only looks.
    let is_over = unsafe { &(*behind.cast::<Behind>()).is_over };
    guarded(1, || is_over() as c_int)
}

unsafe extern "C" fn open_piece(context: *mut ffi::AVFormatContext, pb: *mut *mut ffi::AVIOContext, url: *const c_char, _flags: c_int,
    options: *mut *mut ffi::AVDictionary) -> c_int {
    guarded(IO, || {
        // SAFETY: FFmpeg calls it with its own context, whose `opaque` is ours, and with a text.
        let (behind, url, options) = unsafe { (&mut *(*context).opaque.cast::<Behind>(), CStr::from_ptr(url),
            if options.is_null() { null_mut() } else { *options }) };
        if (behind.is_over)() { return STOPPED }
        let (Some(opens), Ok(url)) = (behind.opens.as_mut(), url.to_str()) else { return NOT_VALID };
        let option = |name: &str| unsafe { look_up(options, name) };
        let number = |name: &str| option(name).and_then(|value| value.parse::<u64>().ok());
        let (from, to) = (number("offset").unwrap_or(0), number("end_offset").filter(|to| *to > 0));
        // Pieces that are locked have their key beside them.
        let (url, is_locked) = match url.strip_prefix("crypto+").or_else(|| url.strip_prefix("crypto:")) { Some(url) => (url, true), None => (url, false) };
        let opened = opens.open(url, from, to).and_then(|reads| {
            if !is_locked { return Ok(reads) }
            let (key, start) = (option("key").unwrap_or_default(), option("iv").unwrap_or_default());
            Ok(Box::new(Unlocked::new(reads, &key, &start)?) as Box<dyn Reads>)
        });
        match opened.and_then(Pipe::new) {
            Ok(pipe) => {
                unsafe { *pb = pipe.0.as_ptr() }
                std::mem::forget(pipe);
                0
            }
            Err(error) => error.min(-1),
        }
    })
}

unsafe extern "C" fn close_piece(_context: *mut ffi::AVFormatContext, pb: *mut ffi::AVIOContext) -> c_int {
    guarded(0, || { if let Some(pb) = NonNull::new(pb) { drop(Pipe(pb)) } 0 })
}
