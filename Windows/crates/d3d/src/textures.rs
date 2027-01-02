//! Pictures on the graphics card. They get there on the thread that decoded them, or on one of its own, never on the window's.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use pplay_draw::Picture;
use pplay_draw::scene::PictureInner;
use rustc_hash::{FxHashMap, FxHashSet};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::core::Result;

use crate::graphics::{Graphics, made, name};
use crate::masks::halved;
use crate::plan;

/// Pictures this small go into the atlas with the letters.
pub(crate) const SMALL: u32 = 160;
/// No card takes larger ones.
const LARGEST: u32 = 16384;

/// Takes pictures to the graphics card. Copies share what was taken.
///
/// Call [`Textures::prepare`] on the thread that decoded a picture, before the window gets it. Then it is seen at once. One that was not
/// prepared is taken over by a thread in the background when it is first drawn, and seen a moment later.
#[derive(Clone)]
pub struct Textures(Arc<Shared>);

struct Shared {
    inner: Mutex<Inner>,
    /// Something is in [`Inner::ready`].
    has_news: AtomicBool,
}

struct Inner {
    graphics: Graphics,
    /// There already, or on the way.
    known: FxHashSet<u64>,
    ready: Vec<(u64, Result<Texture>)>,
    on_ready: Option<Arc<dyn Fn() + Send + Sync>>,
    helper: Option<Sender<Picture>>,
}

struct Texture { view: ID3D11ShaderResourceView, bytes: usize, of: Weak<PictureInner>, used: u32, /// The number of its device.
    device: u64 }

impl Textures {
    pub fn new(graphics: &Graphics) -> Textures {
        let inner = Inner { graphics: graphics.clone(), known: FxHashSet::default(), ready: Vec::new(), on_ready: None, helper: None };
        Textures(Arc::new(Shared { inner: Mutex::new(inner), has_news: AtomicBool::new(false) }))
    }

    /// What is called, on some thread, when a picture that was missing is there, so that the window draws again.
    pub fn on_ready(&self, call: impl Fn() + Send + Sync + 'static) { self.lock().on_ready = Some(Arc::new(call)) }

    /// Takes a picture to the graphics card, if it isn't there, and comes back when it is. For any thread but the window's: a poster takes
    /// about a millisecond, a picture as large as the screen ten.
    pub fn prepare(&self, picture: &Picture) {
        if picture.width.max(picture.height) <= SMALL || picture.width == 0 || picture.height == 0 { return }
        let graphics = {
            let mut inner = self.lock();
            if !inner.known.insert(picture.id) { return }
            inner.graphics.clone()
        };
        self.make(picture, &graphics);
    }

    fn make(&self, picture: &Picture, graphics: &Graphics) {
        let texture = upload(picture, graphics);
        if let Err(error) = &texture { log::warn!("a picture of {} by {} can't be drawn: {error}", picture.width, picture.height) }
        let mut inner = self.lock();
        if inner.graphics.number() != graphics.number() { inner.known.remove(&picture.id); return }
        inner.ready.push((picture.id, texture));
        self.0.has_news.store(true, Ordering::Release);
    }

    fn lock(&self) -> MutexGuard<'_, Inner> { self.0.inner.lock().unwrap_or_else(|broken| broken.into_inner()) }

    /// Leaves it to the thread in the background.
    fn ask(&self, picture: &Picture) {
        let mut inner = self.lock();
        if !inner.known.insert(picture.id) { return }
        let helper = inner.helper.get_or_insert_with(|| {
            let (send, wishes) = channel::<Picture>();
            let shared = Arc::downgrade(&self.0);
            let work = move || while let Ok(picture) = wishes.recv() {
                let Some(shared) = shared.upgrade().map(Textures) else { return };
                let graphics = shared.lock().graphics.clone();
                // Nobody has it any more but this thread.
                if picture.downgrade().strong_count() > 1 { shared.make(&picture, &graphics) } else { shared.lock().known.remove(&picture.id); }
                let call = shared.lock().on_ready.clone();
                if let Some(call) = call { call() }
            };
            if let Err(error) = std::thread::Builder::new().name("PPlay pictures".into()).spawn(work) { log::error!("no thread for pictures: {error}") }
            send
        });
        if helper.send(picture.clone()).is_err() { inner.known.remove(&picture.id); inner.helper = None }
    }
}

fn upload(picture: &Picture, graphics: &Graphics) -> Result<Texture> {
    let (mut width, mut height) = (picture.width, picture.height);
    let mut levels: Vec<Vec<u8>> = Vec::new();
    while width > LARGEST || height > LARGEST {
        let next = halved(levels.last().unwrap_or(&picture.pixels), width, height);
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
        levels = vec![next];
    }
    let is_smaller = !levels.is_empty();
    // All the halves down to one pixel. They are made here rather than by the card, because only the window's thread may ask that for it.
    let (mut w, mut h) = (width, height);
    while w > 1 || h > 1 {
        let next = halved(levels.last().unwrap_or(&picture.pixels), w, h);
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
        levels.push(next);
    }
    let first = (!is_smaller).then_some(&picture.pixels);
    let data: Vec<D3D11_SUBRESOURCE_DATA> = first.into_iter().chain(&levels).enumerate().map(|(number, pixels)| D3D11_SUBRESOURCE_DATA {
        pSysMem: pixels.as_ptr() as *const _, SysMemPitch: (width >> number).max(1) * 4, SysMemSlicePitch: 0,
    }).collect();
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: data.len() as u32,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0,
    };
    let (mut texture, mut view) = (None, None);
    // SAFETY: there is one part of data for each level, as large as the level is, and it lives for the call. A device may be used by any thread.
    unsafe {
        graphics.device().CreateTexture2D(&desc, Some(data.as_ptr()), Some(&mut texture))?;
        let texture = made(texture)?;
        name(&texture, &format!("PPlay picture {}", picture.id));
        graphics.device().CreateShaderResourceView(&texture, None, Some(&mut view))?;
    }
    Ok(Texture { view: made(view)?, bytes: width as usize * height as usize * 16 / 3, of: picture.downgrade(), used: 0, device: graphics.number() })
}

