//! The film's own plane in the window, for a graphics card.
//!
//! Pictures are always as large as the window, with the black bars drawn in: then Windows can hand them to the display as they are, and words have room below the
//! film. When the window gets another size, a second row of buffers in that size is made and gets the picture, and only then it takes the place of the first. Until
//! the window put it there, [`Fresh::area`] says where the old one goes, so nothing is ever empty, and nothing stretched in one direction.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pplay_d3d::{Graphics, Plane};
use pplay_draw::{Rect, Xf};
use pplay_reel::{Fault, Frame, Seconds};
use pplay_words::Sheet;
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Graphics::Direct3D11::ID3D11RenderTargetView;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput, IDXGISwapChain1};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::core::{IUnknown, Interface};

use crate::pace::{Epoch, SECOND, Tick};
use crate::run::{News, Screen};
use crate::screen::{Fit, place, stretched};
use crate::{Orders, Show};

mod chain;
mod meter;
pub mod modes;
mod painter;
pub(crate) mod sleep;

pub use chain::Form;
use chain::{Chain, Count, is_loss};
use meter::Meter;
use sleep::Sleeper;

/// How the film comes into its window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Way {
    /// A plane below the window's own pictures, which [`News::Plane`] brings. For [`pplay_d3d::Stage::set_film`].
    #[default] Planes,
    /// One picture after the other by [`News::Picture`], for a window that can't have planes. For [`pplay_d3d::Stage::set_film_texture`].
    Texture,
    /// All of a window that nobody else draws into.
    Window,
}

/// What a display can do, as `pplay_window::Display` says it. Light is in nits, and 0 where nobody knows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facts { pub hertz: f64, pub is_hdr: bool, /// What a small part can, and the whole screen.
    pub peak: f32, pub full: f32, pub least: f32, /// What Windows shows white at.
    pub white: f32 }
impl Default for Facts { fn default() -> Facts { Facts { hertz: 60.0, is_hdr: false, peak: 0.0, full: 0.0, least: 0.0, white: 0.0 } } }

/// Where the film is shown.
#[derive(Clone)]
pub struct Home { /// As `pplay_window::Window::handle` gives it.
    pub window: isize, /// That of the window's stage.
    pub graphics: Graphics, pub way: Way, /// Of the window's inside, in pixels.
    pub size: (u32, u32), pub facts: Facts }

/// What a picture is drawn into.
pub struct Target<'a> {
    pub graphics: &'a Graphics,
    pub view: &'a ID3D11RenderTargetView,
    /// Of all of it. What the film doesn't cover has to be drawn black.
    pub size: (u32, u32),
    /// Where the film goes, and the same as whole pixels. Parts of it can be outside.
    pub fit: &'a Fit, pub film: Rect,
    pub form: Form, pub facts: Facts,
    pub words: Option<&'a Sheet>,
}

/// Who draws. It is made, used and dropped on the showing thread. It holds [`Graphics::lock`] by itself while it uses the context, and no longer.
pub trait Paint: 'static {
    /// How a film shall look.
    type Look: Send + 'static;
    /// It knows by itself how long the graphics card takes, and says so with [`Paint::took`]. Otherwise it is measured here.
    const MEASURES: bool = false;
    fn set(&mut self, look: &Self::Look);
    /// Another film begins, or none.
    fn forget(&mut self) {}
    /// Work ahead on one that comes later, in a window of that size.
    fn prepare(&mut self, _frame: &Arc<Frame>, _size: (u32, u32)) {}
    /// Returns whether it is worth drawing again a moment later.
    fn draw(&mut self, frame: &Arc<Frame>, target: &Target) -> windows::core::Result<bool>;
    /// The device gets too hot, or is on a low battery, and so many pictures came too late since the last time.
    fn ease(&mut self, _is_hot: bool, _drops: u32) {}
    /// For a picture with all that belongs to it, in seconds.
    fn took(&self) -> f64 { 0.0 }
}
/// Makes a painter for a graphics card, and another one when that is another card.
pub type Make<P> = Box<dyn FnMut(&Graphics) -> windows::core::Result<P> + Send>;
/// Something to be asked of the painter, with the picture that is seen.
pub type Ask<P> = Box<dyn FnOnce(&mut P, Option<&Arc<Frame>>) + Send>;

