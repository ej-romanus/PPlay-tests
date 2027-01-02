//! A real window, and somebody who uses it: another thread moves the mouse and presses keys as a person would, and looks at what came of it.
//! Under Wine: `cargo test -p pplay-window --target x86_64-pc-windows-gnullvm --no-run`, then `scripts/wine.sh <the program>`.
#![cfg(windows)]

use std::cell::Cell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use pplay_base::exec;
use pplay_draw::{Point, Rect, rect, size};
use pplay_window::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{s, w};

#[derive(Default)]
struct Seen { events: Mutex<Vec<String>>, frames: AtomicUsize, ticks: AtomicUsize }

impl Seen {
    fn take(&self) -> Vec<String> { std::mem::take(&mut *self.events.lock().unwrap()) }
    /// Waits until something was told that begins with this.
    fn wait(&self, what: &str) -> String {
        let begin = Instant::now();
        loop {
            if let Some(event) = self.events.lock().unwrap().iter().find(|event| event.starts_with(what)) { return event.clone() }
            assert!(begin.elapsed() < Duration::from_secs(5), "{what} never came, only {:?}", self.events.lock().unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn count(&self, what: &str) -> usize { self.events.lock().unwrap().iter().filter(|event| event.starts_with(what)).count() }
}

struct Page { seen: Arc<Seen>, moves: bool, pace: Option<HANDLE>, shade: u32 }

impl App for Page {
    fn event(&mut self, window: &Window, event: Event) -> bool {
        self.seen.events.lock().unwrap().push(format!("{event:?}"));
        match event {
            Event::KeyDown { key: Key::F(11), .. } => { window.fill_screen(!window.fills_screen()); self.seen.events.lock().unwrap().push("done".into()); true }
            Event::KeyDown { key: Key::Char('f'), .. } => true,
            Event::KeyDown { key: Key::Char('m'), .. } => { self.moves = !self.moves; window.ask_for_frame(); true }
            _ => { window.ask_for_frame(); false }
        }
    }

    fn frame(&mut self, window: &Window) {
        self.seen.frames.fetch_add(1, SeqCst);
        self.shade = (self.shade + 3) % 200;
        let (width, height) = window.pixels();
        unsafe {
            let hwnd = HWND(window.handle() as *mut c_void);
            let context = GetDC(Some(hwnd));
            let fill = |area: RECT, color: u32| {
                let brush = CreateSolidBrush(COLORREF(color));
                FillRect(context, &area, brush);
                let _ = DeleteObject(brush.into());
            };
            fill(RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 }, 0x30_20_10 + self.shade);
            fill(RECT { left: 0, top: 0, right: width as i32, bottom: 40 }, 0x80_40_20);
            fill(RECT { left: width as i32 - 40, top: 0, right: width as i32, bottom: 40 }, 0x20_20_C0);
            ReleaseDC(Some(hwnd), context);
            // What a display does: some time after a picture, it takes the next.
            if let Some(pace) = self.pace {
                let pace = pace.0 as isize;
                std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(10)); let _ = ReleaseSemaphore(HANDLE(pace as _), 1, None); });
            }
        }
        if self.moves { window.ask_for_frame() }
    }

    fn zone(&self, at: Point) -> Zone {
        match at {
            Point { y, .. } if y >= 40.0 => Zone::Content, Point { x, .. } if x < 100.0 => Zone::Minimize,
            Point { x, .. } if x < 140.0 => Zone::Maximize, Point { x, .. } if x < 180.0 => Zone::Close, _ => Zone::Caption
        }
    }
}

fn opening(title: &str) -> Opening {
    Opening {
        kind: Kind::Main, title: title.into(), size: size(900.0, 600.0), least: size(400.0, 300.0), place: Some(rect(200.0, 150.0, 900.0, 600.0)),
        is_maximized: false, shape: None, waits: true
    }
}

// MARK: The one who uses it

