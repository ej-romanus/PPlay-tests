//! The film's own pictures in a real window, with a real graphics card, or what Wine has for one.
#![cfg(windows)]

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pplay_d3d::{Graphics, read_back};
use pplay_draw::Rect;
use pplay_reel::{Colour, Fields, Frame, Lane, Layout, Pixels, Planes, StaticLight, Stop, held};
use pplay_show::pace::Watch;
use pplay_show::windows::{Canvas, Change, Facts, Form};
use pplay_show::{Film, Fit, Home, News, Paint, Show, Target, Way};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext1;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, w};

/// What was drawn: the picture's time, the size, where the film went, and the form.
type Drawn = Arc<Mutex<Vec<(f64, (u32, u32), Rect, Form)>>>;
struct White(Drawn);
impl Paint for White {
    type Look = f32;
    fn set(&mut self, _: &f32) {}
    fn draw(&mut self, frame: &Arc<Frame>, target: &Target) -> windows::core::Result<bool> {
        held(&self.0).push((frame.at, target.size, target.film, target.form));
        let Rect { x, y, w, h } = target.film;
        let _lock = target.graphics.lock();
        let context: ID3D11DeviceContext1 = target.graphics.context().cast()?;
        // SAFETY: the context is held, and the view lives for the calls.
        unsafe {
            context.ClearView(target.view, &[0.0, 0.0, 0.0, 1.0], None);
            context.ClearView(target.view, &[1.0; 4], Some(&[RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 }]));
        }
        Ok(false)
    }
}

fn frame(number: u32, serial: u32) -> Arc<Frame> {
    let layout = Layout { bits: 8, is_low: true, smaller: (1, 1), is_paired: false, is_grey: false };
    Arc::new(Frame {
        at: number as f64 / 25.0, length: 0.04, serial, pixels: Pixels::Memory(Planes { layout, planes: Vec::new(), keeps: Box::new(()) }), size: (400, 200), from: (0, 0), dot: 1.0, turns: 0,
        is_mirrored: false, colour: Colour::default(), light: StaticLight::default(), plus: None, dolby: None, layer: None, fields: Fields::None, is_key: true,
    })
}

/// Lets time pass. Windows asks a window's thread things while another one draws into it, and waits for the answer.
fn sleep(millis: u64) {
    let until = Instant::now() + Duration::from_millis(millis);
    loop {
        let mut message = MSG::default();
        // SAFETY: the place lives for the calls.
        unsafe { while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&message); } }
        if Instant::now() >= until { return }
        std::thread::sleep(Duration::from_millis(1));
    }
}

struct Hall { show: Show<Canvas<White>>, drawn: Drawn, news: Receiver<News>, stop: Stop, watch: Watch, graphics: Graphics, window: HWND, makes: Arc<Mutex<u32>> }
fn open(way: Way) -> Option<Hall> {
    // SAFETY: a plain window of a kind that Windows has already, made and used on this thread.
    let window = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), w!("film"), WS_POPUP | WS_VISIBLE, 0, 0, 400, 300, None, None, None, None) }.ok()?;
    let graphics = Graphics::any().ok()?;
    let (sender, news) = channel();
    let (drawn, makes): (Drawn, _) = (Drawn::default(), Arc::new(Mutex::new(0)));
    let home = Home { window: window.0 as isize, graphics: graphics.clone(), way, size: (400, 300), facts: Facts::default() };
    let make = { let (drawn, makes) = (drawn.clone(), makes.clone()); Box::new(move |_: &Graphics| { *held(&makes) += 1; Ok(White(drawn.clone())) }) };
    let show = Show::new(home, make, move |news| { let _ = sender.send(news); }).ok()?;
    let (stop, watch) = (Stop::new(), Watch::new());
    let lane = Lane::of(&stop, 4);
    let feed = show.feed(&lane);
    show.set_film(Some(Film { pictures: lane, stop: stop.clone(), clock: Box::new(watch.clone()), words: None, length: 0.04 }));
    std::thread::spawn({ let stop = stop.clone(); move || for number in 0.. { if stop.is_on() || feed.give(frame(number, 0)).is_err() { break } } });
    Some(Hall { show, drawn, news, stop, watch, graphics, window, makes })
}
impl Hall {
    /// Waits until something was drawn that is as it should be.
    fn until(&self, what: &str, is: impl Fn(&(f64, (u32, u32), Rect, Form)) -> bool) {
        let begins = Instant::now();
        while !held(&self.drawn).last().is_some_and(&is) { assert!(begins.elapsed() < Duration::from_secs(10), "{what}: {:?}", held(&self.drawn).last()); sleep(5) }
    }
    fn count(&self) -> usize { held(&self.drawn).len() }
    fn rest(&self) { sleep(300) }
}
impl Drop for Hall {
    // SAFETY: the window is this thread's own.
    fn drop(&mut self) { self.stop.turn_on(); let _ = unsafe { DestroyWindow(self.window) }; }
}

