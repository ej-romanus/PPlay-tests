//! The film's pictures on their way to the display: the buffers they are drawn into, and Windows' feedback about them.

use std::time::Instant;

use pplay_d3d::Graphics;
use windows::Win32::Foundation::{HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::core::{Interface, Result};

use super::sleep::Handle;
use super::{Facts, Way};
use crate::pace::{Epoch, SECOND, Tick};

/// What the numbers of a picture mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Form {
    /// sRGB or BT.709 in 8 bits. The painter spreads what is lost over the dots, so a sky has no steps.
    #[default] Usual,
    /// The same in 10 bits, for a display that has them and a film that has it for itself. Windows cuts windows down to 8 without spreading.
    Fine,
    /// BT.2020 with SMPTE 2084, in 10 bits: 1 is 10,000 nits. As HDR10 has it.
    Hdr10,
    /// BT.709 with light as it is, in half floats: 1 is 80 nits, and colours outside go below 0. For drivers that refuse the other one.
    ScRgb,
}
impl Form {
    pub fn is_hdr(self) -> bool { matches!(self, Form::Hdr10 | Form::ScRgb) }
    pub fn format(self) -> DXGI_FORMAT {
        match self { Form::Usual => DXGI_FORMAT_B8G8R8A8_UNORM, Form::Fine | Form::Hdr10 => DXGI_FORMAT_R10G10B10A2_UNORM, Form::ScRgb => DXGI_FORMAT_R16G16B16A16_FLOAT }
    }
    fn space(self) -> DXGI_COLOR_SPACE_TYPE {
        match self {
            Form::Usual | Form::Fine => DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, Form::Hdr10 => DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, Form::ScRgb => DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709,
        }
    }
}

/// Windows' own clock in [`Tick`]s, which is also what [`Instant`] counts.
#[derive(Clone, Copy)]
pub struct Count { zero: i64, by: f64 }
impl Count {
    pub fn new(epoch: Epoch) -> Count {
        let (mut now, mut frequency) = (0, 0);
        // The pair that was read closest together.
        let (zero, _) = (0..5).map(|_| {
            let before = Instant::now();
            // SAFETY: both places live for the calls, which can't fail since Windows XP.
            unsafe { let _ = QueryPerformanceCounter(&mut now); let _ = QueryPerformanceFrequency(&mut frequency); }
            let after = Instant::now();
            let middle = before + (after - before) / 2;
            (now - (epoch.tick(middle) as f64 * frequency as f64 / SECOND) as i64, after - before)
        }).min_by_key(|(_, took)| *took).unwrap_or_default();
        Count { zero, by: SECOND / frequency.max(1) as f64 }
    }
    pub fn tick(&self, count: i64) -> Tick { ((count - self.zero) as f64 * self.by) as Tick }
}

enum Kind {
    Chain { chain: IDXGISwapChain1, view: Option<ID3D11RenderTargetView>, room: Option<Handle>, flags: DXGI_SWAP_CHAIN_FLAG, media: Option<IDXGISwapChainMedia> },
    /// For a window that puts the film into its own picture: one that is seen, one on its way there, and one that is drawn.
    Textures { all: Vec<(ID3D11Texture2D, ID3D11RenderTargetView)>, at: usize },
}
pub struct Chain {
    kind: Kind,
    pub size: (u32, u32), pub form: Form,
    /// It said that it takes a picture, and there was none since. It says so only once.
    has_room: bool,
    /// There is something in it that wasn't handed over yet.
    pub is_drawn: bool,
    /// Numbers of its pictures begin after this one.
    base: u32,
    pub count: u32,
    told: u32,
    /// When the last ones were handed over.
    sent: [Tick; 16],
}

/// One that is seen, one that waits for its refresh, one that is drawn, and one more for when Windows takes its time.
const BUFFERS: u32 = 4;
/// How many may wait: one, and as many as are handed over early because Windows takes its time.
const WAITING: u32 = 1 + crate::pace::MOST_EARLY as u32;

