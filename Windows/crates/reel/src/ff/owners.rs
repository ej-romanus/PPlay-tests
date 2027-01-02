//! What FFmpeg gives to keep: each frees itself once nobody has it any more.

use std::ffi::{CStr, CString, c_int};
use std::fmt;
use std::ptr::{NonNull, null, null_mut};
use std::sync::Arc;

use super::ffi::{self, AVFrameSideDataType, AVPacketSideDataType};
use super::{NO_TIME, text};

/// A piece of a stream that FFmpeg holds. Cloning copies none of its bytes.
pub struct Packet(NonNull<ffi::AVPacket>);
// SAFETY: its bytes are counted by FFmpeg for any thread, and nothing here changes them once more than one owner has them.
unsafe impl Send for Packet {}
unsafe impl Sync for Packet {}

impl Packet {
    pub fn new() -> Packet {
        // SAFETY: it gives an empty one, or nothing if the memory is used up, which stops Rust's own containers in the same way.
        Packet(NonNull::new(unsafe { ffi::av_packet_alloc() }).expect("there is memory for a packet"))
    }
    /// One with bytes of our own. Time 0 and no key until it is told otherwise.
    pub fn from_bytes(bytes: &[u8]) -> Packet {
        let mut packet = Packet::new();
        let Ok(size) = c_int::try_from(bytes.len()) else { return packet };
        // SAFETY: `av_new_packet` makes room for `size` bytes and the zeros after them that decoders want.
        unsafe {
            if ffi::av_new_packet(packet.as_mut_ptr(), size) == 0 { std::ptr::copy_nonoverlapping(bytes.as_ptr(), packet.raw().data, bytes.len()) }
        }
        packet
    }
    pub fn raw(&self) -> &ffi::AVPacket { unsafe { self.0.as_ref() } }
    pub fn raw_mut(&mut self) -> &mut ffi::AVPacket { unsafe { self.0.as_mut() } }
    pub fn as_ptr(&self) -> *const ffi::AVPacket { self.0.as_ptr() }
    pub fn as_mut_ptr(&mut self) -> *mut ffi::AVPacket { self.0.as_ptr() }

    pub fn bytes(&self) -> &[u8] {
        let raw = self.raw();
        // SAFETY: FFmpeg's promise of `data` and `size`, as long as the packet lives.
        if raw.data.is_null() || raw.size <= 0 { &[] } else { unsafe { std::slice::from_raw_parts(raw.data, raw.size as usize) } }
    }
    /// Its bytes to change, which copies them first if somebody else has them too. `None` if there are none, or no memory for the copy.
    pub fn bytes_mut(&mut self) -> Option<&mut [u8]> {
        // SAFETY: after `make_writable` nobody else has them.
        unsafe {
            if self.bytes().is_empty() || ffi::av_packet_make_writable(self.as_mut_ptr()) < 0 { return None }
            Some(std::slice::from_raw_parts_mut(self.raw().data, self.raw().size as usize))
        }
    }
    /// Leaves out what comes after the first `size` bytes.
    pub fn shorten(&mut self, size: usize) { if size < self.bytes().len() { unsafe { ffi::av_shrink_packet(self.as_mut_ptr(), size as c_int) } } }
    pub fn is_empty(&self) -> bool { self.bytes().is_empty() }
    /// In steps of its stream.
    pub fn pts(&self) -> Option<i64> { Some(self.raw().pts).filter(|time| *time != NO_TIME) }
    pub fn dts(&self) -> Option<i64> { Some(self.raw().dts).filter(|time| *time != NO_TIME) }
    pub fn is_key(&self) -> bool { self.raw().flags & ffi::AV_PKT_FLAG_KEY as c_int != 0 }

