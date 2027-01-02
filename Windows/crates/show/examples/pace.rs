//! Plays made-up pictures in a window and prints how evenly they came, for looking at a real display.
//!
//!     pace.exe                       several rates in a window, and then the whole display. Writes pace.txt beside itself
//!     pace.exe 23.976 30             one rate, for so many seconds
//!     pace.exe 24 20 full            over the whole display. `match`: lets the display draw as often as the film. `texture`: without planes
//!
//! `each`: prints every picture.
//!
//! Escape ends it, and F fills the display.

#[cfg(not(windows))]
fn main() { println!("This is for Windows.") }

#[cfg(windows)]
fn main() { on_windows::main() }

#[cfg(windows)]
mod on_windows {
    use std::collections::BTreeMap;
    use std::io::Write;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use pplay_base::{Task, spawn};
    use pplay_d3d::{Graphics, Stage};
    use pplay_draw::{Rect, Scene, size};
    use pplay_reel::{Colour, Fields, Frame, Lane, Layout, Pixels, Planes, StaticLight, Stop, held};
    use pplay_show::pace::{Clock, Watch};
    use pplay_show::windows::{Canvas, Change, Facts};
    use pplay_show::{Film, Home, News, Paint, Show, Shown, Target, Way};
    use pplay_window::{App, Event, Key, Opening, Window};
    use windows::Win32::Foundation::{FILETIME, HWND, RECT};
    use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext1;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    use windows::core::Interface;

    /// A white bar that goes from left to right in two seconds, over dark grey. Eyes see every picture that stays too long.
    struct Bar;
    impl Paint for Bar {
        type Look = ();
        fn set(&mut self, _: &()) {}
        fn draw(&mut self, frame: &Arc<Frame>, target: &Target) -> windows::core::Result<bool> {
            let Rect { x, y, w, h } = target.film;
            let part = |from: f64, to: f64| RECT { left: (x + w * from) as i32, top: y as i32, right: (x + w * to) as i32, bottom: (y + h) as i32 };
            let at = (frame.at / 2.0).fract();
            let (white, grey) = if target.form.is_hdr() { (0.5, 0.2) } else { (0.9, 0.12) };
            let _lock = target.graphics.lock();
            let context: ID3D11DeviceContext1 = target.graphics.context().cast()?;
            // SAFETY: the context is held, and the view lives for the calls.
            unsafe {
                context.ClearView(target.view, &[0.0, 0.0, 0.0, 1.0], None);
                context.ClearView(target.view, &[grey, grey, grey, 1.0], Some(&[part(0.0, 1.0)]));
                context.ClearView(target.view, &[white, white, white, 1.0], Some(&[part(at, (at + 0.02).min(1.0))]));
            }
            Ok(false)
        }
    }

    fn frame(at: f64, length: f64) -> Arc<Frame> {
        let layout = Layout { bits: 8, is_low: true, smaller: (1, 1), is_paired: false, is_grey: false };
        Arc::new(Frame {
            at, length, serial: 0, pixels: Pixels::Memory(Planes { layout, planes: Vec::new(), keeps: Box::new(()) }), size: (1920, 804), from: (0, 0), dot: 1.0, turns: 0, is_mirrored: false,
            colour: Colour::default(), light: StaticLight::default(), plus: None, dolby: None, layer: None, fields: Fields::None, is_key: true,
        })
    }

    fn facts(window: &Window) -> Facts {
        let display = window.display();
        Facts { hertz: display.hertz, is_hdr: display.is_hdr, peak: display.max_part as f32, full: display.max_full as f32, least: display.min as f32, white: display.white as f32 }
    }

    /// Seconds of the processor that this program used.
    fn worked() -> f64 {
        let mut times = [FILETIME::default(); 4];
        let [made, ended, kernel, user] = &mut times;
        // SAFETY: the places live for the call.
        let _ = unsafe { GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user) };
        let all = |time: FILETIME| ((time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64) as f64 / 1e7;
        all(times[2]) + all(times[3])
    }

