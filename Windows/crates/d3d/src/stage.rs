//! The window's place on the screen: below, a plane for the film's own pictures, which the film's engine shows whenever it wants; above, the
//! interface, drawn only when something of it changes. Windows puts both together, or, where nothing of the interface is seen, hands the
//! film's plane to the display as it is.

use pplay_draw::{Picture, Rect, Renderer, Scene, Xf};
use windows::Win32::Foundation::{CloseHandle, DXGI_STATUS_OCCLUDED, HANDLE, HWND, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::WaitForSingleObjectEx;
use windows::core::{IUnknown, Interface, Result};
use windows_numerics::Matrix3x2;

use crate::draw::{D3d, Film, Offscreen};
use crate::graphics::{Graphics, made, name};
use crate::textures::Textures;

/// The film, for its plane. All in pixels of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Plane {
    /// A swap chain made for composition, or a surface made from a handle.
    pub content: IUnknown,
    /// Of its pictures.
    pub size: (u32, u32),
    /// Where they go. They are stretched to it, so a plane that is as large as its pictures costs the least.
    pub area: Rect,
    /// On top of that, such as for a film that flies into its place.
    pub xf: Xf,
    /// How round its corners are: upper left, upper right, lower right, lower left. Parts of circles.
    pub corners: [f32; 4],
}

impl Plane {
    /// All of a window, as most films are shown.
    pub fn filling(content: IUnknown, size: (u32, u32)) -> Plane {
        Plane { content, size, area: pplay_draw::rect(0.0, 0.0, size.0 as f64, size.1 as f64), xf: Xf::ID, corners: [0.0; 4] }
    }
}

/// What showing a picture came to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// Something was different from the picture before, and so the screen got a new one.
    pub is_new: bool,
    /// Draw once more if nothing moves any more: letters whose size was changing will be sharp then.
    pub wants_again: bool,
    /// Nobody can see the window. There is no need to draw until that changes.
    pub is_hidden: bool,
    /// The graphics card was lost, or is another one now. Everything that others made with [`Stage::graphics`] has to be made again, and the
    /// film's plane is empty.
    pub is_renewed: bool,
}

struct Planes {
    device: IDCompositionDevice,
    _target: IDCompositionTarget,
    root: IDCompositionVisual,
    frame: IDCompositionVisual,
    film: IDCompositionVisual,
    interface: IDCompositionVisual,
}

struct Screen {
    planes: Option<Planes>,
    chain: IDXGISwapChain1,
    back: Option<ID3D11RenderTargetView>,
    size: (u32, u32),
    flags: DXGI_SWAP_CHAIN_FLAG,
    /// Tells when the screen is ready for another picture.
    waitable: Option<HANDLE>,
    /// It said so already, and no picture was shown since. It says so only once.
    is_ready: bool,
    /// How many pictures were shown since the buffers were made.
    shown: usize,
    /// The interface's plane is in the tree.
    is_in: bool,
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: the handle is ours, and nobody waits for it once the stage is gone.
        if let Some(handle) = self.waitable.take() { let _ = unsafe { CloseHandle(handle) }; }
    }
}

pub struct Stage {
    window: HWND,
    graphics: Graphics,
    d3d: D3d,
    screen: Option<Screen>,
    size: (u32, u32),
    plane: Option<Plane>,
    is_renewed: bool,
    may_use_planes: bool,
}

/// One that is on the screen and one that is drawn. A third would only make everything later.
const BUFFERS: u32 = 2;

/// Whether Windows can put planes together. Everywhere but under Wine. Such a window should be made with `WS_EX_NOREDIRECTIONBITMAP`, and
/// one without planes must not.
pub fn has_planes() -> bool {
    // SAFETY: without a device of ours it is only a question.
    unsafe { DCompositionCreateDevice::<_, IDCompositionDevice>(None) }.is_ok()
}

impl Stage {
    /// - `size`: of the window's inside, in pixels.
    pub fn new(window: HWND, size: (u32, u32)) -> Result<Stage> { Stage::with(window, size, true) }

