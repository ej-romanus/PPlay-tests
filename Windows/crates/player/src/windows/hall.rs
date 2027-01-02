//! A window with a film in it: the film lies in a plane behind the interface, which has a hole there. What `App/Player/AppleSurface.swift` is on a Mac, and everything that
//! Apple's own layers do by themselves.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use pplay_base::{channel, spawn};
use pplay_d3d::{Graphics, Plane, Stage};
use pplay_decode::Card;
use pplay_draw::geom::{Size, Xf, size};
use pplay_draw::scene::{Scene, What};
use pplay_engine::{Event, Player};
use pplay_logic::player::PlayerBackend;
use pplay_logic::player::look::{OwnFonts, Surroundings, use_engine};
use pplay_painter::Painter;
use pplay_show::windows::{Canvas, Change, Facts, Home};
use pplay_show::{Fresh, Show, Way};
use pplay_window::Window;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;

use super::{cards, nets::NETS};
use crate::FilmPlayer;

type Plays = FilmPlayer<Canvas<Painter>>;

/// Where the film is in the window. How round it is doesn't matter, as the interface before it has the hole.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    /// How large the film's pictures are drawn, in pixels.
    pixels: (u32, u32),
    /// And where that goes, in pixels of the window.
    xf: Xf,
}
impl Spot {
    /// Where the scene has a film. There is never more than one.
    fn of(scene: &Scene) -> Option<Spot> {
        let (area, xf) = scene.items.iter().find_map(|item| if let What::Film { area, .. } = item.what { Some((area, item.xf)) } else { None })?;
        let by = scene.scale;
        let pixels = ((area.w * by).round().max(1.0) as u32, (area.h * by).round().max(1.0) as u32);
        let mut all = Xf::scaled(by, by).then_in(xf).then_in(Xf::moved(area.x, area.y)).then_in(Xf::scaled(1.0 / by, 1.0 / by));
        // Where it only stands, it stands on whole pixels: anything else would make it softer.
        if (all.a - 1.0).abs() < 1e-6 && (all.d - 1.0).abs() < 1e-6 && all.is_straight() { all = Xf::moved(all.e.round(), all.f.round()) }
        Some(Spot { pixels, xf: all })
    }
    /// A plane for those pictures, there.
    fn hold(&self, plane: Plane) -> Plane {
        if self.xf.is_straight() && self.xf.a > 0.0 && self.xf.d > 0.0 { Plane { area: self.xf.rect(plane.area), ..plane } } else { Plane { xf: self.xf, ..plane } }
    }
}

/// What a film has in the window.
enum Hung { Nothing, Plane(Fresh), Texture(ID3D11Texture2D) }

/// A film's place, whether the window shows it or not.
struct Seat { player: Weak<Plays>, hung: RefCell<Hung> }
impl Seat {
    fn show(&self, what: impl FnOnce(&Show<Canvas<Painter>>)) { if let Some(engine) = self.player.upgrade().as_ref().and_then(|player| player.engine()) { what(engine.show()) } }
    fn change(&self, change: Change<Painter>) { self.show(|show| show.change(change)) }
}

/// Draws a window, and lends it to the films that are played in it.
pub struct Hall {
    me: Weak<Hall>,
    window: Window,
    stage: RefCell<Stage>, way: Way,
    is_paced: Cell<bool>,
    seats: RefCell<Vec<Rc<Seat>>>,
    /// The one that the window shows.
    shown: RefCell<Option<Rc<Seat>>>,
    spot: Cell<Option<Spot>>,
    now: Cell<Now>,
    speed: Cell<f64>,
    fonts: OnceCell<Vec<PathBuf>>,
}