    /// To the console, and into a file, because a window that closes takes its words along.
    fn say(words: &str) {
        println!("{words}");
        static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
        let mut file = held(&FILE);
        if file.is_none() { *file = std::env::current_exe().ok().and_then(|path| std::fs::File::create(path.with_file_name("pace.txt")).ok()) }
        if let Some(file) = &mut *file { let _ = writeln!(file, "{words}"); }
    }

    struct Words;
    impl log::Log for Words {
        fn enabled(&self, from: &log::Metadata) -> bool { from.level() <= log::Level::Info }
        fn log(&self, record: &log::Record) { if self.enabled(record.metadata()) { say(&format!("  [{}]", record.args())) } }
        fn flush(&self) {}
    }

    struct Trial { fps: f64, seconds: f64, fills: bool, matches: bool }
    type Shared = Arc<Show<Canvas<Bar>>>;

    struct Hall { show: Shared, stage: Arc<Mutex<Option<Stage>>>, way: Way, _tasks: Vec<Task> }
    impl App for Hall {
        fn event(&mut self, window: &Window, event: Event) -> bool {
            match event {
                Event::Resized { .. } => { self.show.change(Change::Size(window.pixels())); window.ask_for_frame(); self.frame(window) }
                Event::Displays => { self.show.change(Change::Facts(facts(window))); if let Some(stage) = &mut *held(&self.stage) { let _ = stage.displays_changed(); } window.ask_for_frame() }
                Event::Hidden(hides) => self.show.hide(hides),
                Event::KeyDown { key: Key::Escape, .. } | Event::Closing => { pplay_show::windows::modes::put_all_back(); pplay_window::quit() }
                Event::KeyDown { key: Key::Char('f'), .. } => { window.fill_screen(!window.fills_screen()); self.show.change(Change::FullScreen(window.fills_screen())) }
                _ => return false,
            }
            true
        }
        fn frame(&mut self, window: &Window) {
            let Some(stage) = &mut *held(&self.stage) else { return window.skipped() };
            if stage.size() != window.pixels() { stage.resize(window.pixels()) }
            let (wide, high) = window.pixels();
            let mut scene = Scene::default();
            scene.clear(size(wide as f64, high as f64), 1.0);
            if self.way == Way::Texture {
                let what = pplay_draw::What::Film { area: scene.size.rect(), corners: pplay_draw::Corners::NONE };
                scene.items.push(pplay_draw::Item { what, xf: pplay_draw::Xf::ID, clip: 0, opacity: 1.0 });
            }
            match stage.show(&scene, false) {
                Ok(shown) if shown.is_renewed => self.show.change(Change::Home(Home { window: window.handle(), graphics: stage.graphics().clone(), way: self.way, size: window.pixels(), facts: facts(window) })),
                Ok(shown) if shown.is_new => {}
                Ok(_) => window.skipped(),
                Err(error) => say(&format!("  the window wasn't drawn: {error}")),
            }
        }
    }

    pub fn main() {
        static WORDS: Words = Words;
        let _ = log::set_logger(&WORDS).map(|()| log::set_max_level(log::LevelFilter::Info));
        let list: Vec<String> = std::env::args().skip(1).collect();
        let has = |word: &str| list.iter().any(|one| one == word);
        let mut numbers = list.iter().filter_map(|one| one.parse::<f64>().ok());
        let trial = |fps, seconds, fills, matches| Trial { fps: exact(fps), seconds, fills, matches };
        let trials = match numbers.next() {
            Some(fps) => vec![trial(fps, numbers.next().unwrap_or(20.0), has("full") || has("match"), has("match"))],
            None => vec![trial(23.976, 12.0, false, false), trial(25.0, 12.0, false, false), trial(59.94, 12.0, false, false), trial(23.976, 15.0, true, false), trial(50.0, 10.0, true, false)],
        };
        let uses_texture = has("texture");
        pplay_show::windows::modes::repair();
        pplay_window::run(move || {
            let opening = Opening { kind: Default::default(), title: "PPlay pace".into(), size: size(960.0, 540.0), least: size(320.0, 180.0), place: None, is_maximized: false, shape: None, waits: false };
            let opened = Window::open(&opening, |window| Box::new(begin(window, trials, uses_texture)));
            if let Err(problem) = opened { say(&problem); pplay_window::quit() }
        });
        pplay_show::windows::modes::put_all_back();
    }
    fn exact(fps: f64) -> f64 { [23.976, 29.97, 47.952, 59.94].into_iter().find(|one| (one - fps).abs() < 0.02).map_or(fps, |one: f64| one.ceil() / 1.001) }

