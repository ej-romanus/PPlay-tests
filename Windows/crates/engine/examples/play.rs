//! Plays films in a window as the app does, and prints how that went, for trying the whole player on a real computer.
//!
//!     play.exe film.mkv [film.mkv ...] [seconds=8] [full] [texture] [processor] [loud] [net=NAME ...] [finer] [lift] [pictures] [jumps=3]
//!     play.exe film.mkv stay        until it is closed: space, the arrows, `.` and `,` for single pictures, F
//!
//! It writes play.txt beside itself, and with `pictures` what it painted. Silent, unless `loud`.

#[cfg(not(windows))]
fn main() { println!("This is for Windows.") }

#[cfg(windows)]
fn main() { on_windows::main() }

#[cfg(windows)]
mod on_windows {
    use std::collections::BTreeMap;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use pplay_base::{Task, spawn};
    use pplay_d3d::{Graphics, Stage};
    use pplay_decode::{Card, PictureWish};
    use pplay_draw::{Corners, Item, Scene, What, Xf, size};
    use pplay_engine::{Event as Heard, Jump, Opening, Player};
    use pplay_film::Source;
    use pplay_painter::{Effect, Lift, Look, Painter};
    use pplay_reel::ff::Kind;
    use pplay_reel::held;
    use pplay_show::windows::{Canvas, Change, Facts};
    use pplay_show::{Home, Show, Shown, Way};
    use pplay_window::{App, Event, Key, Opening as Opens, Window};
    use windows::Win32::Foundation::{FILETIME, HWND};
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    type Plays = Player<Canvas<Painter>>;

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
    /// What it has of the memory in MB: promised by Windows, and really in use.
    fn memory() -> (f64, f64) {
        let mut now = PROCESS_MEMORY_COUNTERS::default();
        // SAFETY: the place lives for the call and is as large as it says.
        let _ = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut now, size_of::<PROCESS_MEMORY_COUNTERS>() as u32) };
        (now.PagefileUsage as f64 / 1e6, now.WorkingSetSize as f64 / 1e6)
    }
    fn beside(name: &str) -> PathBuf { std::env::current_exe().map_or_else(|_| name.into(), |path| path.with_file_name(name)) }
    /// To the console, and into a file, because a window that closes takes its words along.
    fn say(words: &str) {
        println!("{words}");
        static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
        let mut file = held(&FILE);
        if file.is_none() { *file = std::fs::OpenOptions::new().create(true).append(true).open(beside("play.txt")).ok() }
        if let Some(file) = &mut *file { let _ = writeln!(file, "{words}"); }
    }
    struct Words;
    impl log::Log for Words {
        fn enabled(&self, from: &log::Metadata) -> bool { from.level() <= log::Level::Info }
        fn log(&self, record: &log::Record) { if self.enabled(record.metadata()) { say(&format!("  [{}]", record.args())) } }
        fn flush(&self) {}
    }

    #[derive(Clone, Default)]
    struct Plan { films: Vec<String>, seconds: f64, jumps: u32, fills: bool, uses_texture: bool, uses_processor: bool, is_loud: bool, nets: Vec<String>, is_finer: bool, lifts: bool, saves: bool, stays: bool }
    fn plan() -> Plan {
        let mut plan = Plan { seconds: 8.0, jumps: 3, ..Plan::default() };
        for one in std::env::args().skip(1) {
            match one.split_once('=') {
                Some(("seconds", value)) => plan.seconds = value.parse().unwrap_or(8.0),
                Some(("jumps", value)) => plan.jumps = value.parse().unwrap_or(3),
                Some(("net", value)) => plan.nets.push(value.into()),
                _ => match one.as_str() {
                    "full" => plan.fills = true,
                    "texture" => plan.uses_texture = true,
                    "processor" => plan.uses_processor = true,
                    "loud" => plan.is_loud = true,
                    "finer" => plan.is_finer = true,
                    "lift" => plan.lifts = true,
                    "pictures" => plan.saves = true,
                    "stay" => plan.stays = true,
                    _ => plan.films.push(one),
                },
            }
        }
        plan
    }

    struct Hall { player: Arc<Plays>, stage: Arc<Mutex<Option<Stage>>>, way: Way, _tasks: Vec<Task> }
    impl App for Hall {
        fn event(&mut self, window: &Window, event: Event) -> bool {
            let show = self.player.show();
            let by = |seconds: f64| self.player.jump(self.player.place() + seconds, Jump::Exact);
            match event {
                Event::Resized { .. } => { show.change(Change::Size(window.pixels())); window.ask_for_frame(); self.frame(window) }
                Event::Displays => { show.change(Change::Facts(facts(window))); if let Some(stage) = &mut *held(&self.stage) { let _ = stage.displays_changed(); } window.ask_for_frame() }
                Event::Hidden(hides) => self.player.hide(hides),
                Event::KeyDown { key: Key::Escape, .. } | Event::Closing => { self.player.close(); pplay_show::windows::modes::put_all_back(); pplay_window::quit() }
                Event::KeyDown { key: Key::Char('f'), .. } => { window.fill_screen(!window.fills_screen()); show.change(Change::FullScreen(window.fills_screen())) }
                Event::KeyDown { key: Key::Char(' '), .. } => if self.player.state().plays { self.player.pause() } else { self.player.play() },
                Event::KeyDown { key: Key::Char('.'), .. } => self.player.step(1),
                Event::KeyDown { key: Key::Char(','), .. } => self.player.step(-1),
                Event::KeyDown { key: Key::Left, .. } => by(-10.0),
                Event::KeyDown { key: Key::Right, .. } => by(10.0),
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
            if self.way == Way::Texture { scene.items.push(Item { what: What::Film { area: scene.size.rect(), corners: Corners::NONE }, xf: Xf::ID, clip: 0, opacity: 1.0 }) }
            match stage.show(&scene, false) {
                Ok(shown) if shown.is_renewed => {
                    let graphics = stage.graphics().clone();
                    self.player.show().change(Change::Home(Home { window: window.handle(), graphics: graphics.clone(), way: self.way, size: window.pixels(), facts: facts(window) }));
                    self.player.set_card(Card::new(&graphics).ok());
                }
                Ok(shown) if shown.is_new => {}
                Ok(_) => window.skipped(),
                Err(error) => say(&format!("  the window wasn't drawn: {error}")),
            }
        }
    }

    pub fn main() {
        static WORDS: Words = Words;
        let _ = log::set_logger(&WORDS).map(|()| log::set_max_level(log::LevelFilter::Info));
        let plan = plan();
        pplay_show::windows::modes::repair();
        pplay_window::run(move || {
            let opening = Opens { kind: Default::default(), title: "PPlay play".into(), size: size(1280.0, 720.0), least: size(320.0, 180.0), place: None, is_maximized: false, shape: None, waits: false };
            if let Err(problem) = Window::open(&opening, |window| Box::new(begin(window, plan))) { say(&problem); pplay_window::quit() }
        });
        pplay_show::windows::modes::put_all_back();
    }

    type Told = Arc<Mutex<Vec<(u32, Instant, String)>>>;

    fn begin(window: &Window, plan: Plan) -> Hall {
        let hwnd = HWND(window.handle() as _);
        let has_planes = pplay_d3d::has_planes();
        let stage = (has_planes || plan.uses_texture).then(|| Stage::with(hwnd, window.pixels(), !plan.uses_texture).expect("a stage"));
        let way = if plan.uses_texture { Way::Texture } else if stage.as_ref().is_some_and(Stage::has_planes) { Way::Planes } else { Way::Window };
        let graphics = stage.as_ref().map_or_else(|| Graphics::for_window(hwnd).expect("a graphics card"), |stage| stage.graphics().clone());
        let display = window.display();
        say(&format!("\n{}, {:.3} times a second, {}, {:?}, the film comes as {way:?}", graphics.name(), display.hertz, if display.is_hdr { "HDR" } else { "SDR" }, window.pixels()));
        let (sender, mut news) = pplay_base::channel();
        let told: Told = Arc::default();
        let home = Home { window: window.handle(), graphics: graphics.clone(), way, size: window.pixels(), facts: facts(window) };
        let player = Player::new(move |tell| Show::new(home, Box::new(Painter::new), tell), || Box::new(pplay_sound::windows::Device::new()), vec![PathBuf::from(r"C:\Windows\Fonts")], {
            let told = told.clone();
            move |number, event| {
                // The device's name may be somebody's own.
                let words = match &event {
                    Heard::Opened(_) => "Opened".into(),
                    Heard::Plane(_) | Heard::Texture(_) => String::new(),
                    Heard::Sound(format) => format!("Sound({} Hz, {} places, {:?}, {:?})", format.rate, format.places.len(), format.way, format.kind),
                    other => format!("{other:?}"),
                };
                if !words.is_empty() { held(&told).push((number, Instant::now(), words)) }
                let _ = sender.send(event);
            }
        }).expect("a player");
        match if plan.uses_processor { Err(pplay_reel::Fault::Other("not wanted".into())) } else { Card::new(&graphics) } {
            Ok(card) => player.set_card(Some(card)),
            Err(fault) => say(&format!("  the processor decodes: {fault}")),
        }
        let player = Arc::new(player);
        let stage = Arc::new(Mutex::new(stage));
        let listens = spawn({
            let (stage, player, window) = (stage.clone(), player.clone(), window.clone());
            async move {
                while let Some(event) = news.next().await {
                    let mut stage = held(&stage);
                    match (event, &mut *stage) {
                        (Heard::Plane(fresh), Some(stage)) => {
                            let plane = fresh.plane(window.pixels()).expect("a plane");
                            if let Err(error) = stage.set_film(Some(plane)) { say(&format!("  no film in the window: {error}")) }
                            player.show().took(&fresh);
                        }
                        (Heard::Texture(texture), Some(stage)) => { let _ = stage.set_film_texture(Some(&texture)); window.ask_for_frame() }
                        (Heard::Lost, _) => { say("  the graphics card was lost"); window.ask_for_frame() }
                        (Heard::Opened(about), _) => player.hear(about.streams.iter().find(|one| one.kind == Kind::Sound).map(|one| one.index)),
                        _ => {}
                    }
                }
            }
        });
        let plays = spawn({
            let (player, window) = (player.clone(), window.clone());
            async move {
                let mut look = Look { finer: plan.is_finer.then_some(1.0), lift: if plan.lifts { Lift::Lights { peak: 2.5 } } else { Lift::Off }, ..Look::default() };
                look.sets = plan.nets.iter().map(|name| vec![Effect::Net(name.clone())]).collect();
                player.show().change(Change::Look(look));
                // As somebody does it: the window is there first.
                pplay_base::sleep(Duration::from_millis(500)).await;
                if plan.fills { window.fill_screen(true); player.show().change(Change::FullScreen(true)) }
                pplay_base::sleep(Duration::from_millis(700)).await;
                for film in &plan.films { play(&player, &window, &plan, film, &told).await }
                if plan.stays { return }
                player.close();
                pplay_base::sleep(Duration::from_millis(300)).await;
                let (all, used) = memory();
                say(&format!("closed: {all:.0} MB, {used:.0} in use"));
                pplay_show::windows::modes::put_all_back();
                pplay_window::quit();
            }
        });
        Hall { player, stage, way, _tasks: vec![listens, plays] }
    }

    /// Waits until the film told that.
    async fn wait(told: &Told, number: u32, since: Instant, what: &str, most: f64) -> Option<f64> {
        loop {
            let found = held(told).iter().find(|one| one.0 == number && one.1 >= since && one.2.starts_with(what)).map(|one| (one.1 - since).as_secs_f64() * 1000.0);
            if found.is_some() || since.elapsed().as_secs_f64() > most { return found }
            pplay_base::sleep(Duration::from_millis(2)).await;
        }
    }
    fn millis(time: Option<f64>) -> String { time.map_or_else(|| "never".into(), |time| format!("{time:.0} ms")) }

    async fn play(player: &Arc<Plays>, window: &Window, plan: &Plan, film: &str, told: &Told) {
        let name = Path::new(film).file_name().map_or_else(|| film.into(), |name| name.to_string_lossy().into_owned());
        let seen = Arc::new(Mutex::new(Vec::<Shown>::with_capacity(4096)));
        player.show().watch({ let seen = seen.clone(); move |shown| held(&seen).push(shown) });
        let begins = Instant::now();
        let source = Source { url: film.into(), ..Source::default() };
        let number = player.open(Opening { volume: if plan.is_loud { 1.0 } else { 0.0 }, pictures: PictureWish { uses_card: !plan.uses_processor, ..PictureWish::default() }, ..Opening::of(source) });
        let opened = wait(told, number, begins, "Opened", 20.0).await;
        let first = wait(told, number, begins, "Picture", 20.0).await;
        say(&format!("\n{name}: open after {}, its first picture after {}", millis(opened), millis(first)));
        if let Some(about) = player.about() {
            let picture = about.picture.map(|place| &about.streams[place]);
            say(&format!("  {} {:?}, {:.3} a second, {:.1} Mbit/s, {:.0} s, {} sounds", picture.map_or("?", |one| one.codec_name()), about.film, about.fps, std::fs::metadata(film).map_or(0, |file| file.len()) as f64 * 8e-6 / about.length.max(1.0), about.length,
                         about.streams.iter().filter(|one| one.kind == Kind::Sound).count()));
        }
        if first.is_none() { for (_, _, words) in held(told).iter().filter(|one| one.0 == number) { say(&format!("  {words}")) } return }
        if plan.stays { return }
        pplay_base::sleep(Duration::from_secs(2)).await;
        held(&seen).clear();
        let (from, work, early) = (Instant::now(), worked(), player.report());
        pplay_base::sleep(Duration::from_secs_f64(plan.seconds)).await;
        let (took, passed, report) = (worked() - work, from.elapsed().as_secs_f64(), player.report());
        let shown: Vec<Shown> = std::mem::take(&mut *held(&seen));
        let hertz = window.display().hertz;
        say(&format!("  decoded by {:?}{}, painted at {:?}, {}", player.way(), if player.adds_layer() { " with the second layer" } else { "" }, window.pixels(),
                     match report.is_direct { Some(true) => "taken by the display as it is", Some(false) => "put together by Windows", None => "nobody says how it gets to the display" }));
        let knows = shown.iter().filter(|one| one.seen.is_some()).count() * 2 > shown.len();
        let times: Vec<f64> = shown.iter().filter_map(|one| if knows { one.seen } else { Some(one.handed_over) }).map(|at| at.saturating_duration_since(from).as_secs_f64()).collect();
        let mut stays = BTreeMap::<i64, u32>::new();
        for two in times.windows(2) { *stays.entry(((two[1] - two[0]) * hertz).round() as i64).or_default() += 1 }
        say(&format!("  {} refreshes of {hertz:.3}: {}", if knows { "on the display for" } else { "handed over after" }, stays.iter().map(|(stays, count)| format!("{count} x {stays}")).collect::<Vec<_>>().join(", ")));
        let (tally, was) = (report.tally, early.tally);
        say(&format!("  {} shown, {} left out, {} handed over too late, {} seen too late, {} uneven, {} times nothing was there, {:.2} ms after the sound, sound x {:.6} ({})",
                     tally.presented - was.presented, tally.drops - was.drops, tally.behind - was.behind, tally.late - was.late, tally.uneven - was.uneven, report.starved - early.starved,
                     tally.off * 1000.0, report.factor, if report.is_locked { "locked" } else { "free" }));
        let (all, used) = memory();
        say(&format!("  graphics card {:.2} ms a picture, at most {:.2}; processor {:.1} % of one core; {all:.0} MB, {used:.0} in use", report.took * 1000.0, report.longest * 1000.0, took / passed * 100.0));
        let (sender, receiver) = std::sync::mpsc::channel();
        player.show().change(Change::Ask(Box::new(move |painter: &mut Painter, frame| { let _ = sender.send((painter.state(), frame.map(|frame| painter.take(frame)))); })));
        let mut answer = None;
        for _ in 0..30 { pplay_base::sleep(Duration::from_millis(100)).await; answer = receiver.try_recv().ok(); if answer.is_some() { break } }
        if let Some((state, picture)) = answer {
            say(&format!("  {state:?}"));
            match picture {
                Some(Ok(picture)) if plan.saves => save(&beside(&format!("play-{}{}{}.png", name.replace('.', "-"), if plan.nets.is_empty() { "" } else { "-net" }, if plan.is_finer { "-finer" } else { "" })), &picture),
                Some(Err(error)) => say(&format!("  no picture of it: {error}")),
                _ => {}
            }
        }
        // Jumps
        let length = player.length();
        let mut waits = Vec::new();
        for turn in 0..plan.jumps {
            let to = length * [0.7, 0.2, 0.9, 0.05, 0.5][turn as usize % 5];
            let since = Instant::now();
            player.jump(to, Jump::Exact);
            waits.push(millis(wait(told, number, since, "Picture", 10.0).await));
            pplay_base::sleep(Duration::from_millis(700)).await;
        }
        if !waits.is_empty() { say(&format!("  jumps: {}", waits.join(", "))) }
        player.pause();
        pplay_base::sleep(Duration::from_millis(200)).await;
        let (since, mut steps) = (Instant::now(), 0);
        for _ in 0..4 { player.step(1); if wait(told, number, Instant::now(), "Stepped", 1.0).await.is_some() { steps += 1 } }
        let (on, back) = (since.elapsed().as_secs_f64() * 250.0, Instant::now());
        player.step(-1);
        let back = millis(wait(told, number, back, "Picture", 5.0).await);
        say(&format!("  {steps} of 4 single pictures on, {on:.0} ms each, and one back: {back}"));
        for (_, at, words) in held(told).iter().filter(|one| one.0 == number && !["Picture", "Stepped", "Opened"].iter().any(|known| one.2.starts_with(known))) { say(&format!("  {:6.0} ms {words}", (*at - begins).as_secs_f64() * 1000.0)) }
    }

    fn save(path: &Path, picture: &pplay_draw::Picture) {
        let Ok(file) = std::fs::File::create(path) else { return };
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), picture.width, picture.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        if let Ok(mut writer) = encoder.write_header() { let _ = writer.write_image_data(&picture.pixels); }
    }
}