impl Chain {
    pub fn new(graphics: &Graphics, window: HWND, way: Way, size: (u32, u32), facts: &Facts, is_alone: bool, base: u32) -> Result<Chain> {
        let mut result = Err(windows::core::Error::empty());
        for form in forms(graphics, window, way, facts, is_alone) {
            result = match way { Way::Texture => textures(graphics, size, form), _ => chain(graphics, window, way, size, form) }
                .map(|kind| Chain { kind, size, form, has_room: false, is_drawn: false, base, count: 0, told: 0, sent: [0; 16] });
            match &result { Ok(_) => break, Err(error) => log::info!("no pictures in the form {form:?}: {error}") }
        }
        let made = result?;
        if made.form == Form::Hdr10 { made.say_light(facts) }
        Ok(made)
    }

    pub fn content(&self) -> Option<&IDXGISwapChain1> { match &self.kind { Kind::Chain { chain, .. } => Some(chain), Kind::Textures { .. } => None } }

    /// What the numbers mean for a television. They are those of the picture as it is drawn, which fits the display already: with the film's own it would darken it a
    /// second time.
    fn say_light(&self, facts: &Facts) {
        let Kind::Chain { chain, .. } = &self.kind else { return };
        let Ok(chain) = chain.cast::<IDXGISwapChain4>() else { return };
        let (peak, full) = (if facts.peak >= 80.0 { facts.peak.min(10000.0) } else { 1000.0 }, if facts.full >= 80.0 { facts.full.min(10000.0) } else { 400.0 });
        let point = |x: f64, y: f64| [(x * 50000.0) as u16, (y * 50000.0) as u16];
        let light = DXGI_HDR_METADATA_HDR10 {
            RedPrimary: point(0.708, 0.292), GreenPrimary: point(0.170, 0.797), BluePrimary: point(0.131, 0.046), WhitePoint: point(0.3127, 0.3290), MaxMasteringLuminance: peak as u32,
            MinMasteringLuminance: (facts.least.max(0.0) * 10000.0) as u32, MaxContentLightLevel: peak as u16, MaxFrameAverageLightLevel: full as u16,
        };
        // SAFETY: a plain structure, read as the bytes it is for the call.
        let bytes = unsafe { std::slice::from_raw_parts((&raw const light).cast::<u8>(), size_of_val(&light)) };
        let _ = unsafe { chain.SetHDRMetaData(DXGI_HDR_METADATA_TYPE_HDR10, Some(bytes)) };
    }

    /// Which one it is: the later, the larger.
    pub fn number(&self) -> u32 { self.base >> 20 }