pub enum Change<P: Paint> {
    /// Another window or graphics card.
    Home(Home),
    Size((u32, u32)),
    Facts(Facts),
    Look(P::Look),
    Fit(Fit),
    /// The window shows this one now.
    Took(u32),
    /// The window fills the display.
    FullScreen(bool),
    /// The display draws as often as the film has pictures. Only while the window fills it.
    Matches(bool),
    /// On battery.
    Saves(bool),
    /// The device gets too hot: the painter takes lighter work.
    Hot(bool),
    Ask(Ask<P>),
}

/// A new plane for the film, with its first picture in it already.
#[derive(Debug)]
pub struct Fresh { chain: IDXGISwapChain1, pub size: (u32, u32), pub shape: f64, pub fills: bool, pub number: u32 }
impl Fresh {
    /// Where it goes in a window of that size, which may be another one by now.
    pub fn area(&self, window: (u32, u32)) -> Rect { stretched(self.size, place(self.shape, self.size, self.fills), self.shape, window, self.fills) }
    /// For the window's stage. Tell [`Canvas`] with [`Show::took`] when it is there. Until then the plane before is kept up to date as well. Wherever the area ends
    /// within the window, the interface has to draw black, which is only so while the window changes its size.
    pub fn plane(&self, window: (u32, u32)) -> Result<Plane, windows::core::Error> {
        Ok(Plane { content: self.chain.cast::<IUnknown>()?, size: self.size, area: self.area(window), xf: Xf::ID, corners: [0.0; 4] })
    }
}

/// While the window is pulled it gets another size many times a second. New buffers for each would cost more than the film.
const SETTLES: Tick = (0.1 * SECOND) as Tick;

/// Where nobody says when pictures came, the refreshes are watched again after so long: displays are a few parts in 100,000 off what they say.
const DRIFTS: Tick = (10.0 * SECOND) as Tick;

/// The screen that is a window.
pub struct Canvas<P: Paint> {
    epoch: Epoch, count: Count,
    watches: Box<dyn Fn(isize) + Send>,
    home: Home,
    make: Make<P>,
    painter: Option<P>,
    look: Option<P::Look>,
    draws: Option<Meter>, prepares: Option<Meter>,
    /// The one that the window shows, and the one that is to take its place. Only the last is drawn in the size that is wanted.
    chains: Vec<Chain>,
    took: u32, number: u32,
    resized: Tick, is_waiting: bool,
    fit: Fit, is_full: bool, is_hot: bool, matches: bool, saves: bool,
    fps: f64,
    is_new: bool,
    last: Option<Arc<Frame>>,
    news: Vec<News>,
    sleeper: Sleeper,
    /// When it was last known where the refreshes are.
    heard: Tick,
    /// The painter has something new to say about its time.
    asks: bool,
    is_lost: bool,
    is_direct: Option<bool>,
}

impl<P: Paint> Show<Canvas<P>> {
    /// - `make`: makes the painter, on the showing thread.
    /// - `tell`: is called on that thread, so it must not wait for anything.
    pub fn new(home: Home, make: Make<P>, tell: impl FnMut(News) + Send + 'static) -> std::io::Result<Self> {
        Show::start(move |orders, epoch| Canvas::new(home, make, orders.clone(), epoch), tell, |canvas, bell, wait| {
            let left = wait.until.map(|until| until - canvas.epoch.now());
            let room = if wait.room { canvas.room() } else { None };
            if canvas.sleeper.sleep(bell, left, room) { canvas.got_room() }
        })
    }
    /// The window shows that plane now.
    pub fn took(&self, plane: &Fresh) { self.change(Change::Took(plane.number)) }
}

impl<P: Paint> Canvas<P> {
    fn new(home: Home, make: Make<P>, orders: Arc<Orders<Change<P>>>, epoch: Epoch) -> Canvas<P> {
        let watches = Box::new(move |window| watch(window, orders.clone()));
        let mut canvas = Canvas {
            epoch, count: Count::new(epoch), watches, home, make, painter: None, look: None, draws: None, prepares: None, chains: Vec::new(), took: 0, number: 0, resized: Tick::MIN / 2,
            is_waiting: false, fit: Fit::default(), is_full: false, is_hot: false, matches: false, saves: false, fps: 0.0, is_new: true, last: None, news: Vec::new(), sleeper: Sleeper::new(), heard: 0, asks: false, is_lost: false, is_direct: None,
        };
        canvas.settle();
        canvas
    }