/// The textures that are there, on the window's side, where nobody else has to be asked.
pub(crate) struct Kept {
    pub textures: Textures,
    there: FxHashMap<u64, Option<Texture>>,
    bytes: usize,
    now: u32,
    /// So many bytes are kept at most, but for what is seen at the moment.
    pub most: usize,
    /// For tests: a picture is taken over while everybody waits.
    pub waits: bool,
}

impl Kept {
    pub fn new(textures: Textures) -> Kept { Kept { textures, there: FxHashMap::default(), bytes: 0, now: 0, most: 256 << 20, waits: false } }

    pub fn view(&self, picture: u64) -> Option<&ID3D11ShaderResourceView> { self.there.get(&picture)?.as_ref().map(|texture| &texture.view) }
    pub fn bytes(&self) -> usize { self.bytes }

    fn collect(&mut self) {
        if !self.textures.0.has_news.swap(false, Ordering::Acquire) { return }
        let (ready, device) = { let mut inner = self.textures.lock(); (std::mem::take(&mut inner.ready), inner.graphics.number()) };
        for (id, texture) in ready {
            let texture = texture.ok().filter(|texture| texture.device == device).map(|texture| Texture { used: self.now, ..texture });
            self.bytes += texture.as_ref().map_or(0, |texture| texture.bytes);
            if let Some(Some(old)) = self.there.insert(id, texture) { self.bytes -= old.bytes }
        }
    }

    pub fn begin(&mut self) { self.now = self.now.wrapping_add(1); self.collect() }

    /// Lets go of what nobody has any more, and of what was seen longest ago when there is too much.
    pub fn end(&mut self) {
        let is_time = self.now.is_multiple_of(64);
        if self.bytes <= self.most && !is_time { return }
        let mut gone: Vec<u64> =
            self.there.iter().filter(|(_, texture)| texture.as_ref().is_some_and(|texture| texture.of.strong_count() == 0)).map(|(id, _)| *id).collect();
        let mut bytes = self.bytes - gone.iter().filter_map(|id| self.there[id].as_ref()).map(|texture| texture.bytes).sum::<usize>();
        if bytes > self.most {
            let mut old: Vec<(u32, u64, usize)> = self.there.iter().filter_map(|(id, texture)| texture.as_ref().map(|texture| (texture, id)))
                .filter(|(texture, _)| texture.used != self.now && texture.of.strong_count() > 0)
                .map(|(texture, id)| (self.now.wrapping_sub(texture.used), *id, texture.bytes))
                .collect();
            old.sort_unstable_by_key(|(age, ..)| std::cmp::Reverse(*age));
            for (_, id, size) in old { if bytes <= self.most { break } bytes -= size; gone.push(id) }
        }
        self.forget(&gone);
    }

    /// Lets go of everything that isn't in the last picture of the window.
    pub fn trim(&mut self) {
        let gone: Vec<u64> =
            self.there.iter().filter(|(_, texture)| texture.as_ref().is_none_or(|texture| texture.used != self.now)).map(|(id, _)| *id).collect();
        self.forget(&gone);
    }

    fn forget(&mut self, gone: &[u64]) {
        if gone.is_empty() { return }
        for id in gone { if let Some(Some(texture)) = self.there.remove(id) { self.bytes -= texture.bytes } }
        let mut inner = self.textures.lock();
        for id in gone { inner.known.remove(id); }
    }

    /// Everything has to be made again on another device.
    pub fn renew(&mut self, graphics: &Graphics) {
        self.there.clear();
        self.bytes = 0;
        let mut inner = self.textures.lock();
        inner.graphics = graphics.clone();
        inner.known.clear();
        inner.ready.clear();
    }
}

impl plan::Pictures for Kept {
    fn is_ready(&mut self, picture: &Picture) -> bool {
        if let Some(texture) = self.there.get_mut(&picture.id) { return texture.as_mut().map(|texture| texture.used = self.now).is_some() }
        if self.waits {
            self.textures.prepare(picture);
            self.collect();
            return self.view(picture.id).is_some();
        }
        self.textures.ask(picture);
        false
    }
}
