//! Decoding with Direct3D 11 (D3D11VA), on the device that draws the film too, so that no picture ever leaves the card.

use std::cell::{Cell, RefCell};
use std::ffi::{c_int, c_void};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use pplay_d3d::Graphics;
use pplay_reel::ff::{self, BufferRef, CodecContext, Stream, ffi};
use pplay_reel::{Fault, Layout, OnCard, Pixels};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::core::Interface;
use ffi::{AVCodecID as Id, AVPixelFormat as Format};

use super::is_for_cards;
use crate::pixels::{Cut, layout};

/// One graphics card with FFmpeg's hold on it. Cheap to clone. All decoders of a film share one.
#[derive(Clone)]
pub struct Card(Arc<Inner>);
struct Inner { graphics: Graphics, device: BufferRef, vendor: u32, model: u32, /// Of the driver, as Windows counts it: four numbers of 16 bits.
    driver: u64 }

impl Card {
    /// `Err` where the card or its driver has no decoders at all.
    pub fn new(graphics: &Graphics) -> Result<Card, Fault> {
        ff::is_ready()?;
        let no = |error: windows::core::Error| Fault::Other(format!("the card has no decoders: {error}"));
        let threads: ID3D11Multithread = graphics.context().cast().map_err(no)?;
        let _: ID3D11VideoDevice = graphics.device().cast().map_err(no)?;
        // SAFETY: questions to an adapter that lives.
        let (desc, driver) = unsafe { (graphics.adapter().GetDesc().map_err(no)?, graphics.adapter().CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or(0)) };
        // SAFETY: the device is filled before `init`. What it gets is a reference of its own, which FFmpeg gives back. The lock lives until the last of
        // FFmpeg's own references is gone, as `free` is called then.
        let device = unsafe {
            let device = BufferRef::from_raw(ffi::av_hwdevice_ctx_alloc(ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA)).ok_or(Fault::Other("FFmpeg has no Direct3D".into()))?;
            let context = &mut *device.data().cast::<ffi::AVHWDeviceContext>();
            let own = &mut *context.hwctx.cast::<ffi::AVD3D11VADeviceContext>();
            let lock = Box::into_raw(Box::new(threads));
            context.user_opaque = lock.cast();
            context.free = Some(free);
            own.lock_ctx = lock.cast();
            own.lock = Some(enter);
            own.unlock = Some(leave);
            own.device = graphics.device().clone().into_raw().cast();
            ff::check(ffi::av_hwdevice_ctx_init(device.as_ptr())).map_err(|error| ff::fault(error, "asking the card for its decoders"))?;
            device
        };
        Ok(Card(Arc::new(Inner { graphics: graphics.clone(), device, vendor: desc.VendorId, model: desc.DeviceId, driver: driver as u64 })))
    }
    pub fn graphics(&self) -> &Graphics { &self.0.graphics }
    pub fn is_lost(&self) -> bool { self.0.graphics.is_lost() }

    /// Whether it is worth asking the card for this film.
    pub fn takes(&self, stream: &Stream) -> Result<(), &'static str> {
        is_for_cards(stream)?;
        has_known_fault(self.0.vendor, self.0.model, self.0.driver, stream.codec()).map_or(Ok(()), Err)
    }
}

const NVIDIA: u32 = 0x10de;
const AMD: [u32; 2] = [0x1002, 0x1022];
const INTEL: u32 = 0x8086;

/// Drivers that say they can and then crash or refuse, as others found out.
fn has_known_fault(vendor: u32, model: u32, driver: u64, codec: ff::CodecId) -> Option<&'static str> {
    let version = |a: u64, b: u64, c: u64, d: u64| a << 48 | b << 32 | c << 16 | d;
    if vendor != INTEL { return None }
    match codec {
        Id::AV_CODEC_ID_HEVC if (version(20, 19, 15, 4284)..=version(20, 19, 15, 5172)).contains(&driver) => Some("this driver of Intel's crashes with HEVC"),
        // Haswell and Broadwell do half of it on the processor, and slower than FFmpeg.
        Id::AV_CODEC_ID_HEVC if matches!(model >> 8, 0x04 | 0x0a | 0x0d | 0x16) => Some("this card of Intel's only does half of HEVC"),
        Id::AV_CODEC_ID_VP9 if (version(23, 20, 16, 4974)..=version(23, 20, 16, 5044)).contains(&driver) => Some("this driver of Intel's refuses VP9"),
        _ => None,
    }
}

// SAFETY of the three: `opaque` is the box that `Card::new` made, and lives until `free`.
unsafe extern "C" fn enter(opaque: *mut c_void) { unsafe { (*opaque.cast::<ID3D11Multithread>()).Enter() } }
unsafe extern "C" fn leave(opaque: *mut c_void) { unsafe { (*opaque.cast::<ID3D11Multithread>()).Leave() } }
unsafe extern "C" fn free(context: *mut ffi::AVHWDeviceContext) { drop(unsafe { Box::from_raw((*context).user_opaque.cast::<ID3D11Multithread>()) }) }