fn mouse(flags: MOUSE_EVENT_FLAGS, x: i32, y: i32, data: i32) {
    let (width, height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let whole = |at: i32, all: i32| (at * 65536 + all / 2) / all;
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: whole(x, width), dy: whole(y, height), mouseData: data as u32, dwFlags: flags, ..Default::default() } }
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32); }
    std::thread::sleep(Duration::from_millis(15));
}
fn go(x: i32, y: i32) { mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, x, y, 0) }
fn press() { mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0) }
fn let_go() { mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0) }

fn key(key: VIRTUAL_KEY, letter: u16, is_up: bool) -> INPUT {
    let mut flags = if letter != 0 { KEYEVENTF_UNICODE } else { KEYBD_EVENT_FLAGS(0) };
    if is_up { flags |= KEYEVENTF_KEYUP }
    let scan = if letter != 0 { letter } else { unsafe { MapVirtualKeyW(key.0 as u32, MAPVK_VK_TO_VSC) as u16 } };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, ..Default::default() } } }
}
fn tap(which: VIRTUAL_KEY) {
    unsafe { SendInput(&[key(which, 0, false), key(which, 0, true)], size_of::<INPUT>() as i32); }
    std::thread::sleep(Duration::from_millis(30));
}

fn outer(hwnd: HWND) -> RECT { let mut area = RECT::default(); unsafe { GetWindowRect(hwnd, &mut area).unwrap(); } area }
fn settle() { std::thread::sleep(Duration::from_millis(250)) }

struct User { seen: Arc<Seen>, hwnd: HWND, door: exec::Door }

impl User {
    /// Asks something of the window on its own thread.
    fn ask<T: Send + 'static>(&self, work: impl FnOnce(&Window) -> T + Send + 'static) -> T {
        let (sender, answer) = mpsc::channel();
        self.door.send(move || {
            HERE.with(|here| sender.send(work(here.take().as_ref().inspect(|window| here.set(Some((*window).clone()))).unwrap())).unwrap())
        });
        answer.recv_timeout(Duration::from_secs(10)).unwrap()
    }
    fn middle(&self) -> (i32, i32) { let area = outer(self.hwnd); ((area.left + area.right) / 2, (area.top + area.bottom) / 2) }
}

thread_local! { static HERE: Cell<Option<Window>> = const { Cell::new(None) }; }

/// Opens the window, lets `user` use it on another thread, and ends when that is done.
fn with_window(title: &'static str, paced: bool, user: impl FnOnce(&User) + Send + 'static) {
    let seen = Arc::new(Seen::default());
    let (mine, result) = (seen.clone(), Arc::new(Mutex::new(None)));
    let end = result.clone();
    run(move || {
        let pace = paced.then(|| unsafe { CreateSemaphoreW(None, 1, 100, None).unwrap() });
        let page = mine.clone();
        let window = Window::open(&opening(title), move |window| {
            if let Some(pace) = pace { window.pace_with(Some(pace.0 as isize)) }
            Box::new(Page { seen: page, moves: false, pace, shade: 0 })
        }).unwrap();
        HERE.set(Some(window.clone()));
        let (hwnd, door, ticking) = (window.handle(), exec::Door::new(), mine.clone());
        exec::spawn(async move {
            loop { exec::millis(20).await; if TICKS.with(|ticks| ticks.get()) { ticking.ticks.fetch_add(1, SeqCst); } else { exec::seconds(0.3).await } }
        });
        std::thread::spawn(move || {
            let user_of = User { seen: mine, hwnd: HWND(hwnd as _), door: door.clone() };
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| user(&user_of)));
            *end.lock().unwrap() = Some(outcome);
            door.send(quit);
        });
    });
    HERE.set(None);
    if let Some(Err(reason)) = result.lock().unwrap().take() { std::panic::resume_unwind(reason) }
}

thread_local! { static TICKS: Cell<bool> = const { Cell::new(true) }; }