    /// Another size for the same one. Only where nobody sees what is in between.
    pub fn resize(&mut self, graphics: &Graphics, size: (u32, u32)) -> Result<()> {
        if self.size == size { return Ok(()) }
        match &mut self.kind {
            Kind::Chain { chain, view, flags, .. } => {
                // Nobody may hold the old buffers any more.
                *view = None;
                let _lock = graphics.lock();
                // SAFETY: the context is held. The same number, format and flags as it was made with.
                unsafe {
                    graphics.context().OMSetRenderTargets(None, None);
                    chain.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, *flags)?;
                }
            }
            Kind::Textures { .. } => self.kind = textures(graphics, size, self.form)?,
        }
        self.size = size;
        Ok(())
    }

    /// What to wait for before it can take another one. `None`: nothing.
    pub fn room(&self) -> Option<HANDLE> { match &self.kind { Kind::Chain { room: Some(room), .. } if !self.has_room => Some(room.0), _ => None } }
    /// Somebody waited for [`Chain::room`], and it came.
    pub fn got_room(&mut self) { self.has_room = true }
    pub fn has_room(&mut self) -> bool {
        // SAFETY: the handle lives as long as the chain.
        let has = self.room().is_none_or(|room| unsafe { WaitForSingleObject(room, 0) } == WAIT_OBJECT_0);
        self.has_room |= has;
        has
    }

    /// Where the next picture is drawn.
    pub fn view(&mut self, graphics: &Graphics) -> Result<ID3D11RenderTargetView> {
        match &mut self.kind {
            Kind::Textures { all, at } => Ok(all[*at].1.clone()),
            Kind::Chain { view: Some(view), .. } => Ok(view.clone()),
            Kind::Chain { view, chain, .. } => {
                let mut made = None;
                // SAFETY: the first buffer is always the one to draw to, whichever that is.
                unsafe { graphics.device().CreateRenderTargetView(&chain.GetBuffer::<ID3D11Texture2D>(0)?, None, Some(&mut made))? };
                let made = made.ok_or_else(windows::core::Error::empty)?;
                *view = Some(made.clone());
                Ok(made)
            }
        }
    }

    /// Hands over what was drawn. Returns its number, and the picture itself where the window wants it.
    pub fn present(&mut self, graphics: &Graphics, now: Tick, at_once: bool) -> Result<(u32, Option<ID3D11Texture2D>)> {
        self.count += 1;
        self.sent[self.count as usize % 16] = now;
        let mut picture = None;
        match &mut self.kind {
            Kind::Chain { chain, .. } => {
                let _lock = graphics.lock();
                // SAFETY: the context is held, as this uses it. There is room, so it doesn't wait. A window that is covered is no error.
                unsafe { chain.Present(1, if at_once && self.count > 1 { DXGI_PRESENT_RESTART } else { DXGI_PRESENT(0) }) }.ok()?;
            }
            Kind::Textures { all, at } => {
                // Nobody else gives the work to the card.
                let _lock = graphics.lock();
                // SAFETY: the context is held.
                unsafe { graphics.context().Flush() };
                picture = Some(all[*at].0.clone());
                *at = (*at + 1) % all.len();
            }
        }
        self.has_room = false;
        Ok((self.base + self.count, picture))
    }

    /// The last of its pictures that came to the display, and when. `period`: of a refresh.
    pub fn seen(&mut self, count: &Count, period: f64) -> Option<(u32, Tick)> {
        let Kind::Chain { chain, .. } = &self.kind else { return None };
        let mut says = DXGI_FRAME_STATISTICS::default();
        // SAFETY: the place lives for the call. After a change of the display it fails once, and some drivers say yes and nothing.
        unsafe { chain.GetFrameStatistics(&mut says) }.ok()?;
        if says.PresentCount == 0 || says.SyncQPCTime == 0 || says.PresentCount == self.told || says.PresentCount > self.count { return None }
        self.told = says.PresentCount;
        // What it says is the last refresh, and the picture may have come some before.
        let since = says.SyncRefreshCount.wrapping_sub(says.PresentRefreshCount) as i32;
        if !(0..1000).contains(&since) { return None }
        let at = count.tick(says.SyncQPCTime) - (since as f64 * period) as Tick;
        // Nothing is seen before it was handed over, but there are drivers that say so. Then nobody knows anything.
        let is_old = self.count - says.PresentCount >= 16;
        (!is_old && at >= self.sent[says.PresentCount as usize % 16]).then_some((self.base + says.PresentCount, at))
    }

    /// Whether the display takes the film by itself (`true`), or Windows puts the window together first.
    pub fn is_direct(&self) -> Option<bool> {
        let Kind::Chain { media: Some(media), .. } = &self.kind else { return None };
        let mut says = DXGI_FRAME_STATISTICS_MEDIA::default();
        // SAFETY: as above.
        unsafe { media.GetFrameStatisticsMedia(&mut says) }.ok()?;
        match says.CompositionMode { DXGI_FRAME_PRESENTATION_MODE_COMPOSED => Some(false), DXGI_FRAME_PRESENTATION_MODE_OVERLAY => Some(true), _ => None }
    }
}