/// What FFmpeg asks while a decoder runs, and what the decoder's pictures need. Stays at one place for as long as the decoder lives.
pub(crate) struct Hooks {
    card: Card,
    /// How many of the decoder's own surfaces others may hold at once.
    spare: Cell<u32>,
    /// How many they hold.
    lent: Arc<AtomicU32>,
    copies: Cell<bool>,
    refused: RefCell<Option<String>>,
    pool: RefCell<Option<BufferRef>>,
    /// Pictures of our own, where the decoder's can't be lent.
    own: RefCell<Vec<Arc<Own>>>,
}
struct Own { texture: ID3D11Texture2D, size: (u32, u32), format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT }

impl Hooks {
    /// Sets up a decoder that isn't open yet.
    /// - `holds`: how many pictures others hold at once.
    pub fn new(card: &Card, holds: u32, copies: bool, context: &mut CodecContext) -> Box<Hooks> {
        // These let shaders read what their decoders made, though Direct3D doesn't promise it. Of others nobody knows.
        let is_known = card.0.vendor == NVIDIA || card.0.vendor == INTEL || AMD.contains(&card.0.vendor);
        let hooks = Box::new(Hooks { card: card.clone(), spare: Cell::new(holds.clamp(2, 24)), lent: Arc::default(), copies: Cell::new(copies || !is_known), refused: RefCell::default(),
            pool: RefCell::default(), own: RefCell::default() });
        let raw = context.raw_mut();
        raw.opaque = (&raw const *hooks).cast_mut().cast();
        raw.get_format = Some(choose);
        raw.hw_device_ctx = card.0.device.clone().into_raw();
        // A wrong level is a wrong word, and nothing the card can't do.
        raw.hwaccel_flags |= ffi::AV_HWACCEL_FLAG_IGNORE_LEVEL as c_int;
        // Cards decode one picture after the other. Each more would only cost a surface and time.
        raw.thread_count = 1;
        hooks
    }
    /// Why the card won't do it, once it said so.
    pub fn refused(&self) -> Option<String> { self.refused.borrow().clone() }
    pub fn copies(&self) -> bool { self.copies.get() }

    fn no(&self, why: impl Into<String>) -> Format::Type { self.refused.borrow_mut().get_or_insert(why.into()); Format::AV_PIX_FMT_NONE }

    /// The surfaces for a film of this size. FFmpeg asks again whenever that changes.
    ///
    /// SAFETY: called with the context that this was set for.
    unsafe fn surfaces(&self, context: *mut ffi::AVCodecContext) -> Result<(), String> {
        let said = |what: &str, error: c_int| format!("{what}: {}", ff::words(error));
        // First as many as the film and its viewers need. Where there is no memory for those, or shaders may not read them, only what the decoder itself needs.
        for (spare, is_read) in [(self.spare.get(), !self.copies.get()), (2, false)] {
            let mut raw = std::ptr::null_mut();
            unsafe {
                let error = ffi::avcodec_get_hw_frames_parameters(context, (*context).hw_device_ctx, Format::AV_PIX_FMT_D3D11, &mut raw);
                if error < 0 { return Err(said("the card doesn't decode this", error)) }
                let Some(made) = BufferRef::from_raw(raw) else { return Err("no memory".into()) };
                let frames = &mut *made.data().cast::<ffi::AVHWFramesContext>();
                // More than 64 FFmpeg cuts off without a word.
                frames.initial_pool_size = (frames.initial_pool_size + spare as c_int).min(64);
                let own = &mut *frames.hwctx.cast::<ffi::AVD3D11VAFramesContext>();
                own.BindFlags = D3D11_BIND_DECODER.0 as u32 | if is_read { D3D11_BIND_SHADER_RESOURCE.0 as u32 } else { 0 };
                let fits = |pool: &BufferRef| {
                    let old = &*pool.data().cast::<ffi::AVHWFramesContext>();
                    let theirs = &*old.hwctx.cast::<ffi::AVD3D11VAFramesContext>();
                    (old.width, old.height, old.sw_format, old.initial_pool_size, theirs.BindFlags) == (frames.width, frames.height, frames.sw_format, frames.initial_pool_size, own.BindFlags)
                };
                let pool = self.pool.borrow().as_ref().filter(|pool| fits(pool)).cloned();
                let pool = match pool {
                    Some(pool) => pool,
                    None => {
                        let error = ffi::av_hwframe_ctx_init(made.as_ptr());
                        if error < 0 { log::info!("no {} surfaces of {}x{} on the card: {}", frames.initial_pool_size, frames.width, frames.height, ff::words(error)); continue }
                        made
                    }
                };
                self.spare.set(spare);
                self.copies.set(!is_read);
                ffi::av_buffer_unref(&mut (*context).hw_frames_ctx);
                (*context).hw_frames_ctx = pool.clone().into_raw();
                *self.pool.borrow_mut() = Some(pool);
                return Ok(());
            }
        }
        Err("the card has no memory for this film".into())
    }