/// One after the other: there is one mouse.
#[test]
fn everything() {
    if let Ok(link) = std::env::var("PPLAY_LATER") {
        assert!(!claim("PPlayTest", &[link, "magnet:?xt=urn:btih:0".into()]), "a second copy thinks it is the first");
        return
    }
    assert!(claim("PPlayTest", &[]));
    for (name, paced) in [("by time", false), ("by a swap chain", true)] { println!("== {name}"); with_window("PPlay", paced, usual) }
    println!("== small"); small();
}

fn usual(user: &User) {
    let (seen, hwnd) = (&user.seen, user.hwnd);
    let begin = Instant::now();
    while seen.frames.load(SeqCst) == 0 { assert!(begin.elapsed() < Duration::from_secs(5), "no first picture"); std::thread::sleep(Duration::from_millis(1)); }
    settle();
    assert_eq!(user.ask(|window| (window.size(), window.scale(), window.place().rect)).2, rect(200.0, 150.0, 900.0, 600.0));
    println!("size {:?}, display {:?}", user.ask(|window| window.size()), user.ask(|window| window.display()));
    println!("system {:?}", user.ask(|_| system()));
    unsafe { let _ = SetForegroundWindow(hwnd); }
    settle();

    // The mouse.
    seen.take();
    let (x, y) = user.middle();
    go(x - 10, y); go(x, y);
    settle();
    press(); let_go(); press(); let_go();
    settle();
    let events = seen.take();
    println!("{events:?}");
    let kinds: Vec<_> = events.iter().filter(|event| event.starts_with("Press") || event.starts_with("Release"))
        .map(|event| event.split(' ').next().unwrap()).collect();
    assert_eq!(kinds, ["Press", "Release", "Press", "Release"]);
    assert!(events.iter().any(|event| event.contains("clicks: 2")), "a double click");
    mouse(MOUSEEVENTF_WHEEL, 0, 0, -120);
    let wheel = seen.wait("Wheel");
    assert!(wheel.contains("dy: -120.0") && wheel.contains("dx: 0.0"), "{wheel}");
    mouse(MOUSEEVENTF_WHEEL, 0, 0, 30);
    settle();
    assert!(seen.take().iter().any(|event| event.contains("dy: 30.0")), "a part of a notch");

    // Keys.
    tap(VK_F); tap(VK_A); tap(VK_LEFT);
    let smile: Vec<u16> = "😀".encode_utf16().collect();
    let inputs: Vec<_> = smile.iter().flat_map(|unit| [key(VIRTUAL_KEY(0), *unit, false), key(VIRTUAL_KEY(0), *unit, true)]).collect();
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32); }
    seen.wait("Text(\"😀\")");
    let events = seen.take();
    println!("{events:?}");
    assert!(events.iter().any(|event| event.contains("KeyDown { key: Char('f')")) && events.iter().any(|event| event.contains("key: Left")));
    assert!(events.contains(&"Text(\"a\")".into()) && !events.contains(&"Text(\"f\")".into()), "a key that was used is no letter");
    unsafe { SendInput(&[key(VK_CONTROL, 0, false), key(VK_C, 0, false), key(VK_C, 0, true), key(VK_CONTROL, 0, true)], size_of::<INPUT>() as i32); }
    let down = seen.wait("KeyDown");
    assert!(down.contains("Char('c')") && down.contains("ctrl: true"), "{down}");
    settle();
    assert_eq!(seen.count("Text"), 0);
    unsafe { SendMessageW(hwnd, WM_APPCOMMAND, None, Some(LPARAM(14 << 16))); }
    seen.wait("KeyDown { key: PlayPause");

    // At rest nothing happens.
    user.ask(|_| TICKS.set(false));
    settle(); std::thread::sleep(Duration::from_millis(600));
    let (frames, before) = (seen.frames.load(SeqCst), busy());
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(seen.frames.load(SeqCst), frames, "nothing was asked for");
    println!("busy at rest: {:?} of 2 s", busy() - before);
    user.ask(|_| TICKS.set(true));

    // All the time.
    tap(VK_M);
    let frames = seen.frames.load(SeqCst);
    std::thread::sleep(Duration::from_secs(1));
    println!("pictures in a second: {}", seen.frames.load(SeqCst) - frames);
    assert!((40..=110).contains(&(seen.frames.load(SeqCst) - frames)));
    settle();

    // Taken by its title bar. Pictures and tasks go on.
    let before = outer(hwnd);
    go(before.left + 400, before.top + 20);
    press();
    let (frames, ticks) = (seen.frames.load(SeqCst), seen.ticks.load(SeqCst));
    std::thread::sleep(Duration::from_millis(500));
    for step in 1..=20 { go(before.left + 400 + step * 5, before.top + 20 + step * 3) }
    std::thread::sleep(Duration::from_millis(300));
    println!("while moving: {} pictures, {} ticks", seen.frames.load(SeqCst) - frames, seen.ticks.load(SeqCst) - ticks);
    let (drew, ticked) = (seen.frames.load(SeqCst) - frames, seen.ticks.load(SeqCst) - ticks);
    let_go();
    settle();
    let after = outer(hwnd);
    assert_eq!((after.left - before.left, after.top - before.top), (100, 60), "it went along with the mouse");
    assert!(drew > 30 && ticked > 15, "{drew} {ticked}");

    // Pulled by its right edge, as far as the screen goes: the one of GitHub's computers is small, so the window gets out of its corner first.
    user.ask(|window| window.move_to(rect(100.0, 80.0, 600.0, 500.0)));
    settle();
    let after = outer(hwnd);
    let pull = ((unsafe { GetSystemMetrics(SM_CXSCREEN) } - after.right) / 20).clamp(1, 5);
    seen.take();
    go(after.right - 2, after.top + 300);
    press();
    for step in 1..=20 { go(after.right - 2 + step * pull, after.top + 300) }
    let_go();
    settle();
    println!("pulled: {:?} to {:?}, {} sizes", after, outer(hwnd), seen.count("Resized"));
    assert_eq!(outer(hwnd).right - after.right, 20 * pull);
    assert!(seen.count("Resized") > 3);
    // No smaller than it may be.
    let now = outer(hwnd);
    go(now.right - 2, now.top + 300); press(); go(now.left + 50, now.top + 300); go(now.left + 40, now.top + 300); let_go();
    settle();
    println!("smallest {:?}", user.ask(|window| window.size()));
    assert!((user.ask(|window| window.size()).w - 400.0).abs() < 2.0);
    user.ask(|window| window.move_to(rect(200.0, 150.0, 900.0, 600.0)));
    settle();

    // The whole screen, and back to where it was.
    let before = outer(hwnd);
    let whole = unsafe { RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) } };
    for maximizes in [false, true] {
        user.ask(move |window| window.set_maximized(maximizes));
        settle();
        let here = outer(hwnd);
        seen.take();
        tap(VK_F11);
        settle();
        assert_eq!(outer(hwnd), whole);
        assert_eq!(user.ask(|window| window.pixels()), (whole.right as u32, whole.bottom as u32));
        let events = seen.take();
        // Without a taskbar, a maximized window is as large already.
        let place = |what: &str| events.iter().position(|event| event.starts_with(what));
        assert!(place("done") < place("Resized") || maximizes && place("Resized").is_none(), "the app is never called twice at once: {events:?}");
        assert!(!user.ask(|window| window.is_maximized()));
        let kept = user.ask(|window| window.place());
        assert_eq!((kept.rect, kept.is_maximized), (rect(200.0, 150.0, 900.0, 600.0), maximizes));
        shot(if maximizes { "full" } else { "first" });
        tap(VK_F11);
        settle();
        assert_eq!(outer(hwnd), here, "exactly where it was");
        assert_eq!(user.ask(|window| window.is_maximized()), maximizes);
    }
    user.ask(|window| window.set_maximized(false));
    settle();
    assert_eq!(outer(hwnd), before);

    // Its own buttons.
    let click = |x: i32| { let at = outer(hwnd); go(at.left + x, at.top + 25); press(); let_go(); settle(); };
    click(120);
    assert!(user.ask(|window| window.is_maximized()));
    let at = user.ask(|window| window.space());
    println!("maximized {:?} in {at:?}, inside {:?}", outer(hwnd), user.ask(|window| window.size()));
    click(128);
    assert!(!user.ask(|window| window.is_maximized()));
    seen.take();
    click(160);
    assert_eq!(seen.count("Closing"), 1);
    // Let go somewhere else, it isn't pressed.
    let at = outer(hwnd);
    go(at.left + 160, at.top + 25); press(); go(at.left + 160, at.top + 200); let_go();
    settle();
    assert_eq!(seen.count("Closing"), 1);
    seen.take();
    user.ask(|window| window.minimize());
    seen.wait("Hidden(true)");
    let frames = seen.frames.load(SeqCst);
    settle();
    assert!(seen.frames.load(SeqCst) - frames <= 1, "nobody sees it");
    user.ask(|window| window.bring_to_front());
    seen.wait("Hidden(false)");
    settle();

    // The shape of the film.
    user.ask(|window| window.fit(2.0));
    std::thread::sleep(Duration::from_millis(500));
    let fitted = user.ask(|window| window.size());
    assert!((fitted.w / fitted.h - 2.0).abs() < 0.01, "{fitted:?}");

    // The clipboard.
    user.ask(|_| copy("Grüße 😀\nzwei"));
    assert_eq!(user.ask(|_| pasted()).as_deref(), Some("Grüße 😀\nzwei"));
    user.ask(|_| copy_privately("secret"));
    assert_eq!(user.ask(|_| pasted()).as_deref(), Some("secret"));

    // A second copy.
    seen.take();
    let later = std::process::Command::new(std::env::current_exe().unwrap()).env("PPLAY_LATER", "stremio://detail/a b").output().unwrap();
    assert!(later.status.success(), "{}", String::from_utf8_lossy(&later.stdout));
    seen.wait("Open(\"stremio://detail/a b\")");
    seen.wait("Open(\"magnet:?xt=urn:btih:0\")");

    // What the system shows. Wine has little of it, but nothing of it may stop the app.
    user.ask(|window| {
        window.set_title("Another film");
        window.set_progress(Some(0.4));
        window.set_task_buttons(&[TaskButton { key: Key::Pause, name: "Pause".into(), is_on: true }]);
        window.set_media(Some(Media {
            title: "Film".into(), detail: "S1 E2".into(), is_playing: true, time: 5.0, length: 100.0, speed: 1.0, has_next: true, ..Media::default()
        }));
        window.set_cursor(Cursor::Hidden);
        window.set_typing(Some(rect(10.0, 60.0, 2.0, 20.0)));
        window.set_typing(None);
        stay_awake(Awake::Screen);
        stay_awake(Awake::Nothing);
    });
    let (sender, answer) = mpsc::channel();
    user.ask(move |_| {
        exec::spawn(async move {
            let put = put_note(Note { id: "one".into(), title: "A & B".into(), text: "Ready".into(), at: None, opens: "pplay:downloads".into() }).await;
            let registered = register(&Opens { links: vec!["stremio".into(), "magnet".into()], files: vec!["mkv".into()], file_name: "Film".into() }).await;
            unregister().await;
            let _ = sender.send((notes_allowed().await, put, notes_waiting().await, registered));
        });
    });
    println!("messages: {:?}", answer.recv_timeout(Duration::from_secs(20)).unwrap());
    user.ask(|window| window.set_media(None));
    settle();
}

