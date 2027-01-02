//! The graphics card as a decoder.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::Card;
#[cfg(windows)]
pub(crate) use self::windows::{Hooks, on_card};

#[cfg(not(windows))]
mod none {
    use pplay_reel::ff::{CodecContext, Stream};

    /// There is none besides Direct3D's, so this never is.
    #[derive(Clone)]
    pub enum Card {}
    impl Card {
        pub fn is_lost(&self) -> bool { match *self {} }
        pub fn takes(&self, _: &Stream) -> Result<(), &'static str> { match *self {} }
    }
    pub(crate) enum Hooks {}
    impl Hooks {
        pub fn new(card: &Card, _: u32, _: bool, _: &mut CodecContext) -> Box<Hooks> { match *card {} }
        pub fn refused(&self) -> Option<String> { match *self {} }
        pub fn copies(&self) -> bool { match *self {} }
    }
}
#[cfg(not(windows))]
pub use none::Card;
#[cfg(not(windows))]
pub(crate) use none::Hooks;

use pplay_reel::ff::{Stream, ffi};
use ffi::{AVCodecID as Id, AVPixelFormat as Format};

/// What no card decodes, or not well, whoever made it. `Err` says why.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_for_cards(stream: &Stream) -> Result<(), &'static str> {
    let setup = stream.setup.raw();
    let is_small = setup.width > 0 && setup.width as i64 * setup.height as i64 <= 720 * 576;
    match stream.codec() {
        Id::AV_CODEC_ID_HEVC | Id::AV_CODEC_ID_AV1 | Id::AV_CODEC_ID_VP9 => {}
        // Some of AMD's cards get small films with two halves wrong, and for the processor these are nothing.
        Id::AV_CODEC_ID_H264 | Id::AV_CODEC_ID_MPEG2VIDEO | Id::AV_CODEC_ID_VC1 | Id::AV_CODEC_ID_WMV3 => if is_small { return Err("it is small") },
        _ => return Err("no card has a decoder for it"),
    }
    // FFmpeg asks cards for 4:2:0 only, and for H.264 with 10 bits there never was a way.
    match setup.format as Format::Type {
        Format::AV_PIX_FMT_NONE | Format::AV_PIX_FMT_YUV420P | Format::AV_PIX_FMT_YUVJ420P => Ok(()),
        Format::AV_PIX_FMT_YUV420P10LE if stream.codec() != Id::AV_CODEC_ID_H264 => Ok(()),
        _ => Err("its colours are not 4:2:0 with 8 or 10 bits"),
    }
}