    /// A picture that the decoder made, for those who show it.
    fn give(&self, frame: ff::Frame, cut: &mut Cut) -> Result<Pixels, Fault> {
        let raw = frame.raw();
        // SAFETY: a picture of this format has a texture and the number of its slice in the first two places, and a pool behind it.
        let (texture, slice, size, format) = unsafe {
            let pool = raw.hw_frames_ctx.as_ref().ok_or_else(|| Fault::Other("a picture of the card's without its pool".into()))?;
            let pool = &*pool.data.cast::<ffi::AVHWFramesContext>();
            let texture = raw.data[0].cast::<c_void>();
            let texture = ID3D11Texture2D::from_raw_borrowed(&texture).ok_or_else(|| Fault::Other("a picture of the card's without a texture".into()))?;
            (texture.clone(), raw.data[1] as usize as u32, (pool.width as u32, pool.height as u32), pool.sw_format)
        };
        let layout = layout(format as c_int).ok_or_else(|| Fault::Other(format!("the card made pictures of format {format}")))?;
        let graphics = self.card.0.graphics.number();
        // One is always left for the decoder, which would lose a picture of the film otherwise.
        if !self.copies.get() && self.lent.fetch_add(1, Ordering::AcqRel) + 1 < self.spare.get() {
            return Ok(Pixels::Card(OnCard { texture, slice, layout, size, graphics, keeps: Box::new(Lent { _frame: frame, count: self.lent.clone() }) }));
        }
        if !self.copies.get() { self.lent.fetch_sub(1, Ordering::AcqRel); }
        self.copy(&texture, slice, layout, cut)
    }

    /// The same picture in a texture of our own, without what lies around it. The decoder has its surface back at once.
    fn copy(&self, from: &ID3D11Texture2D, slice: u32, layout: Layout, cut: &mut Cut) -> Result<Pixels, Fault> {
        let wrong = |error: windows::core::Error| if self.card.is_lost() { Fault::Lost } else { Fault::Other(format!("copying a picture on the card: {error}")) };
        // Colours lie on every second dot.
        let (left, top) = (cut.from.0 & !1, cut.from.1 & !1);
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: a question to a texture that lives.
        unsafe { from.GetDesc(&mut desc) };
        let (right, bottom) = ((cut.from.0 + cut.size.0).next_multiple_of(2).min(desc.Width), (cut.from.1 + cut.size.1).next_multiple_of(2).min(desc.Height));
        let size = (right.saturating_sub(left), bottom.saturating_sub(top));
        if size.0 == 0 || size.1 == 0 { return Err(Fault::Other("a picture without any size".into())) }
        cut.from = (cut.from.0 - left, cut.from.1 - top);
        let mut all = self.own.borrow_mut();
        if all.first().is_some_and(|one| one.size != size || one.format != desc.Format) { all.clear() }
        // Nobody else has it any more. What the card still does with it comes before the copy, as all of it goes through one queue.
        let free = all.iter().find(|one| Arc::strong_count(one) == 1).cloned();
        let own = match free {
            Some(own) => own,
            None => {
                let wanted = D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: desc.Format, Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0, SampleDesc: desc.SampleDesc };
                let mut texture = None;
                // SAFETY: it goes into a place that lives on.
                unsafe { self.card.0.graphics.device().CreateTexture2D(&wanted, None, Some(&mut texture)) }.map_err(wrong)?;
                let own = Arc::new(Own { texture: texture.ok_or_else(|| Fault::Other("no texture".into()))?, size, format: desc.Format });
                all.push(own.clone());
                own
            }
        };
        let part = D3D11_BOX { left, top, front: 0, right, bottom, back: 1 };
        {
            let _lock = self.card.0.graphics.lock();
            // SAFETY: both live, have the same format, and the part lies within both. Each slice has one level, so its number is the slice's.
            unsafe { self.card.0.graphics.context().CopySubresourceRegion(&own.texture, 0, 0, 0, 0, from, slice, Some(&part)) }
        }
        Ok(Pixels::Card(OnCard { texture: own.texture.clone(), slice: 0, layout, size, graphics: self.card.0.graphics.number(), keeps: Box::new(Borrowed(own)) }))
    }
}