/// What films have to know of the window and the computer.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Now { facts: Facts, scale: f64, is_full: bool, saves: bool, screen: Size, is_plugged: bool }
impl Now {
    fn of(window: &Window) -> Now {
        let (display, system) = (window.display(), pplay_window::system());
        Now {
            facts: Facts { hertz: display.hertz, is_hdr: display.is_hdr, peak: display.max_part as f32, full: display.max_full as f32, least: display.min as f32, white: display.white as f32 },
            scale: window.scale(), is_full: window.fills_screen(), saves: system.saves_energy || system.on_battery, screen: size((display.size.w * display.scale).round(), (display.size.h * display.scale).round()),
            is_plugged: !system.on_battery,
        }
    }
    /// How many times as bright as ordinary white a small part of the screen can get.
    fn most_light(&self) -> f64 { let Facts { is_hdr, peak, white, .. } = self.facts; if is_hdr && white > 0.0 { f64::from((peak / white).max(1.0)) } else { 1.0 } }
}

impl Hall {
    /// The one window that films are in when they begin. Says to the rules of the picture what this computer can do.
    pub fn open(window: &Window) -> Result<Rc<Hall>, String> {
        let stage = Stage::new(HWND(window.handle() as _), window.pixels()).map_err(|error| error.to_string())?;
        let way = if stage.has_planes() { Way::Planes } else { Way::Texture };
        window.pace_with(stage.waits_for().map(|handle| handle.0 as isize));
        let hall = Rc::new_cyclic(|me| Hall {
            me: me.clone(), window: window.clone(), stage: RefCell::new(stage), way, is_paced: Cell::new(true), seats: RefCell::default(), shown: RefCell::default(), spot: Cell::new(None),
            now: Cell::new(Now::of(window)), speed: Cell::new(0.5), fonts: OnceCell::new(),
        });
        use_engine(&NETS);
        hall.found_card();
        Ok(hall)
    }

    fn graphics(&self) -> Graphics { self.stage.borrow().graphics().clone() }
    fn home(&self) -> Home { Home { window: self.window.handle(), graphics: self.graphics(), way: self.way, size: self.pixels(), facts: self.now.get().facts } }
    fn pixels(&self) -> (u32, u32) { self.spot.get().map_or_else(|| self.window.pixels(), |spot| spot.pixels) }

    /// It is another card, or the first one.
    fn found_card(&self) {
        let graphics = self.graphics();
        // SAFETY: a question to an object that lives.
        let room = unsafe { graphics.adapter().GetDesc() }.map_or(0, |desc| desc.DedicatedVideoMemory as u64);
        self.speed.set(cards::speed(graphics.name(), room));
        self.tell_rules();
        let (sender, mut news) = channel();
        NETS.measure(&graphics, move || sender.send(()));
        let me = self.me.clone();
        spawn(async move { if news.next().await.is_some() && let Some(me) = me.upgrade() { me.rules_changed() } });
    }
    fn tell_rules(&self) {
        let now = self.now.get();
        Surroundings { speed: self.speed.get(), is_plugged: now.is_plugged, saves_power: pplay_window::system().saves_energy, is_hot: false, screen: now.screen, rate: now.facts.hertz,
            most_light: now.most_light(), has_television: false }.tell();
    }
    fn rules_changed(&self) { self.tell_rules(); for player in self.players() { player.picture_settings_changed() } }

    // Films

    fn players(&self) -> Vec<Rc<Plays>> { self.seats.borrow().iter().filter_map(|seat| seat.player.upgrade()).collect() }
    fn all(&self, what: impl Fn(&Seat)) { self.seats.borrow().iter().for_each(|seat| what(seat)) }