    /// - `planes`: `false` for one picture with everything in it, even where Windows could do better. It is the way out for broken drivers.
    pub fn with(window: HWND, size: (u32, u32), planes: bool) -> Result<Stage> {
        let graphics = Graphics::for_window(window)?;
        let d3d = D3d::new(&graphics, &Textures::new(&graphics))?;
        let screen = Screen::new(window, &graphics, size, planes)?;
        log::info!("draws with {}, {}", graphics.name(), if screen.planes.is_some() { "the film in a plane of its own" } else { "everything in one picture" });
        Ok(Stage { window, graphics, d3d, screen: Some(screen), size, plane: None, is_renewed: false, may_use_planes: planes })
    }

    /// For the film's engine too. Its [`Graphics::number`] changes when it is another one.
    pub fn graphics(&self) -> &Graphics { &self.graphics }
    /// Takes pictures to the graphics card, from any thread. It stays the same when the graphics card is another one.
    pub fn textures(&self) -> &Textures { self.d3d.textures() }
    pub fn d3d(&mut self) -> &mut D3d { &mut self.d3d }
    /// The film has a plane of its own here. Otherwise it has to come as a texture, with [`Stage::set_film_texture`].
    pub fn has_planes(&self) -> bool { self.screen.as_ref().is_some_and(|screen| screen.planes.is_some()) }
    pub fn size(&self) -> (u32, u32) { self.size }

    /// The window has another size. The picture follows with the next [`Stage::show`], so that there is never an empty one in between. Draw at
    /// once, before the window's message is answered.
    pub fn resize(&mut self, size: (u32, u32)) { self.size = size }

    /// Puts the film into its plane, or moves it there. `None` takes it out.
    pub fn set_film(&mut self, plane: Option<Plane>) -> Result<()> {
        if self.plane == plane { return Ok(()) }
        if let Some(Screen { planes: Some(planes), .. }) = &self.screen { planes.set_film(self.plane.as_ref(), plane.as_ref())? }
        self.plane = plane;
        Ok(())
    }

    /// For a window without planes: the film's newest picture, drawn where the scene has the film. Call it, and then [`Stage::show`], for every one.
    /// The texture must be made on [`Stage::graphics`], and may be looked at by shaders.
    pub fn set_film_texture(&mut self, texture: Option<&ID3D11Texture2D>) -> Result<()> {
        let Some(texture) = texture else { self.d3d.set_film(Film::Behind); return Ok(()) };
        let (mut desc, mut view) = (Default::default(), None);
        // SAFETY: the texture lives, and what comes back goes into places that live on.
        unsafe {
            texture.GetDesc(&mut desc);
            self.graphics.device().CreateShaderResourceView(texture, None, Some(&mut view))?;
        }
        self.d3d.set_film(Film::Texture(made(view)?, desc.Width, desc.Height));
        Ok(())
    }

    // Nobody takes pictures from a plane that isn't in the tree, so there is nothing to wait for then.
    /// What has to be waited for before the next picture is drawn, so that it shows what is newest. `None` when it may be drawn at once. Whoever
    /// waited says so with [`Stage::waited`].
    pub fn waits_for(&self) -> Option<HANDLE> { self.screen.as_ref().filter(|screen| !screen.is_ready && screen.is_in).and_then(|screen| screen.waitable) }
    pub fn waited(&mut self) { if let Some(screen) = &mut self.screen { screen.is_ready = true } }

    /// Waits until the screen takes another picture, or so many milliseconds. `false` when it still doesn't.
    pub fn wait(&mut self, most: u32) -> bool {
        let Some(handle) = self.waits_for() else { return true };
        // SAFETY: the handle lives as long as the screen.
        let is_ready = unsafe { WaitForSingleObjectEx(handle, most, true) } == WAIT_OBJECT_0;
        if is_ready { self.waited() }
        is_ready
    }