fn small() {
    with_window("PPlay", false, |user| {
        settle();
        let seen = Arc::new(Seen::default());
        let mine = seen.clone();
        let hwnd = user.ask(move |_| {
            let opening = Opening {
                kind: Kind::Small, title: "Small".into(), size: size(480.0, 270.0), least: size(240.0, 100.0), place: None, is_maximized: false,
                shape: Some(2.0), waits: false
            };
            let window = Window::open(&opening, move |_| Box::new(Grip { seen: mine })).unwrap();
            let hwnd = window.handle();
            HERE.set(Some(window));
            hwnd
        });
        let hwnd = HWND(hwnd as _);
        settle();
        let space: Rect = user.ask(|window| window.space());
        let at = outer(hwnd);
        assert_eq!((at.right, at.bottom), (space.max_x() as i32 - 20, space.max_y() as i32 - 20), "in the corner");
        assert_eq!((at.right - at.left, at.bottom - at.top), (480, 240), "with the film's shape");
        let front = unsafe { GetForegroundWindow() };
        // Away from the corner, and back near to it.
        let drag = |x: i32, y: i32| {
            let at = outer(hwnd);
            go(at.left + 200, at.top + 100);
            press();
            for step in 1..=10 { go(at.left + 200 + x * step / 10, at.top + 100 + y * step / 10) }
            let_go();
            std::thread::sleep(Duration::from_millis(600));
        };
        drag(-400, -300);
        let away = outer(hwnd);
        assert_eq!((away.left - at.left, away.top - at.top), (-400, -300));
        drag(350, 260);
        assert_eq!(outer(hwnd), at, "it rests in the corner again");
        // Wine gives the keys to whatever is moved by its title bar. Windows doesn't.
        assert!(is_wine() || unsafe { GetForegroundWindow() } == front, "it never takes the keys");
        // Pulled at its upper left corner.
        go(at.left + 2, at.top + 2); press(); go(at.left - 50, at.top - 20); go(at.left - 98, at.top - 30); let_go();
        settle();
        let larger = outer(hwnd);
        println!("small {at:?} to {larger:?}");
        assert!(((larger.right - larger.left) as f64 / (larger.bottom - larger.top) as f64 - 2.0).abs() < 0.02 && larger.right == at.right
            && larger.bottom == at.bottom && larger.left < at.left);
        user.ask(|window| window.fit(1.5));
        let fitted = outer(hwnd);
        assert_eq!((fitted.left, fitted.bottom), (larger.left, larger.bottom));
        shot("small");
        // Two clicks are for the app.
        seen.take();
        go(at.left + 100, at.top + 100); press(); let_go(); press(); let_go();
        seen.wait("Press");
        assert!(seen.take().iter().any(|event| event.starts_with("Press") && event.contains("clicks: 2")));
        user.ask(|window| window.close());
        settle();
        assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    });
}