    fn begin(window: &Window, trials: Vec<Trial>, uses_texture: bool) -> Hall {
        let hwnd = HWND(window.handle() as _);
        let has_planes = pplay_d3d::has_planes();
        let stage = (has_planes || uses_texture).then(|| Stage::with(hwnd, window.pixels(), !uses_texture).expect("a stage"));
        let way = if uses_texture { Way::Texture } else if stage.as_ref().is_some_and(Stage::has_planes) { Way::Planes } else { Way::Window };
        let graphics = stage.as_ref().map_or_else(|| Graphics::for_window(hwnd).expect("a graphics card"), |stage| stage.graphics().clone());
        let display = window.display();
        say(&format!("{} on {}, {:.3} times a second, {}, the film comes as {way:?}", graphics.name(), display.name, display.hertz, if display.is_hdr { "HDR" } else { "SDR" }));
        let (sender, mut news) = pplay_base::channel();
        let show = Show::new(Home { window: window.handle(), graphics, way, size: window.pixels(), facts: facts(window) }, Box::new(|_| Ok(Bar)), move |news| sender.send(news));
        let show: Shared = Arc::new(show.expect("a thread"));
        let stage = Arc::new(Mutex::new(stage));
        let listens = spawn({
            let (stage, show, window) = (stage.clone(), show.clone(), window.clone());
            async move {
                while let Some(news) = news.next().await {
                    let mut stage = held(&stage);
                    match (news, &mut *stage) {
                        (News::Plane(fresh), Some(stage)) => {
                            let plane = fresh.plane(window.pixels()).expect("a plane");
                            if let Err(error) = stage.set_film(Some(plane)) { say(&format!("  no film in the window: {error}")) }
                            show.took(&fresh);
                        }
                        (News::Picture(texture), Some(stage)) => { let _ = stage.set_film_texture(Some(&texture)); window.ask_for_frame() }
                        (News::Lost, _) => { say("  the graphics card was lost"); window.ask_for_frame() }
                        _ => {}
                    }
                }
            }
        });
        let plays = spawn({
            let (show, window) = (show.clone(), window.clone());
            async move {
                for trial in trials {
                    if window.fills_screen() != trial.fills { window.fill_screen(trial.fills) }
                    show.change(Change::FullScreen(trial.fills));
                    show.change(Change::Matches(trial.matches));
                    pplay_base::sleep(Duration::from_millis(700)).await;
                    play(&show, &window, &trial).await;
                }
                say("That's all. It is in pace.txt too.");
                pplay_show::windows::modes::put_all_back();
                pplay_window::quit();
            }
        });
        Hall { show, stage, way, _tasks: vec![listens, plays] }
    }