    /// Everything that hangs on the graphics card.
    fn settle(&mut self) {
        self.chains.clear();
        (self.painter, self.last) = (None, None);
        let graphics = &self.home.graphics;
        (self.draws, self.prepares) = if P::MEASURES { (None, None) } else { (Meter::new(graphics).ok(), Meter::new(graphics).ok()) };
        match (self.make)(graphics) {
            Ok(mut painter) => { if let Some(look) = &self.look { painter.set(look) } painter.ease(self.is_hot, 0); self.painter = Some(painter) }
            Err(error) => log::error!("no pictures on {}: {error}", graphics.name()),
        }
    }

    fn window(&self) -> HWND { HWND(self.home.window as _) }

    /// The buffers, for good: a window can have only one row of them, and the card keeps what it isn't through with.
    fn let_go(&mut self) {
        if self.chains.is_empty() { return }
        self.chains.clear();
        let graphics = &self.home.graphics;
        let _lock = graphics.lock();
        // SAFETY: the context is held.
        unsafe { graphics.context().ClearState(); graphics.context().Flush() };
    }

    /// Buffers in the size that is wanted now. The window goes on showing the ones before.
    fn renew(&mut self) -> windows::core::Result<()> {
        self.is_waiting = false;
        let size = self.home.size;
        if self.home.way != Way::Planes {
            // Nobody else keeps these, and a window can have only one of them.
            if let Some(chain) = self.chains.last_mut() && chain.form.is_hdr() == self.home.facts.is_hdr && chain.resize(&self.home.graphics, size).is_ok() { return Ok(()) }
            self.let_go();
        }
        // The window never saw it, or has a newer one.
        self.chains.retain(|chain| chain.number_is(self.took));
        self.number = self.number.wrapping_add(1);
        let chain = Chain::new(&self.home.graphics, self.window(), self.home.way, size, &self.home.facts, self.is_full, self.number << 20)?;
        if self.chains.is_empty() || chain.form != self.chains[0].form { log::info!("the film is {} by {} in the form {:?}", size.0, size.1, chain.form) }
        self.chains.push(chain);
        Ok(())
    }

    /// What is waited for: the one that the window shows, because nobody takes pictures from another.
    fn room(&self) -> Option<HANDLE> { self.chains.first().and_then(Chain::room) }
    fn got_room(&mut self) { if let Some(chain) = self.chains.first_mut() { chain.got_room() } }

    fn match_rate(&self) {
        let wants = self.matches && self.is_full && self.fps > 0.0;
        modes::wish(wants.then_some(modes::Wish { window: self.home.window, fps: self.fps, hertz: self.home.facts.hertz, saves: self.saves }));
    }

    fn fault(&mut self, error: &windows::core::Error) -> Fault { if is_loss(error) || self.home.graphics.is_lost() { self.is_lost = true; Fault::Lost } else { Fault::Other(error.to_string()) } }

    fn try_draw(&mut self, frame: &Arc<Frame>, words: Option<&Sheet>) -> windows::core::Result<bool> {
        if self.chains.is_empty() { self.renew()? }
        let Some(painter) = &mut self.painter else { return Err(windows::core::Error::empty()) };
        let graphics = &self.home.graphics;
        if let Some(meter) = &mut self.draws { meter.begin(graphics) }
        let count = self.chains.len();
        let (mut result, mut wants_again) = (Ok(false), false);
        for (number, chain) in self.chains.iter_mut().enumerate() {
            // One that the window hasn't yet takes two and no more. After its first it can wait, as another comes with the next picture.
            if number + 1 == count && count > 1 && !chain.has_room() { continue }
            let (fit, film) = (&self.fit, self.fit.place(frame, chain.size));
            result = chain.view(graphics).and_then(|view| painter.draw(frame, &Target { graphics, view: &view, size: chain.size, fit, film, form: chain.form, facts: self.home.facts, words }));
            chain.is_drawn = result.is_ok();
            match result { Ok(again) => wants_again |= again, Err(_) => break }
        }
        if let Some(meter) = &mut self.draws { meter.end(graphics) }
        result?;
        // The card begins now, also if the picture is handed over later.
        let _lock = graphics.lock();
        // SAFETY: the context is held.
        unsafe { graphics.context().Flush() };
        Ok(wants_again)
    }
}
impl Chain { fn number_is(&self, took: u32) -> bool { self.number() == took } }

impl<P: Paint> Screen for Canvas<P> {
    type Change = Change<P>;

