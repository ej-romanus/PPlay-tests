//! FFmpeg's decoders for subtitles, which have calls of their own.

use std::ffi::{CStr, c_int};
use std::ptr::{NonNull, null_mut};

use pplay_reel::ff::{self, CodecId, Packet, Parameters, ffi};

pub(crate) struct Decoder(NonNull<ffi::AVCodecContext>);
/// A picture with a place, in the colours of [`crate::Page`].
pub(crate) struct Picture { pub x: i32, pub y: i32, pub w: u32, pub h: u32, pub dots: Vec<u8> }

const STEP: ffi::AVRational = ffi::AVRational { num: 1, den: 1000 };

/// Whether they are pictures.
pub(crate) fn is_pictures(codec: CodecId) -> bool {
    // SAFETY: it gives something that stays for good, or null.
    unsafe { ffi::avcodec_descriptor_get(codec).as_ref() }.is_some_and(|about| about.props & ffi::AV_CODEC_PROP_BITMAP_SUB as c_int != 0)
}

impl Decoder {
    pub fn new(codec: CodecId, setup: Option<&Parameters>) -> Option<Decoder> {
        // SAFETY: what is made is kept by this value from the first moment on.
        unsafe {
            let known = ffi::avcodec_find_decoder(codec);
            if known.is_null() { return None }
            let mut decoder = Decoder(NonNull::new(ffi::avcodec_alloc_context3(known))?);
            if let Some(setup) = setup && ff::check(ffi::avcodec_parameters_to_context(decoder.0.as_ptr(), setup.as_ptr())).is_err() { return None }
            let raw = decoder.0.as_mut();
            (raw.codec_id, raw.pkt_timebase, raw.time_base) = (codec, STEP, STEP);
            ff::check(ffi::avcodec_open2(decoder.0.as_ptr(), known, null_mut())).ok()?;
            Some(decoder)
        }
    }
    pub fn codec(&self) -> CodecId { unsafe { self.0.as_ref() }.codec_id }
    /// What a styled one says before its first line.
    pub fn header(&self) -> &[u8] {
        let raw = unsafe { self.0.as_ref() };
        if raw.subtitle_header.is_null() || raw.subtitle_header_size <= 0 { return &[] }
        unsafe { std::slice::from_raw_parts(raw.subtitle_header.cast(), raw.subtitle_header_size as usize) }
    }
    /// What the places of its pictures count in, or (0, 0).
    pub fn size(&self) -> (i32, i32) { let raw = unsafe { self.0.as_ref() }; (raw.width, raw.height) }
    /// For pictures that follow others than those before.
    pub fn clear(&mut self) { unsafe { ffi::avcodec_flush_buffers(self.0.as_ptr()) } }

    fn decode<R>(&mut self, packet: &mut Packet, start: i64, length: i64, look: impl FnOnce(&ffi::AVSubtitle, &[*mut ffi::AVSubtitleRect]) -> R) -> Option<R> {
        let raw = packet.raw_mut();
        (raw.pts, raw.dts, raw.duration) = (start, start, length.max(0));
        // SAFETY: the decoder fills an empty one, whose pieces live until it is freed, which is after `look`.
        unsafe {
            let (mut sub, mut got) = (std::mem::zeroed::<ffi::AVSubtitle>(), 0);
            let worked = ffi::avcodec_decode_subtitle2(self.0.as_ptr(), &mut sub, &mut got, packet.as_ptr()) >= 0 && got != 0;
            let rects = if sub.rects.is_null() { &[][..] } else { std::slice::from_raw_parts(sub.rects, sub.num_rects as usize) };
            let answer = worked.then(|| look(&sub, rects));
            ffi::avsubtitle_free(&mut sub);
            answer
        }
    }
    /// Gives each line, "order,layer,style,name,left,right,vertical,effect,text".
    pub fn lines(&mut self, bytes: &[u8], start: i64, length: i64, mut each: impl FnMut(&[u8])) {
        self.decode(&mut Packet::from_bytes(bytes), start, length, |_, rects| for one in rects {
            let line = unsafe { one.as_ref() }.map_or(std::ptr::null(), |one| one.ass.cast_const());
            if !line.is_null() { each(unsafe { CStr::from_ptr(line) }.to_bytes()) }
        });
    }
    /// The pictures, and how long they say that they stay. `None` if nothing came of it. Without `wants` they only count for those that come.
    pub fn pictures(&mut self, packet: &Packet, start: i64, wants: bool, is_grey: bool) -> Option<(Vec<Picture>, Option<i64>)> {
        self.decode(&mut packet.clone(), start, 0, |sub, rects| {
            if !wants { return (Vec::new(), None) }
            let ends = Some(sub.end_display_time).filter(|end| *end != 0 && *end != u32::MAX).map(i64::from);
            (rects.iter().filter_map(|one| picture(unsafe { one.as_ref() }?, is_grey)).collect(), ends)
        })
    }
}
impl Drop for Decoder { fn drop(&mut self) { let mut raw = self.0.as_ptr(); unsafe { ffi::avcodec_free_context(&mut raw) } } }

fn picture(one: &ffi::AVSubtitleRect, is_grey: bool) -> Option<Picture> {
    if one.type_ != ffi::AVSubtitleType::SUBTITLE_BITMAP || one.w <= 0 || one.h <= 0 || one.w > 16384 || one.h > 16384 || one.data[0].is_null()
        || one.data[1].is_null() || one.linesize[0] < one.w { return None }
    let (w, h, count) = (one.w as usize, one.h as usize, if one.nb_colors > 0 { one.nb_colors.min(256) as usize } else { 256 });
    let mut table = [[0u8; 4]; 256];
    // SAFETY: FFmpeg keeps 256 colours whatever it says, and so many rows of places among them.
    let (colours, rows) = unsafe { (std::slice::from_raw_parts(one.data[1].cast::<u32>(), 256),
        std::slice::from_raw_parts(one.data[0], one.linesize[0] as usize * (h - 1) + w)) };
    for (to, colour) in table.iter_mut().zip(&colours[..count]) {
        let covers = colour >> 24;
        let mut bgr = [colour & 0xFF, colour >> 8 & 0xFF, colour >> 16 & 0xFF].map(f64::from);
        if is_grey { bgr = [0.114 * bgr[0] + 0.587 * bgr[1] + 0.299 * bgr[2]; 3] }
        *to = [bgr[0], bgr[1], bgr[2], 255.0].map(|value| (value * covers as f64 / 255.0).round_ties_even() as u8);
    }
    let mut dots = Vec::with_capacity(w * h * 4);
    for row in rows.chunks(one.linesize[0] as usize) { for dot in &row[..w] { dots.extend_from_slice(&table[*dot as usize]) } }
    Some(Picture { x: one.x, y: one.y, w: w as u32, h: h as u32, dots })
}