    pub fn side_data(&self, kind: AVPacketSideDataType::Type) -> Option<&[u8]> {
        let mut size = 0;
        // SAFETY: what it gives lives as long as the packet.
        unsafe {
            let data = ffi::av_packet_get_side_data(self.as_ptr(), kind, &mut size);
            (!data.is_null()).then(|| std::slice::from_raw_parts(data, size))
        }
    }
    pub fn add_side_data(&mut self, kind: AVPacketSideDataType::Type, bytes: &[u8]) {
        // SAFETY: it makes room for so many bytes, or gives null.
        unsafe {
            let data = ffi::av_packet_new_side_data(self.as_mut_ptr(), kind, bytes.len());
            if !data.is_null() { std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len()) }
        }
    }
    /// Lets go of what is in it, so that it can be used again.
    pub fn clear(&mut self) { unsafe { ffi::av_packet_unref(self.as_mut_ptr()) } }
    /// What is in it. This one is empty then.
    pub fn take(&mut self) -> Packet { std::mem::take(self) }
}
impl Default for Packet { fn default() -> Packet { Packet::new() } }
impl Clone for Packet {
    fn clone(&self) -> Packet {
        let mut other = Packet::new();
        // SAFETY: both are whole. If the memory is used up, the other one stays empty.
        unsafe { ffi::av_packet_ref(other.as_mut_ptr(), self.as_ptr()) };
        other
    }
}
impl Drop for Packet { fn drop(&mut self) { let mut raw = self.0.as_ptr(); unsafe { ffi::av_packet_free(&mut raw) } } }
impl fmt::Debug for Packet {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result { write!(to, "Packet({} bytes, pts {:?}, dts {:?})", self.bytes().len(), self.pts(), self.dts()) }
}

/// A picture or a piece of sound that FFmpeg holds. Cloning copies none of it.
pub struct Frame(NonNull<ffi::AVFrame>);
// SAFETY: as for packets.
unsafe impl Send for Frame {}
unsafe impl Sync for Frame {}

impl Frame {
    pub fn new() -> Frame { Frame(NonNull::new(unsafe { ffi::av_frame_alloc() }).expect("there is memory for a frame")) }
    pub fn raw(&self) -> &ffi::AVFrame { unsafe { self.0.as_ref() } }
    pub fn raw_mut(&mut self) -> &mut ffi::AVFrame { unsafe { self.0.as_mut() } }
    pub fn as_ptr(&self) -> *const ffi::AVFrame { self.0.as_ptr() }
    pub fn as_mut_ptr(&mut self) -> *mut ffi::AVFrame { self.0.as_ptr() }
    /// The best that is known of when it is shown, in steps of its stream.
    pub fn time(&self) -> Option<i64> { [self.raw().best_effort_timestamp, self.raw().pts].into_iter().find(|time| *time != NO_TIME) }
    pub fn side_data(&self, kind: AVFrameSideDataType::Type) -> Option<&[u8]> {
        // SAFETY: what it gives lives as long as the frame.
        unsafe {
            let data = ffi::av_frame_get_side_data(self.as_ptr(), kind).as_ref()?;
            if data.data.is_null() { return None }
            Some(std::slice::from_raw_parts(data.data, data.size))
        }
    }
    /// The buffer behind it, to keep it longer than the frame.
    pub fn side_data_buffer(&self, kind: AVFrameSideDataType::Type) -> Option<BufferRef> {
        unsafe { BufferRef::another(ffi::av_frame_get_side_data(self.as_ptr(), kind).as_ref()?.buf) }
    }
    pub fn clear(&mut self) { unsafe { ffi::av_frame_unref(self.as_mut_ptr()) } }
    /// What is in it. This one is empty then, and can be used again.
    pub fn take(&mut self) -> Frame { std::mem::take(self) }
}
impl Default for Frame { fn default() -> Frame { Frame::new() } }
impl Clone for Frame {
    fn clone(&self) -> Frame {
        let mut other = Frame::new();
        // An empty one can't be shared, and is a fault of the caller's for FFmpeg.
        if !self.raw().buf[0].is_null() { unsafe { ffi::av_frame_ref(other.as_mut_ptr(), self.as_ptr()) }; }
        other
    }
}
impl Drop for Frame { fn drop(&mut self) { let mut raw = self.0.as_ptr(); unsafe { ffi::av_frame_free(&mut raw) } } }
impl fmt::Debug for Frame {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        let raw = self.raw();
        write!(to, "Frame(format {}, {}x{}, {} samples, at {:?})", raw.format, raw.width, raw.height, raw.nb_samples, self.time())
    }
}