/// What to try, the best first.
fn forms(graphics: &Graphics, window: HWND, way: Way, facts: &Facts, is_alone: bool) -> Vec<Form> {
    if way == Way::Texture { return vec![Form::Usual] }
    if facts.is_hdr { return vec![Form::Hdr10, Form::ScRgb, Form::Usual] }
    // AMD's drivers show ordinary films in 10 bits with wrong tones now and then, which Kodi found out.
    // SAFETY: a question to an object that lives.
    let is_amd = unsafe { graphics.adapter().GetDesc() }.is_ok_and(|desc| desc.VendorId == 0x1002);
    if is_alone && !is_amd && super::output_of(window).and_then(|output| output.cast::<IDXGIOutput6>().ok()).and_then(|output| unsafe { output.GetDesc1() }.ok()).is_some_and(|desc| desc.BitsPerColor >= 10) {
        return vec![Form::Fine, Form::Usual]
    }
    vec![Form::Usual]
}

fn chain(graphics: &Graphics, window: HWND, way: Way, size: (u32, u32), form: Form) -> Result<Kind> {
    let mut desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: size.0.max(1), Height: size.1.max(1), Format: form.format(), SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: BUFFERS, Scaling: if way == Way::Planes { DXGI_SCALING_STRETCH } else { DXGI_SCALING_NONE }, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        // Only a picture that nothing shines through can go to the display as it is.
        AlphaMode: DXGI_ALPHA_MODE_IGNORE, ..Default::default()
    };
    let waits = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0;
    let mut result = Err(windows::core::Error::empty());
    for flags in [waits | DXGI_SWAP_CHAIN_FLAG_FULLSCREEN_VIDEO.0, waits, 0] {
        desc.Flags = flags as u32;
        // SAFETY: plain calls with objects that live.
        result = unsafe {
            if way == Way::Planes { graphics.factory().CreateSwapChainForComposition(graphics.device(), &desc, None) }
            else { graphics.factory().CreateSwapChainForHwnd(graphics.device(), window, &desc, None, None) }
        };
        if result.is_ok() { break }
    }
    let chain = result?;
    // SAFETY: as above.
    unsafe {
        // Alt and Enter are the app's.
        if way == Way::Window { let _ = graphics.factory().MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES); }
        match chain.cast::<IDXGISwapChain3>() {
            Ok(chain) => {
                let can = chain.CheckColorSpaceSupport(form.space()).is_ok_and(|can| can & DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT.0 as u32 != 0);
                if (can || !form.is_hdr()) && chain.SetColorSpace1(form.space()).is_ok() {} else if form != Form::Usual { return Err(DXGI_ERROR_UNSUPPORTED.into()) }
            }
            Err(error) => if form != Form::Usual { return Err(error) },
        }
    }
    let mut room = None;
    if desc.Flags & waits as u32 != 0 && let Ok(chain) = chain.cast::<IDXGISwapChain2>() {
        // SAFETY: as above. The handle is ours from now on.
        unsafe { chain.SetMaximumFrameLatency(WAITING)?; room = Some(Handle(chain.GetFrameLatencyWaitableObject())).filter(|room| !room.0.is_invalid()) }
    }
    Ok(Kind::Chain { media: chain.cast().ok(), chain, view: None, room, flags: DXGI_SWAP_CHAIN_FLAG(desc.Flags as i32) })
}

fn textures(graphics: &Graphics, size: (u32, u32), form: Form) -> Result<Kind> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: size.0.max(1), Height: size.1.max(1), MipLevels: 1, ArraySize: 1, Format: form.format(), SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, ..Default::default()
    };
    let all = (0..3).map(|_| {
        let (mut texture, mut view) = (None, None);
        // SAFETY: what comes back goes into places that live on.
        unsafe {
            graphics.device().CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = texture.ok_or_else(windows::core::Error::empty)?;
            graphics.device().CreateRenderTargetView(&texture, None, Some(&mut view))?;
            Ok((texture, view.ok_or_else(windows::core::Error::empty)?))
        }
    });
    Ok(Kind::Textures { all: all.collect::<Result<_>>()?, at: 0 })
}

/// The card was taken out, hung, or its driver was renewed.
pub fn is_loss(error: &windows::core::Error) -> bool {
    [DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DRIVER_INTERNAL_ERROR].contains(&error.code())
}