    /// A player whose film can be seen in this window.
    pub fn player(&self) -> Rc<dyn PlayerBackend> {
        let (home, graphics, fonts) = (self.home(), self.graphics(), self.fonts.get_or_init(font_folders).clone());
        let player = FilmPlayer::new(move |tells| {
            Player::new(move |shown| Show::new(home, Box::new(Painter::new), shown), || Box::new(pplay_sound::windows::Device::new()), fonts, tells)
        });
        match Card::new(&graphics) {
            Ok(card) => if let Some(engine) = player.engine() { engine.set_card(Some(card)) },
            Err(fault) => log::info!("the processor decodes: {fault}"),
        }
        let seat = Rc::new(Seat { player: Rc::downgrade(&player), hung: RefCell::new(Hung::Nothing) });
        let (me, mine) = (self.me.clone(), Rc::downgrade(&seat));
        player.set_hangs(Some(Rc::new(move |event| if let (Some(me), Some(mine)) = (me.upgrade(), mine.upgrade()) { me.hang(&mine, event) })));
        let (me, mine) = (self.me.clone(), Rc::downgrade(&seat));
        player.seat().set(Rc::new(move |is_in| if let (Some(me), Some(mine)) = (me.upgrade(), mine.upgrade()) { me.sit(&mine, is_in) }));
        let now = self.now.get();
        seat.change(Change::FullScreen(now.is_full));
        seat.change(Change::Saves(now.saves));
        self.place(&seat);
        let mut seats = self.seats.borrow_mut();
        seats.retain(|seat| seat.player.strong_count() > 0);
        seats.push(seat);
        player
    }

    /// Its pictures are drawn as large as the film's place is.
    fn place(&self, seat: &Seat) {
        let (pixels, scale) = (self.pixels(), self.now.get().scale);
        seat.change(Change::Size(pixels));
        if let Some(player) = seat.player.upgrade() { player.set_seat(size(pixels.0 as f64 / scale, pixels.1 as f64 / scale), scale, 0.0) }
    }

    fn sit(&self, seat: &Rc<Seat>, is_in: bool) {
        let is_mine = self.shown.borrow().as_ref().is_some_and(|now| Rc::ptr_eq(now, seat));
        if is_mine == is_in { return }
        self.shown.replace(is_in.then(|| seat.clone()));
        self.put();
        self.window.ask_for_frame();
    }

    fn hang(&self, seat: &Rc<Seat>, event: Event) {
        let is_shown = self.shown.borrow().as_ref().is_some_and(|now| Rc::ptr_eq(now, seat));
        match event {
            Event::Plane(fresh) => {
                let number = fresh.number;
                seat.hung.replace(Hung::Plane(fresh));
                if is_shown { self.put() }
                // Nobody looks at the one before, also where this one waits to be shown.
                seat.change(Change::Took(number));
            }
            Event::Texture(texture) => {
                seat.hung.replace(Hung::Texture(texture));
                if is_shown { self.put(); self.window.ask_for_frame() }
            }
            // The next picture of the window finds out, and makes everything again.
            Event::Lost => self.window.ask_for_frame(),
            _ => {}
        }
    }

    /// The film's pictures, where the film is now.
    fn put(&self) {
        let shown = self.shown.borrow();
        let hung = shown.as_ref().map(|seat| seat.hung.borrow());
        let mut stage = self.stage.borrow_mut();
        let done = match (hung.as_deref(), self.spot.get()) {
            (Some(Hung::Plane(fresh)), Some(spot)) => fresh.plane(spot.pixels).and_then(|plane| stage.set_film(Some(spot.hold(plane)))),
            (Some(Hung::Texture(texture)), _) => stage.set_film_texture(Some(texture)),
            _ => stage.set_film(None).and_then(|()| if self.way == Way::Texture { stage.set_film_texture(None) } else { Ok(()) }),
        };
        if let Err(error) = done { log::warn!("the film isn't in the window: {error}") }
    }

    // The window

    /// Something about the window, its display or the computer may be another now.
    pub fn look(&self) {
        let (now, before) = (Now::of(&self.window), self.now.get());
        if now == before { return }
        self.now.set(now);
        if now.facts != before.facts { self.all(|seat| seat.change(Change::Facts(now.facts))) }
        if now.is_full != before.is_full { self.all(|seat| seat.change(Change::FullScreen(now.is_full))) }
        if now.saves != before.saves { self.all(|seat| seat.change(Change::Saves(now.saves))) }
        if now.scale != before.scale { self.all(|seat| self.place(seat)) }
        self.rules_changed();
    }
    /// The displays are others, or the window went to another one.
    pub fn displays_changed(&self) {
        if let Err(error) = self.stage.borrow_mut().displays_changed() { log::warn!("no other graphics card: {error}") }
        self.look();
        self.window.ask_for_frame();
    }