/// Memory that is counted by FFmpeg, such as a device or a pool of surfaces.
pub struct BufferRef(NonNull<ffi::AVBufferRef>);
// SAFETY: FFmpeg counts it for any thread. What is inside has rules of its own, which whoever casts `data` keeps.
unsafe impl Send for BufferRef {}
unsafe impl Sync for BufferRef {}

impl BufferRef {
    /// Takes over one that FFmpeg gave away. `None` for null.
    ///
    /// # Safety
    /// It has to be a reference that nobody else gives back.
    pub unsafe fn from_raw(raw: *mut ffi::AVBufferRef) -> Option<BufferRef> { NonNull::new(raw).map(BufferRef) }
    /// Another reference to one that somebody else keeps.
    ///
    /// # Safety
    /// It has to be null or alive.
    pub unsafe fn another(of: *const ffi::AVBufferRef) -> Option<BufferRef> { if of.is_null() { None } else {
        NonNull::new(unsafe { ffi::av_buffer_ref(of) }).map(BufferRef) } }
    pub fn as_ptr(&self) -> *mut ffi::AVBufferRef { self.0.as_ptr() }
    /// Gives this reference away, to somebody who gives it back.
    pub fn into_raw(self) -> *mut ffi::AVBufferRef { let raw = self.0.as_ptr(); std::mem::forget(self); raw }
    pub fn data(&self) -> *mut u8 { unsafe { self.0.as_ref().data } }
    pub fn bytes(&self) -> &[u8] {
        let raw = unsafe { self.0.as_ref() };
        if raw.data.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(raw.data, raw.size) } }
    }
}
impl Clone for BufferRef { fn clone(&self) -> BufferRef { unsafe { BufferRef::another(self.0.as_ptr()) }.expect("there is memory for a reference") } }
impl Drop for BufferRef { fn drop(&mut self) { let mut raw = self.0.as_ptr(); unsafe { ffi::av_buffer_unref(&mut raw) } } }

/// Options and names, as FFmpeg passes them around.
#[derive(Default)]
pub struct Dictionary(Option<NonNull<ffi::AVDictionary>>);
// SAFETY: it is plain memory of one owner.
unsafe impl Send for Dictionary {}

impl Dictionary {
    pub fn new() -> Dictionary { Dictionary::default() }
    pub fn set(&mut self, name: &str, value: &str) {
        let (Ok(name), Ok(value)) = (CString::new(name), CString::new(value)) else { return };
        self.change(|raw| unsafe { ffi::av_dict_set(raw, name.as_ptr(), value.as_ptr(), 0); });
    }
    pub fn with(mut self, name: &str, value: impl fmt::Display) -> Dictionary { self.set(name, &value.to_string()); self }
    pub fn get(&self, name: &str) -> Option<String> { self.0.and_then(|raw| unsafe { look_up(raw.as_ptr(), name) }) }
    pub fn all(&self) -> Vec<(String, String)> { self.0.map_or(Vec::new(), |raw| unsafe { entries(raw.as_ptr()) }) }
    /// For what FFmpeg takes or changes: it may be another one, or none, afterwards.
    pub fn change<R>(&mut self, work: impl FnOnce(*mut *mut ffi::AVDictionary) -> R) -> R {
        let mut raw = self.0.map_or(null_mut(), NonNull::as_ptr);
        let result = work(&mut raw);
        self.0 = NonNull::new(raw);
        result
    }
}
impl Drop for Dictionary { fn drop(&mut self) { self.change(|raw| unsafe { ffi::av_dict_free(raw) }) } }

