//! A decoder of FFmpeg's.

use std::ffi::{CString, c_int};
use std::ptr::{NonNull, null, null_mut};

use super::{AGAIN, Dictionary, ENDED, Frame, NO_DECODER, NO_MEMORY, Packet, Stream, check, ffi};

/// What came of giving a decoder something, or of asking it for something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    Done,
    /// Giving: take something out first, and give it again. Taking: it needs more.
    Again,
    /// Nothing more comes until it is cleared.
    End,
}

/// A decoder. Its callbacks and the processor's threads are set between [`CodecContext::new`] and [`CodecContext::open`], through `raw_mut`.
pub struct CodecContext { raw: NonNull<ffi::AVCodecContext>, codec: *const ffi::AVCodec }
// SAFETY: a decoder may go from one thread to another, as long as only one uses it, which `&mut` takes care of.
unsafe impl Send for CodecContext {}

impl CodecContext {
    /// For a stream, with its setup and its time base. Errors are FFmpeg's numbers, for [`super::fault`].
    pub fn new(stream: &Stream) -> Result<CodecContext, c_int> { CodecContext::with(stream, null()) }
    /// With a decoder by its name, such as "libdav1d".
    pub fn named(stream: &Stream, name: &str) -> Result<CodecContext, c_int> {
        let name = CString::new(name).map_err(|_| NO_DECODER)?;
        let codec = unsafe { ffi::avcodec_find_decoder_by_name(name.as_ptr()) };
        if codec.is_null() { Err(NO_DECODER) } else { CodecContext::with(stream, codec) }
    }
    fn with(stream: &Stream, codec: *const ffi::AVCodec) -> Result<CodecContext, c_int> {
        // SAFETY: the setup is whole, and what is made is kept by this value from the first moment on.
        unsafe {
            let codec = if codec.is_null() { ffi::avcodec_find_decoder(stream.codec()) } else { codec };
            if codec.is_null() { return Err(NO_DECODER) }
            let mut context = CodecContext { raw: NonNull::new(ffi::avcodec_alloc_context3(codec)).ok_or(NO_MEMORY)?, codec };
            check(ffi::avcodec_parameters_to_context(context.as_mut_ptr(), stream.setup.as_ptr()))?;
            context.raw_mut().pkt_timebase = stream.time_base;
            Ok(context)
        }
    }
    pub fn open(&mut self, options: Option<&mut Dictionary>) -> Result<(), c_int> {
        let (codec, raw) = (self.codec, self.as_mut_ptr());
        let answer = match options {
            Some(options) => options.change(|options| unsafe { ffi::avcodec_open2(raw, codec, options) }),
            None => unsafe { ffi::avcodec_open2(raw, codec, null_mut()) },
        };
        check(answer).map(drop)
    }
    /// The decoder's name, such as "libdav1d".
    pub fn name(&self) -> String { unsafe { super::text((*self.codec).name) } }
    pub fn raw(&self) -> &ffi::AVCodecContext { unsafe { self.raw.as_ref() } }
    pub fn raw_mut(&mut self) -> &mut ffi::AVCodecContext { unsafe { self.raw.as_mut() } }
    pub fn as_ptr(&self) -> *const ffi::AVCodecContext { self.raw.as_ptr() }
    pub fn as_mut_ptr(&mut self) -> *mut ffi::AVCodecContext { self.raw.as_ptr() }

    /// `None` tells it that the film is over, so that it gives all that it still has.
    pub fn give(&mut self, packet: Option<&Packet>) -> Result<Given, c_int> {
        said(unsafe { ffi::avcodec_send_packet(self.as_mut_ptr(), packet.map_or(null(), Packet::as_ptr)) })
    }
    /// Fills `into`, which loses what it had.
    pub fn take(&mut self, into: &mut Frame) -> Result<Given, c_int> { said(unsafe { ffi::avcodec_receive_frame(self.as_mut_ptr(), into.as_mut_ptr()) }) }
    /// Forgets all that it was given, for a jump.
    pub fn clear(&mut self) { unsafe { ffi::avcodec_flush_buffers(self.as_mut_ptr()) } }
}
impl Drop for CodecContext { fn drop(&mut self) { let mut raw = self.raw.as_ptr(); unsafe { ffi::avcodec_free_context(&mut raw) } } }

fn said(answer: c_int) -> Result<Given, c_int> {
    match answer { AGAIN => Ok(Given::Again), ENDED => Ok(Given::End), _ => check(answer).map(|_| Given::Done) }
}