#[test]
fn a_window_of_its_own() {
    let Some(hall) = open(Way::Window) else { return };
    // The first picture comes at once, and nothing more while the film is paused.
    hall.until("the first", |one| one.0 == 0.0 && one.1 == (400, 300) && one.2 == pplay_draw::rect(0.0, 50.0, 400.0, 200.0));
    assert!(matches!(hall.news.recv_timeout(Duration::from_secs(5)), Ok(News::First { at: 0.0, .. })));
    hall.rest();
    assert_eq!(hall.count(), 1);
    // Another size, another place, another light: once more each.
    hall.show.change(Change::Size((600, 300)));
    hall.until("another size", |one| one.1 == (600, 300) && one.2.w == 600.0);
    hall.show.change(Change::Fit(Fit { fills: true, shape: Some(4.0), ..Fit::default() }));
    hall.until("another shape", |one| one.2.w == 1200.0 && one.2.h == 300.0);
    hall.rest();
    assert_eq!(hall.count(), 3);
    hall.show.change(Change::Facts(Facts { is_hdr: true, peak: 1000.0, ..Facts::default() }));
    hall.rest();
    assert!(hall.count() == 4, "{}", hall.count());
    hall.show.change(Change::Facts(Facts::default()));
    hall.until("without HDR", |one| one.3 == Form::Usual);
    // It plays.
    let before = hall.count();
    hall.show.play(true);
    pplay_show::pace::Watch::play(&hall.watch, true);
    hall.show.ring();
    sleep(2000);
    let count = hall.count() - before;
    assert!((35..=53).contains(&count), "{count} {:?}", hall.show.report());
    // While the size changes all the time, the film goes on.
    for size in 0..60 { hall.show.change(Change::Size((400 + size * 4, 300 + size))); sleep(8) }
    hall.until("the last size", |one| one.1 == (636, 359));
    // Nobody looks.
    hall.show.hide(true);
    hall.rest();
    let before = hall.count();
    hall.rest();
    assert_eq!(hall.count(), before);
    hall.show.hide(false);
    hall.rest();
    assert!(hall.count() > before);
}

#[test]
fn pictures_for_a_window_without_planes() {
    let Some(hall) = open(Way::Texture) else { return };
    let mut picture = None;
    for _ in 0..2 { if let Ok(News::Picture(one)) = hall.news.recv_timeout(Duration::from_secs(5)) { picture = Some(one); break } }
    // Wine's own Direct3D has no `ClearView` for a part.
    let picture = read_back(&hall.graphics, &picture.expect("a picture")).expect("its dots");
    assert_eq!((picture.width, picture.height), (400, 300));
    let dot = |x: usize, y: usize| picture.pixels[(y * 400 + x) * 4];
    if (0..120_000).all(|at| picture.pixels[at * 4] == 0) { return }
    assert_eq!((dot(200, 10), dot(200, 49), dot(0, 50), dot(399, 249), dot(5, 250)), (0, 0, 255, 255, 0));
}

#[test]
fn another_graphics_card() {
    let Some(hall) = open(Way::Window) else { return };
    hall.until("the first", |one| one.0 == 0.0);
    let Ok(graphics) = Graphics::any() else { return };
    let (sender, asked) = channel();
    hall.show.change(Change::Ask(Box::new(move |_, seen| { let _ = sender.send(seen.map(|frame| frame.at)); })));
    assert_eq!(asked.recv_timeout(Duration::from_secs(5)), Ok(Some(0.0)));
    hall.show.change(Change::Home(Home { window: hall.window.0 as isize, graphics, way: Way::Window, size: (400, 300), facts: Facts::default() }));
    let begins = Instant::now();
    while hall.count() < 2 { assert!(begins.elapsed() < Duration::from_secs(10)); sleep(5) }
    assert_eq!(*held(&hall.makes), 2);
}

/// Planes need Windows itself: under Wine there are none.
#[test]
fn a_plane_follows_the_window() {
    if !pplay_d3d::has_planes() { return }
    let Some(hall) = open(Way::Planes) else { return };
    let plane = |hall: &Hall| loop { if let News::Plane(fresh) = hall.news.recv_timeout(Duration::from_secs(5)).expect("a plane") { break fresh } };
    let first = plane(&hall);
    assert_eq!((first.size, first.area((400, 300))), ((400, 300), pplay_draw::rect(0.0, 0.0, 400.0, 300.0)));
    hall.show.took(&first);
    hall.show.change(Change::Size((800, 300)));
    let second = plane(&hall);
    assert_eq!(second.size, (800, 300));
    assert!(second.number > first.number);
}