/// # Safety
/// `from` has to be null or alive.
pub(super) unsafe fn look_up(from: *const ffi::AVDictionary, name: &str) -> Option<String> {
    let name = CString::new(name).ok()?;
    unsafe { ffi::av_dict_get(from, name.as_ptr(), null(), 0).as_ref().map(|entry| text(entry.value)) }
}
/// # Safety
/// `from` has to be null or alive.
pub(super) unsafe fn entries(from: *const ffi::AVDictionary) -> Vec<(String, String)> {
    let (mut all, mut entry) = (Vec::new(), null());
    unsafe {
        loop {
            entry = ffi::av_dict_iterate(from, entry);
            let Some(one) = entry.as_ref() else { return all };
            all.push((text(one.key), text(one.value)));
        }
    }
}

/// How a stream is stored: what a decoder is opened with. Cheap to clone.
#[derive(Clone)]
pub struct Parameters(Arc<OwnParameters>);
struct OwnParameters(NonNull<ffi::AVCodecParameters>);
// SAFETY: nobody changes them once they are in the `Arc`.
unsafe impl Send for OwnParameters {}
unsafe impl Sync for OwnParameters {}
impl Drop for OwnParameters { fn drop(&mut self) { let mut raw = self.0.as_ptr(); unsafe { ffi::avcodec_parameters_free(&mut raw) } } }

impl Parameters {
    /// A copy of what a file says.
    ///
    /// # Safety
    /// They have to be alive.
    pub unsafe fn copied(from: *const ffi::AVCodecParameters) -> Parameters { Parameters::made(|raw| unsafe { ffi::avcodec_parameters_copy(raw, from); }) }
    /// Some of our own: `fill` gets empty ones.
    pub fn made(fill: impl FnOnce(&mut ffi::AVCodecParameters)) -> Parameters {
        let mut raw = NonNull::new(unsafe { ffi::avcodec_parameters_alloc() }).expect("there is memory for a few numbers");
        let own = OwnParameters(raw);
        // SAFETY: nobody else has them yet.
        fill(unsafe { raw.as_mut() });
        #[allow(clippy::arc_with_non_send_sync)]
        Parameters(Arc::new(own))
    }
    /// The same with changes.
    pub fn changed(&self, change: impl FnOnce(&mut ffi::AVCodecParameters)) -> Parameters {
        Parameters::made(|raw| { unsafe { ffi::avcodec_parameters_copy(raw, self.as_ptr()) }; change(raw) })
    }
    /// The same with other bytes for the decoder to begin with.
    pub fn with_extra(&self, bytes: &[u8]) -> Parameters {
        self.changed(|raw| unsafe {
            ffi::av_freep((&raw mut raw.extradata).cast());
            raw.extradata_size = 0;
            let room = ffi::av_mallocz(bytes.len() + ffi::AV_INPUT_BUFFER_PADDING_SIZE as usize).cast::<u8>();
            if room.is_null() { return }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), room, bytes.len());
            (raw.extradata, raw.extradata_size) = (room, bytes.len() as c_int);
        })
    }
    pub fn raw(&self) -> &ffi::AVCodecParameters { unsafe { self.0.0.as_ref() } }
    pub fn as_ptr(&self) -> *const ffi::AVCodecParameters { self.0.0.as_ptr() }
    pub fn extra(&self) -> &[u8] {
        let raw = self.raw();
        if raw.extradata.is_null() || raw.extradata_size <= 0 { &[] } else { unsafe { std::slice::from_raw_parts(raw.extradata, raw.extradata_size as usize) } }
    }
    /// What the file says about the whole stream, such as how it is turned or how bright it is.
    pub fn side_data(&self, kind: AVPacketSideDataType::Type) -> Option<&[u8]> {
        let raw = self.raw();
        unsafe {
            let data = ffi::av_packet_side_data_get(raw.coded_side_data, raw.nb_coded_side_data, kind).as_ref()?;
            if data.data.is_null() { return None }
            Some(std::slice::from_raw_parts(data.data, data.size))
        }
    }
}
impl fmt::Debug for Parameters {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        let raw = self.raw();
        write!(to, "{} {}x{} {} Hz {} places, {} bytes to begin with", unsafe { CStr::from_ptr(ffi::avcodec_get_name(raw.codec_id)) }.to_string_lossy(),
            raw.width, raw.height,
            raw.sample_rate, raw.ch_layout.nb_channels, raw.extradata_size)
    }
}