    async fn play(show: &Shared, window: &Window, trial: &Trial) {
        let (stop, watch, seen) = (Stop::new(), Watch::new(), Arc::new(Mutex::new(Vec::<Shown>::with_capacity(4096))));
        let lane = Lane::of(&stop, 4);
        let (feed, length) = (show.feed(&lane), 1.0 / trial.fps);
        let giver = std::thread::spawn({ let stop = stop.clone(); move || for number in 0.. {
            // As Matroska has them, in whole milliseconds.
            let at = (number as f64 * length * 1000.0).round() / 1000.0;
            if stop.is_on() || feed.give(frame(at, length)).is_err() { break }
        } });
        show.watch({ let seen = seen.clone(); move |shown| held(&seen).push(shown) });
        show.set_film(Some(Film { pictures: lane, stop: stop.clone(), clock: Box::new(watch.clone()), words: None, length }));
        show.play(true);
        if trial.matches { pplay_base::sleep(Duration::from_secs(4)).await }
        watch.play(true);
        show.ring();
        // The first two seconds are for finding the refreshes.
        pplay_base::sleep(Duration::from_secs(2)).await;
        held(&seen).clear();
        let (before, begins, at) = (worked(), Instant::now(), watch.read().at);
        let early = show.report();
        pplay_base::sleep(Duration::from_secs_f64(trial.seconds)).await;
        let (took, passed, report) = (worked() - before, begins.elapsed().as_secs_f64(), show.report());
        let heard = watch.read().at - at;
        stop.turn_on();
        show.set_film(None);
        let _ = giver.join();
        let seen = std::mem::take(&mut *held(&seen));
        let hertz = window.display().hertz;
        say(&format!("\n{:.3} pictures a second on {hertz:.3} refreshes, {}, {}:", trial.fps, if trial.fills { "the whole display" } else { "a window" },
                     match report.is_direct { Some(true) => "taken by the display as they are", Some(false) => "put together by Windows", None => "nobody says how they get there" }));
        let seen: Vec<Shown> = seen.into_iter().filter(|shown| shown.handed_over >= begins).collect();
        if std::env::args().any(|one| one == "each") {
            let from = |at: Instant| (at - begins.min(at)).as_secs_f64() * 1000.0 - (begins - at.min(begins)).as_secs_f64() * 1000.0;
            for shown in &seen { say(&format!("  {:9.3} wanted {:9.2} due {:9.2} handed over {:9.2} seen {:9.2}", shown.at, from(shown.wanted), from(shown.due), from(shown.handed_over), shown.seen.map_or(0.0, from))) }
        }
        let knows = seen.iter().filter(|shown| shown.seen.is_some()).count() * 2 > seen.len();
        let times: Vec<f64> = seen.iter().filter_map(|shown| if knows { shown.seen } else { Some(shown.handed_over) }).map(|at| (at - begins.min(at)).as_secs_f64()).collect();
        let (mut stays, mut worst) = (BTreeMap::<i64, u32>::new(), 0.0f64);
        for two in times.windows(2) {
            let refreshes = (two[1] - two[0]) * hertz;
            *stays.entry(refreshes.round() as i64).or_default() += 1;
            worst = worst.max((refreshes - refreshes.round()).abs() / hertz * 1000.0);
        }
        say(&format!("  {}: {}; at most {worst:.2} ms beside a refresh", if knows { "on the display for refreshes" } else { "handed over after refreshes" },
                     stays.iter().map(|(stays, count)| format!("{count} x {stays}")).collect::<Vec<_>>().join(", ")));
        let late = |from: fn(&Shown) -> Option<Instant>| {
            let mut all: Vec<f64> = seen.iter().filter_map(|shown| from(shown).map(|at| (at - shown.due.min(at)).as_secs_f64() * 1000.0 - (shown.due - at.min(shown.due)).as_secs_f64() * 1000.0)).collect();
            all.sort_by(f64::total_cmp);
            if all.is_empty() { "unknown".into() } else { format!("{:.2} / {:.2} / {:.2} ms", all[all.len() / 100], all[all.len() / 2], all[all.len() * 99 / 100]) }
        };
        say(&format!("  handed over after the refresh it was meant for (1 %, middle, 99 %): {}", late(|shown| Some(shown.handed_over))));
        say(&format!("  seen after it: {}", late(|shown| shown.seen)));
        let (tally, was) = (report.tally, early.tally);
        say(&format!("  {} shown, {} left out, {} handed over too late, {} seen too late, {} uneven, {} a little, {} times nothing was there, {:.2} ms after the sound",
                     tally.presented - was.presented, tally.drops - was.drops, tally.behind - was.behind, tally.late - was.late, tally.uneven - was.uneven, tally.slight - was.slight,
                     report.starved - early.starved, tally.off * 1000.0));
        say(&format!("  sound x {:.6} ({}), really {:.6}; handed over {} refreshes earlier; {}", report.factor, if report.is_locked { "locked" } else { "free" }, heard / passed, report.lead,
                     if report.is_variable { "the display waits for pictures" } else { "the display keeps its beat" }));
        say(&format!("  graphics card {:.3} ms a picture, at most {:.3}; processor {:.2} % of one core", report.took * 1000.0, report.longest * 1000.0, took / passed * 100.0));
    }
}