    fn change(&mut self, change: Change<P>) -> bool {
        match change {
            Change::Home(home) => {
                let is_other = home.graphics.number() != self.home.graphics.number();
                self.is_lost = false;
                self.is_new |= home.facts.hertz != self.home.facts.hertz || home.window != self.home.window;
                // What another window shows is of no use here.
                self.let_go();
                (self.took, self.is_direct) = (0, None);
                self.home = home;
                if is_other || self.painter.is_none() { self.settle() }
                self.match_rate();
                if self.is_new && self.fps >= 0.0 { (self.watches)(self.home.window) }
                true
            }
            Change::Size(size) => {
                if size == self.home.size || size.0 == 0 || size.1 == 0 { return false }
                self.home.size = size;
                if self.chains.is_empty() { return false }
                let now = self.epoch.now();
                let since = now - std::mem::replace(&mut self.resized, now);
                if self.home.way == Way::Planes && since < SETTLES * 2 { self.is_waiting = true; return false }
                self.renews()
            }
            Change::Facts(facts) => {
                if facts == self.home.facts { return false }
                let before = std::mem::replace(&mut self.home.facts, facts);
                if before.hertz != facts.hertz { self.is_new = true; (self.watches)(self.home.window); self.match_rate() }
                // Its light is in what was said to the display, and in the picture.
                let is_light = (facts.peak, facts.full, facts.least, facts.white, facts.is_hdr) != (before.peak, before.full, before.least, before.white, before.is_hdr);
                if !is_light || self.chains.is_empty() { return false }
                if facts.is_hdr || before.is_hdr { self.renews() } else { true }
            }
            Change::Look(look) => { if let Some(painter) = &mut self.painter { painter.set(&look) } self.look = Some(look); true }
            Change::Fit(fit) => std::mem::replace(&mut self.fit, fit) != fit,
            Change::Hot(is_hot) => { self.is_hot = is_hot; if let Some(painter) = &mut self.painter { painter.ease(is_hot, 0) } false }
            Change::Took(number) => {
                let number = number >> 20;
                if self.chains.iter().any(|chain| chain.number_is(number)) { self.took = number; self.chains.retain(|chain| chain.number() >= number) }
                false
            }
            Change::FullScreen(is_full) => {
                if std::mem::replace(&mut self.is_full, is_full) != is_full { self.match_rate() }
                false
            }
            Change::Matches(matches) => { self.matches = matches; self.match_rate(); false }
            Change::Saves(saves) => { self.saves = saves; self.match_rate(); false }
            Change::Ask(ask) => { if let Some(painter) = &mut self.painter { ask(painter, self.last.as_ref()) } false }
        }
    }
    fn is_lost(&self) -> bool { self.is_lost }
    fn display(&mut self, _: Tick) -> Option<f64> { std::mem::take(&mut self.is_new).then_some(self.home.facts.hertz) }
    fn wakes(&self) -> Option<Tick> { self.is_waiting.then_some(self.resized + SETTLES) }
    fn woke(&mut self, _: Tick) -> bool { self.renews() }

    fn film(&mut self, length: Option<Seconds>) {
        self.fps = length.filter(|length| *length > 0.0).map_or(0.0, |length| 1.0 / length);
        self.match_rate();
        if let Some(painter) = &mut self.painter { painter.forget() }
        if length.is_some() { self.is_new = true; (self.watches)(self.home.window) } else {
            // A film in 4K has over a hundred megabytes here.
            self.let_go();
            (self.last, self.took) = (None, 0);
        }
    }
    fn plays(&mut self, plays: bool) { self.sleeper.hurry(plays) }
    fn fits(&self, frame: &Frame) -> bool { match &frame.pixels { pplay_reel::Pixels::Card(card) => card.graphics == self.home.graphics.number(), _ => true } }