    /// Draws a scene and shows it. If it looks the same as the one before, nothing is drawn and nothing is shown.
    /// - `waits`: it comes with the display's next picture, and this waits for the one before. Otherwise it comes as soon as it can, never torn.
    pub fn show(&mut self, scene: &Scene, waits: bool) -> Result<Shown> {
        if self.size.0 == 0 || self.size.1 == 0 { return Ok(Shown { is_hidden: true, is_renewed: std::mem::take(&mut self.is_renewed), ..Shown::default() }) }
        if self.screen.is_none() || self.graphics.is_lost() { self.renew()? }
        let mut result = self.try_show(scene, waits);
        if let Err(error) = &result && (is_loss(error) || self.graphics.is_lost()) {
            log::warn!("the graphics card was lost: {error}");
            self.renew()?;
            result = self.try_show(scene, waits);
        }
        let is_renewed = std::mem::take(&mut self.is_renewed);
        result.map(|shown| Shown { is_renewed, ..shown }).inspect_err(|_| self.is_renewed = is_renewed)
    }

    fn try_show(&mut self, scene: &Scene, waits: bool) -> Result<Shown> {
        let Stage { d3d, screen: Some(screen), size, plane, graphics, .. } = self else { return Ok(Shown::default()) };
        screen.fit(*size)?;
        let age = if screen.planes.is_some() && screen.shown >= BUFFERS as usize { BUFFERS as usize } else { 0 };
        let drawn = d3d.draw(scene, || Ok((screen.back(graphics)?, age)), *size)?;
        let mut shown = Shown { wants_again: drawn.wants_again, ..Shown::default() };
        if let Some([left, top, right, bottom]) = drawn.changed {
            let mut part = RECT { left, top, right, bottom };
            let is_part = screen.shown > 0 && (left, top, right as u32, bottom as u32) != (0, 0, size.0, size.1);
            let parts = DXGI_PRESENT_PARAMETERS {
                DirtyRectsCount: is_part as u32,
                pDirtyRects: if is_part { &mut part } else { std::ptr::null_mut() },
                ..Default::default()
            };
            // The first one in a new size takes the place of all that still wait.
            let flags = if screen.shown == 0 { DXGI_PRESENT_RESTART } else { DXGI_PRESENT(0) };
            let result = {
                let _lock = graphics.lock();
                // SAFETY: what is pointed to lives for the call.
                unsafe { screen.chain.Present1(waits as u32, flags, &parts) }
            };
            if result.is_err() { d3d.forget(); result.ok()? }
            shown.is_new = true;
            shown.is_hidden = result == DXGI_STATUS_OCCLUDED;
            screen.shown += 1;
            screen.is_ready = false;
        }
        // Where only the film is seen, the interface's plane goes, after its last picture, which is empty. It comes back with its first.
        let is_needed = drawn.shows || plane.is_none();
        if is_needed != screen.is_in && let Some(planes) = &screen.planes { planes.set_interface(is_needed)?; screen.is_in = is_needed }
        Ok(shown)
    }

    /// The displays changed, or the window went to another one. When that hangs on another graphics card everything is made again there, which
    /// the next [`Stage::show`] tells.
    pub fn displays_changed(&mut self) -> Result<()> {
        let card = Graphics::luid_for(self.window);
        if card.is_some_and(|card| card != self.graphics.luid()) { self.renew()? }
        Ok(())
    }

    /// Makes everything again.
    pub fn renew(&mut self) -> Result<()> {
        // A window can have only one of each at a time, so the old ones go first.
        self.screen = None;
        self.plane = None;
        {
            let _lock = self.graphics.lock();
            // SAFETY: the context is held. What was given up is really gone after this.
            unsafe { self.graphics.context().ClearState(); self.graphics.context().Flush() }
        }
        let graphics = Graphics::for_window(self.window)?;
        self.d3d.renew(&graphics)?;
        self.screen = Some(Screen::new(self.window, &graphics, self.size, self.may_use_planes)?);
        self.graphics = graphics;
        self.is_renewed = true;
        Ok(())
    }