/// Gives the decoder its surface back.
struct Lent { _frame: ff::Frame, count: Arc<AtomicU32> }
impl Drop for Lent { fn drop(&mut self) { self.count.fetch_sub(1, Ordering::AcqRel); } }
// SAFETY: textures may go from thread to thread, as the device was made for that. Only its count is used here.
struct Borrowed(#[allow(dead_code)] Arc<Own>);
unsafe impl Send for Borrowed {}
unsafe impl Sync for Borrowed {}

pub(crate) fn on_card(hooks: &Hooks, frame: ff::Frame, cut: &mut Cut) -> Result<Pixels, Fault> { hooks.give(frame, cut) }

/// FFmpeg found out what the film is like and asks how its pictures should be made.
unsafe extern "C" fn choose(context: *mut ffi::AVCodecContext, offered: *const Format::Type) -> Format::Type {
    // SAFETY: the context is the one that `Hooks::new` was given, and the list ends with none.
    let hooks = unsafe { &*(*context).opaque.cast::<Hooks>() };
    let work = std::panic::AssertUnwindSafe(|| unsafe {
        let mut next = offered;
        // Once the card failed it isn't in the list any more. The processor could go on here, but with one thread. A new decoder has them all.
        while *next != Format::AV_PIX_FMT_D3D11 { if *next == Format::AV_PIX_FMT_NONE { return hooks.no("the card doesn't decode this") } next = next.add(1) }
        match hooks.surfaces(context) { Ok(()) => Format::AV_PIX_FMT_D3D11, Err(why) => hooks.no(why) }
    });
    std::panic::catch_unwind(work).unwrap_or(Format::AV_PIX_FMT_NONE)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use super::*;
    use crate::clips::Whole;
    use crate::{PictureWish, Pictures};

    #[test]
    fn drivers_that_lie_are_known() {
        let version = |a: u64, b: u64, c: u64, d: u64| a << 48 | b << 32 | c << 16 | d;
        assert!(has_known_fault(INTEL, 0x1912, version(20, 19, 15, 4500), Id::AV_CODEC_ID_HEVC).is_some());
        assert!(has_known_fault(INTEL, 0x1912, version(31, 0, 101, 2111), Id::AV_CODEC_ID_HEVC).is_none());
        assert!(has_known_fault(INTEL, 0x0412, version(31, 0, 101, 2111), Id::AV_CODEC_ID_HEVC).is_some());
        assert!(has_known_fault(INTEL, 0x5916, version(23, 20, 16, 5000), Id::AV_CODEC_ID_VP9).is_some());
        assert!(has_known_fault(NVIDIA, 0x1f11, 0, Id::AV_CODEC_ID_HEVC).is_none());
    }

    /// Wine's Direct3D has no decoders, and some cards neither: then there is a fault and no crash.
    #[test]
    fn a_card_without_decoders_says_so() {
        let Ok(graphics) = Graphics::any() else { return };
        match Card::new(&graphics) { Ok(card) => println!("{} has decoders", card.graphics().name()), Err(fault) => println!("{}: {fault}", graphics.name()) }
        assert!(!graphics.is_lost());
    }

    /// For a real card: `PPLAY_FILM=<a file of less than a minute> cargo test --release -p pplay-decode on_the_card -- --ignored --nocapture`.
    /// Both ways have to give the same pictures at the same times.
    #[test]
    #[ignore]
    fn a_film_on_the_card() {
        let Ok(file) = std::env::var("PPLAY_FILM") else { return };
        let card = Card::new(&Graphics::any().unwrap()).unwrap();
        let film = Whole::open(std::path::Path::new(&file));
        let index = film.streams.iter().position(|stream| stream.setup.raw().codec_type == ffi::AVMediaType::AVMEDIA_TYPE_VIDEO).unwrap();
        let show = |card: Option<&Card>, copies: bool| {
            let mut pictures = Pictures::open(&film.streams[index], card, PictureWish { uses_card: card.is_some(), copies, ..PictureWish::default() }).unwrap();
            // As the screen does it, some wait.
            let (mut held, mut times, began) = (VecDeque::new(), Vec::new(), std::time::Instant::now());
            for packet in film.of(index).map(|place| Some(film.packet(place, 1))).chain([None]) {
                pictures.give(packet).unwrap();
                while let Some(frame) = pictures.take().unwrap() { times.push((frame.at, frame.size)); held.push_back(frame); if held.len() > 6 { held.pop_front(); } }
            }
            println!("{:?}: {} pictures, {:.0} a second. {}", pictures.way(), times.len(), times.len() as f64 / began.elapsed().as_secs_f64(), pictures.news().unwrap_or_default());
            times
        };
        let processor = show(None, false);
        assert!(show(Some(&card), false) == processor && show(Some(&card), true) == processor);
    }
}