    fn has_room(&mut self) -> bool { self.chains.first_mut().is_none_or(Chain::has_room) }
    fn prepare(&mut self, frame: &Arc<Frame>) {
        let (Some(painter), Some(chain)) = (&mut self.painter, self.chains.last()) else { return };
        if let Some(meter) = &mut self.prepares { meter.begin(&self.home.graphics) }
        painter.prepare(frame, chain.size);
        if let Some(meter) = &mut self.prepares { meter.end(&self.home.graphics) }
    }
    fn draw(&mut self, frame: &Arc<Frame>, words: Option<&Sheet>) -> Result<bool, Fault> {
        let wants_again = self.try_draw(frame, words).map_err(|error| self.fault(&error))?;
        self.last = Some(frame.clone());
        Ok(wants_again)
    }
    fn present(&mut self, at_once: bool) -> Result<u32, Fault> {
        let (mut first, now) = (None, self.epoch.now());
        for number in 0..self.chains.len() {
            let chain = &mut self.chains[number];
            if !std::mem::take(&mut chain.is_drawn) { continue }
            let (shown, picture) = chain.present(&self.home.graphics, now, at_once).map_err(|error| self.fault(&error))?;
            first.get_or_insert(shown);
            if let Some(picture) = picture { self.news.push(News::Picture(picture)) }
            let chain = &self.chains[number];
            if self.home.way == Way::Planes && chain.count == 1 && let (Some(content), Some(frame)) = (chain.content(), &self.last) {
                let shape = self.fit.shape(frame);
                self.news.push(News::Plane(Fresh { chain: content.clone(), size: chain.size, shape, fills: self.fit.fills, number: shown }));
            }
        }
        self.asks = true;
        if now - self.heard > DRIFTS { self.heard = now; (self.watches)(self.home.window) }
        // Now and then, for the log: whether the film has the display for itself.
        if let Some(chain) = self.chains.first() && chain.count % 64 == 32 {
            let is_direct = chain.is_direct();
            if is_direct != self.is_direct && is_direct.is_some() {
                log::info!("{}", if is_direct == Some(true) { "the display takes the film as it is" } else { "Windows puts the film and the window together" });
                self.is_direct = is_direct;
            }
        }
        first.ok_or(Fault::Other("there is nothing to show on".into()))
    }
    fn news(&mut self) -> Option<News> { if self.news.is_empty() { None } else { Some(self.news.remove(0)) } }
    fn seen(&mut self, period: f64) -> Option<(u32, Tick)> {
        let seen = self.chains.first_mut()?.seen(&self.count, period)?;
        self.heard = seen.1;
        Some(seen)
    }
    fn took(&mut self) -> Option<Tick> {
        if P::MEASURES && std::mem::take(&mut self.asks) { return self.painter.as_ref().map(|painter| (painter.took() * SECOND) as Tick).filter(|took| *took > 0) }
        self.draws.as_mut()?.take(&self.home.graphics)
    }
    fn dropped(&mut self) { if let Some(painter) = &mut self.painter { painter.ease(self.is_hot, 1) } }
    fn ahead(&mut self) -> Option<Tick> { self.prepares.as_mut()?.take(&self.home.graphics) }
    fn is_direct(&self) -> Option<bool> { self.is_direct }
}
impl<P: Paint> Canvas<P> {
    /// Returns whether there are new buffers, which need the picture.
    fn renews(&mut self) -> bool { self.renew().inspect_err(|error| log::warn!("no buffers in another size: {error}")).is_ok() }
}
impl<P: Paint> Drop for Canvas<P> { fn drop(&mut self) { modes::wish(None) } }

/// The display that shows most of a window, as the graphics card knows it.
fn output_of(window: HWND) -> Option<IDXGIOutput> {
    // SAFETY: questions to objects that live. A window that is gone gives the nearest display.
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let factory = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
        (0..).map_while(|number| factory.EnumAdapters1(number).ok())
            .flat_map(|adapter| (0..).map_while(move |number| adapter.EnumOutputs(number).ok()))
            .find(|output| output.GetDesc().is_ok_and(|desc| desc.Monitor == monitor))
    }
}

/// Watches a few refreshes, so that the first pictures know where those are. Later Windows tells when pictures came. Waiting for refreshes keeps the graphics card
/// awake, so it ends at once.
fn watch<C: Send + 'static>(window: isize, orders: Arc<Orders<C>>) {
    let work = move || {
        let Some(output) = output_of(HWND(window as _)) else { return };
        for _ in 0..8 {
            let before = Instant::now();
            // SAFETY: the display may be gone by now, which is only an error.
            if unsafe { output.WaitForVBlank() }.is_err() { return }
            // The first may be anywhere in a refresh, and one that comes at once is from a display that sleeps.
            if before.elapsed() < Duration::from_millis(1) { continue }
            orders.watched(Instant::now());
        }
    };
    let _ = std::thread::Builder::new().name("PPlay watches".into()).spawn(work);
}