fn is_wine() -> bool { unsafe { GetModuleHandleW(w!("ntdll.dll")).is_ok_and(|system| GetProcAddress(system, s!("wine_get_version")).is_some()) } }

struct Grip { seen: Arc<Seen> }
impl App for Grip {
    fn event(&mut self, _: &Window, event: Event) -> bool { self.seen.events.lock().unwrap().push(format!("{event:?}")); false }
    fn frame(&mut self, window: &Window) {
        let (width, height) = window.pixels();
        unsafe {
            let hwnd = HWND(window.handle() as *mut c_void);
            let (context, brush) = (GetDC(Some(hwnd)), CreateSolidBrush(COLORREF(0x40_A0_40)));
            FillRect(context, &RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 }, brush);
            let _ = DeleteObject(brush.into());
            ReleaseDC(Some(hwnd), context);
        }
    }
    fn zone(&self, _: Point) -> Zone { Zone::Caption }
}

/// How long this process has used a processor.
fn busy() -> Duration {
    let (mut made, mut ended, mut kernel, mut user) = Default::default();
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut made, &mut ended, &mut kernel, &mut user).unwrap(); }
    let ticks = |time: FILETIME| (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64;
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

/// Gives whoever watches from outside the time to take a picture of the screen, if asked to.
fn shot(name: &str) {
    let Ok(folder) = std::env::var("PPLAY_SHOTS") else { return };
    let path = PathBuf::from(folder).join(name);
    let _ = std::fs::write(&path, "");
    let begin = Instant::now();
    while path.exists() && begin.elapsed() < Duration::from_secs(5) { std::thread::sleep(Duration::from_millis(20)) }
}