    /// Draws a picture of the window. Returns whether there was anything new in it.
    pub fn show(&self, scene: &Scene) -> bool {
        let pixels = self.window.pixels();
        let spot = Spot::of(scene);
        let before = self.spot.replace(spot);
        let is_resized = { let mut stage = self.stage.borrow_mut(); let is = stage.size() != pixels; if is { stage.resize(pixels) } stage.waited(); is };
        if spot != before || is_resized {
            let size = |spot: Option<Spot>| spot.map(|spot| spot.pixels);
            if size(spot) != size(before) || is_resized && spot.is_none() { self.all(|seat| self.place(seat)) }
            self.put();
        }
        // With the display's next picture, as the window only asks for one when the screen can take it. Without waiting, a fast card would draw thousands a second.
        let shown = match self.stage.borrow_mut().show(scene, true) { Ok(shown) => shown, Err(problem) => { log::error!("nothing was drawn: {problem}"); return false } };
        if shown.is_renewed { self.renewed() }
        // Another graphics card has a screen of its own, which says when it can take a picture.
        if shown.is_renewed || !self.is_paced.get() {
            let handle = self.stage.borrow().waits_for();
            self.is_paced.set(handle.is_some());
            self.window.pace_with(handle.map(|handle| handle.0 as isize));
        }
        if shown.wants_again { self.window.ask_for_frame() }
        shown.is_new
    }

    /// Everything that hung on the card before is gone.
    fn renewed(&self) {
        let (home, graphics) = (self.home(), self.graphics());
        self.all(|seat| {
            seat.hung.replace(Hung::Nothing);
            seat.change(Change::Home(home.clone()));
            if let Some(engine) = seat.player.upgrade().as_ref().and_then(|player| player.engine()) { engine.set_card(Card::new(&graphics).ok()) }
        });
        self.found_card();
    }
}

/// Where the letters of subtitles are looked for: Windows', those that only this viewer has, and those that are in PPlay.
fn font_folders() -> Vec<PathBuf> {
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("Fonts");
    let mine = std::env::var_os("LOCALAPPDATA").map(|folder| PathBuf::from(folder).join(r"Microsoft\Windows\Fonts"));
    std::iter::once(windows).chain(mine).chain([OwnFonts::folder()]).filter(|folder| folder.is_dir()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pplay_draw::geom::rect;
    use pplay_draw::scene::{Corners, Item};

    fn spot(scale: f64, area: pplay_draw::geom::Rect, xf: Xf) -> Spot {
        let mut scene = Scene { scale, ..Scene::default() };
        scene.items.push(Item { what: What::Film { area, corners: Corners::NONE }, xf, clip: 0, opacity: 1.0 });
        Spot::of(&scene).unwrap()
    }

    #[test]
    fn the_film_lies_on_whole_pixels_where_it_stands() {
        let all = spot(1.5, rect(0.0, 0.0, 1280.0, 720.0), Xf::ID);
        assert_eq!((all.pixels, all.xf), ((1920, 1080), Xf::ID));
        // It goes up for a sheet below it.
        let up = spot(1.25, rect(0.0, 0.0, 800.0, 865.0), Xf::moved(0.0, -101.3));
        assert_eq!((up.pixels, up.xf), ((1000, 1081), Xf::moved(0.0, -127.0)));
    }
    #[test]
    fn a_film_that_grows_out_of_a_poster_keeps_its_pictures() {
        let small = spot(2.0, rect(0.0, 0.0, 1000.0, 500.0), Xf::moved(100.0, 50.0).then_in(Xf::scaled(0.25, 0.25)));
        assert_eq!(small.pixels, (2000, 1000));
        assert_eq!(small.xf.rect(rect(0.0, 0.0, 2000.0, 1000.0)), rect(200.0, 100.0, 500.0, 250.0));
    }
}