    /// A scene as a picture in memory, as it would be on the screen but for a film in its own plane.
    pub fn picture(&self, scene: &Scene) -> Result<Picture> {
        let mut away = Offscreen::new(&self.graphics)?;
        away.d3d.set_film(self.d3d.film().clone());
        for _ in 0..3 { if !away.show(scene)?.wants_again { break } }
        away.read_back()
    }
}

impl Renderer for Stage {
    fn draw(&mut self, scene: &Scene) { if let Err(error) = self.show(scene, false) { log::error!("nothing was drawn: {error}") } }
}

fn is_loss(error: &windows::core::Error) -> bool {
    [DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DRIVER_INTERNAL_ERROR].contains(&error.code())
}

impl Screen {
    fn new(window: HWND, graphics: &Graphics, size: (u32, u32), planes: bool) -> Result<Screen> {
        let size = (size.0.max(1), size.1.max(1));
        let mut desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0,
            Height: size.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: BUFFERS, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32, ..Default::default()
        };
        let factory = graphics.factory();
        let made = if planes { Screen::planes(window, graphics, &desc) } else { Err(windows::core::Error::empty()) };
        let (planes, chain) = match made {
            Ok((planes, chain)) => (Some(planes), chain),
            Err(error) => {
                log::info!("no planes: {error}");
                (desc.Scaling, desc.AlphaMode) = (DXGI_SCALING_NONE, DXGI_ALPHA_MODE_IGNORE);
                // SAFETY: the window lives, and so does everything else for the calls.
                let chain = unsafe { factory.CreateSwapChainForHwnd(graphics.device(), window, &desc, None, None) };
                let chain = match chain {
                    Ok(chain) => chain,
                    Err(_) => { desc.Flags = 0; unsafe { factory.CreateSwapChainForHwnd(graphics.device(), window, &desc, None, None)? } }
                };
                // Alt and Enter are the app's.
                let _ = unsafe { factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES) };
                (None, chain)
            }
        };
        let mut waitable = None;
        if desc.Flags != 0 && let Ok(chain) = chain.cast::<IDXGISwapChain2>() {
            // SAFETY: the chain lives. The handle is ours from now on.
            unsafe {
                chain.SetMaximumFrameLatency(1)?;
                waitable = Some(chain.GetFrameLatencyWaitableObject()).filter(|handle| !handle.is_invalid());
            }
        }
        Ok(Screen {
            is_in: planes.is_some(),
            planes,
            chain,
            back: None,
            size,
            flags: DXGI_SWAP_CHAIN_FLAG(desc.Flags as i32),
            waitable,
            is_ready: false,
            shown: 0,
        })
    }

    fn planes(window: HWND, graphics: &Graphics, desc: &DXGI_SWAP_CHAIN_DESC1) -> Result<(Planes, IDXGISwapChain1)> {
        // SAFETY: plain calls with objects that live.
        unsafe {
            let device: IDCompositionDevice = DCompositionCreateDevice(&graphics.device().cast::<IDXGIDevice>()?)?;
            let chain = graphics.factory().CreateSwapChainForComposition(graphics.device(), desc, None)?;
            let target = device.CreateTargetForHwnd(window, true)?;
            let (root, frame, film, interface) = (device.CreateVisual()?, device.CreateVisual()?, device.CreateVisual()?, device.CreateVisual()?);
            interface.SetContent(&chain)?;
            frame.AddVisual(&film, false, None)?;
            root.AddVisual(&frame, false, None)?;
            root.AddVisual(&interface, true, &frame)?;
            target.SetRoot(&root)?;
            device.Commit()?;
            Ok((Planes { device, _target: target, root, frame, film, interface }, chain))
        }
    }

    fn fit(&mut self, size: (u32, u32)) -> Result<()> {
        if self.size == size { return Ok(()) }
        // Nobody may hold the old buffers any more.
        self.back = None;
        // SAFETY: the same number, format and flags as it was made with.
        unsafe { self.chain.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, self.flags)? };
        (self.size, self.shown) = (size, 0);
        Ok(())
    }

    fn back(&mut self, graphics: &Graphics) -> Result<ID3D11RenderTargetView> {
        if let Some(back) = &self.back { return Ok(back.clone()) }
        let mut view = None;
        // SAFETY: the first buffer is always the one to draw to.
        unsafe {
            let texture: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            name(&texture, "PPlay window");
            graphics.device().CreateRenderTargetView(&texture, None, Some(&mut view))?;
        }
        let view = made(view)?;
        self.back = Some(view.clone());
        Ok(view)
    }
}

impl Planes {
    fn set_interface(&self, is_in: bool) -> Result<()> {
        // SAFETY: all of them live, and it is in the tree exactly when it is taken out.
        unsafe {
            if is_in { self.root.AddVisual(&self.interface, true, &self.frame)? } else { self.root.RemoveVisual(&self.interface)? }
            self.device.Commit()
        }
    }

    /// The film stretches inside a frame, and the frame moves, turns and has round corners. What needs none of that is left out, so that
    /// Windows can hand the film to the display as it is.
    fn set_film(&self, before: Option<&Plane>, plane: Option<&Plane>) -> Result<()> {
        // SAFETY: all of them live, and what is pointed to lives for the calls.
        unsafe {
            let Some(plane) = plane else {
                self.film.SetContent(None)?;
                return self.device.Commit();
            };
            if before.is_none_or(|before| before.content != plane.content) { self.film.SetContent(&plane.content)? }
            let Rect { x, y, w, h } = plane.area;
            let (across, down) = (w / plane.size.0.max(1) as f64, h / plane.size.1.max(1) as f64);
            let fits = |by: f64, size: u32| ((by - 1.0) * size as f64).abs() < 0.01;
            if fits(across, plane.size.0) && fits(down, plane.size.1) { self.film.SetTransform(None)? } else {
                self.film.SetTransform2(&Matrix3x2 { M11: across as f32, M12: 0.0, M21: 0.0, M22: down as f32, M31: 0.0, M32: 0.0 })?;
            }
            if plane.xf == Xf::ID {
                self.frame.SetTransform(None)?;
                self.frame.SetOffsetX2(x as f32)?;
                self.frame.SetOffsetY2(y as f32)?;
            } else {
                let all = plane.xf.then_in(Xf::moved(x, y));
                self.frame.SetOffsetX2(0.0)?;
                self.frame.SetOffsetY2(0.0)?;
                self.frame.SetTransform2(&Matrix3x2 {
                    M11: all.a as f32,
                    M12: all.b as f32,
                    M21: all.c as f32,
                    M22: all.d as f32,
                    M31: all.e as f32,
                    M32: all.f as f32,
                })?;
            }
            if plane.corners == [0.0; 4] {
                // Its pictures end where its area does.
                self.frame.SetClip(None)?;
            } else if before.is_none_or(|before| (before.area.w, before.area.h, before.corners) != (w, h, plane.corners)) {
                let clip = self.device.CreateRectangleClip()?;
                clip.SetLeft2(0.0)?;
                clip.SetTop2(0.0)?;
                clip.SetRight2(w as f32)?;
                clip.SetBottom2(h as f32)?;
                let [one, two, three, four] = plane.corners;
                (clip.SetTopLeftRadiusX2(one)?, clip.SetTopLeftRadiusY2(one)?);
                (clip.SetTopRightRadiusX2(two)?, clip.SetTopRightRadiusY2(two)?);
                (clip.SetBottomRightRadiusX2(three)?, clip.SetBottomRightRadiusY2(three)?);
                (clip.SetBottomLeftRadiusX2(four)?, clip.SetBottomLeftRadiusY2(four)?);
                self.frame.SetClip(&clip)?;
            }
            self.device.Commit()
        }
    }
}
