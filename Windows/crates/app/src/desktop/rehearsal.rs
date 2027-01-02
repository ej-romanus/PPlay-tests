//! Plays the steps of `-do` in the app's real window, and says how smoothly it went:
//!
//! ```text
//! pplay -demo http://127.0.0.1:7777 -show home -do "wait 5; measure rows; roll -4000 3; roll 4000 3; measured; shot home; close"
//! ```
//!
//! Besides the steps of `demo_pictures.rs`, whose `shot` takes the screen here (into the folder after `-shots`):
//!
//! | | |
//! |---|---|
//! | `roll -4000 3` | two fingers move the page by so many points, in so many seconds |
//! | `measure name`, `measured` | how long pictures took between these two, and how far apart they were |
//! | `fill`, `unfill` | the window takes the whole screen, and gives it back |
//! | `close` | ends the app |

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use pplay_ui::host::Host;
use pplay_window::{App, Event, WheelPhase, Window, Zone, accesskit::TreeUpdate};

use super::steps::{Hand, size_of};
use crate::prelude::*;

pub(super) struct Rehearsal {
    host: Host,
    steps: VecDeque<String>,
    hand: Hand,
    /// Nothing more is done before.
    rests: Option<Instant>,
    roll: Option<Roll>,
    measured: Option<Measured>,
    has_drawn: bool,
}

struct Roll { begun: Instant, by: f64, done: f64, time: f64 }

#[derive(Default)]
struct Measured { name: String, /// When each picture was begun, and how long it took until it was handed over.
    pictures: Vec<(Instant, Duration)> }

impl Rehearsal {
    pub fn new(host: Host, window: &Window, steps: &str) -> Rehearsal {
        let size = window.size();
        let steps = steps.split(';').map(|step| step.trim().to_owned()).filter(|step| !step.is_empty()).collect();
        Rehearsal { host, steps, hand: Hand { at: point(size.w / 2.0, size.h / 2.0) }, rests: None, roll: None, measured: None, has_drawn: false }
    }

    /// Does what is due.
    fn go_on(&mut self, window: &Window) {
        if let Some(roll) = &mut self.roll {
            let part = (roll.begun.elapsed().as_secs_f64() / roll.time).min(1.0);
            let (by, is_over) = (roll.by * part - roll.done, part >= 1.0);
            roll.done += by;
            let event = |dy: f64, phase| Event::Wheel { at: self.hand.at, dx: 0.0, dy, phase, mods: Mods::default() };
            self.host.event(window, event(by, WheelPhase::Moved));
            if !is_over { return window.ask_for_frame() }
            self.host.event(window, event(0.0, WheelPhase::Ended));
            self.roll = None;
        }
        while self.rests.is_none_or(|until| Instant::now() >= until) {
            self.rests = None;
            let Some(step) = self.steps.pop_front() else { return };
            if let Err(problem) = self.take(&step, window) { println!("“{step}”: {problem}") }
            if self.roll.is_some() { return window.ask_for_frame() }
        }
    }

    fn take(&mut self, step: &str, window: &Window) -> Result<(), String> {
        let (what, with) = step.split_once(' ').unwrap_or((step, ""));
        let with = with.trim();
        let number = |text: &str| text.trim().parse::<f64>().map_err(|_| "this needs a number".to_owned());
        match what {
            "wait" => self.rest(number(with)?, window),
            "roll" => {
                let (by, time) = with.split_once(' ').ok_or("as -4000 3")?;
                self.roll = Some(Roll { begun: Instant::now(), by: number(by)?, done: 0.0, time: number(time)?.max(0.01) });
                self.host.event(window, Event::Wheel { at: self.hand.at, dx: 0.0, dy: 0.0, phase: WheelPhase::Began, mods: Mods::default() });
            }
            "measure" => self.measured = Some(Measured { name: with.into(), ..Measured::default() }),
            "measured" => if let Some(measured) = self.measured.take() { println!("{}", measured.told(window.display().hertz)) },
            "shot" => take_screen(with, window.place().rect, window.is_maximized() || window.fills_screen())?,
            "size" => {
                let (to, scale, now) = (size_of(with).ok_or("as 1280x800")?, window.scale(), window.place().rect);
                window.move_to(rect(now.x, now.y, to.w * scale, to.h * scale));
                self.rest(0.2, window)
            }
            "fill" | "unfill" => { window.fill_screen(what == "fill"); self.rest(0.5, window) }
            "close" => pplay_window::quit(),
            _ => {
                let tree = self.host.tree().clone();
                for event in self.hand.events(what, with, |name| tree.borrow().find(name))? { self.host.event(window, event); }
                self.rest(0.05, window)
            }
        }
        Ok(())
    }

    fn rest(&mut self, seconds: f64, window: &Window) {
        let time = Duration::from_secs_f64(seconds.max(0.0));
        self.rests = Some(Instant::now() + time);
        let window = window.clone();
        spawn(async move { pplay_base::sleep(time + Duration::from_millis(1)).await; window.ask_for_frame() });
    }
}

impl Measured {
    fn told(&self, hertz: f64) -> String {
        fn place(of: &mut [f64], part: f64) -> f64 { if of.is_empty() { return 0.0 } of.sort_by(f64::total_cmp); of[((of.len() - 1) as f64 * part).round() as usize] }
        let mut costs: Vec<f64> = self.pictures.iter().map(|picture| picture.1.as_secs_f64() * 1000.0).collect();
        let mut gaps: Vec<f64> = self.pictures.windows(2).map(|two| (two[1].0 - two[0].0).as_secs_f64() * 1000.0).collect();
        // Longer ones are pauses in which nothing moved.
        let late = gaps.iter().filter(|gap| (1500.0 / hertz.max(1.0)..100.0).contains(*gap)).count();
        format!(
            "{}: {} pictures at {hertz:.0} a second; work in ms: middle {:.2}, slowest tenth {:.2}, slowest hundredth {:.2}, worst {:.2}; between them: middle {:.2}, slowest hundredth {:.2}, worst {:.2}; {late} came late",
            self.name, self.pictures.len(), place(&mut costs, 0.5), place(&mut costs, 0.9), place(&mut costs, 0.99), place(&mut costs, 1.0), place(&mut gaps, 0.5), place(&mut gaps, 0.99), place(&mut gaps, 1.0),
        )
    }
}

impl App for Rehearsal {
    fn event(&mut self, window: &Window, event: Event) -> bool { self.host.event(window, event) }
    fn frame(&mut self, window: &Window) {
        self.go_on(window);
        let start = Instant::now();
        self.host.frame(window);
        if !std::mem::replace(&mut self.has_drawn, true) {
            above_others(window);
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
            println!("first picture at {}, which took {:.1} ms; the window has {:?} points at {} on {:?}", now.as_millis(), start.elapsed().as_secs_f64() * 1000.0, window.size(), window.scale(), window.display());
        }
        if let Some(measured) = &mut self.measured { measured.pictures.push((start, start.elapsed())) }
    }
    fn zone(&self, at: Point) -> Zone { self.host.zone(at) }
    fn tree(&mut self, window: &Window) -> Option<TreeUpdate> { App::tree(&mut self.host, window) }
}

/// Nothing else on the screen lies over it, such as the window that started it.
#[cfg(windows)]
fn above_others(window: &Window) {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos}};
    // SAFETY: the window is open.
    if let Err(problem) = unsafe { SetWindowPos(HWND(window.handle() as *mut _), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) } { println!("it stays behind others: {problem}") }
    window.bring_to_front();
}
#[cfg(not(windows))]
fn above_others(_: &Window) {}

/// The window as whoever sits before it sees it, and nothing else that is on the screen.
fn take_screen(name: &str, area: Rect, is_all: bool) -> Result<(), String> {
    let folder = Settings::text("shots").map_or_else(std::env::temp_dir, PathBuf::from);
    std::fs::create_dir_all(&folder).map_err(|problem| problem.to_string())?;
    let file = folder.join(format!("{name}.png"));
    let script = folder.join("screen.ps1");
    std::fs::write(&script, include_str!("../../../../scripts/screen.ps1")).map_err(|problem| problem.to_string())?;
    let mut asks = std::process::Command::new("powershell");
    asks.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script).arg(&file);
    if !is_all { asks.args([area.x, area.y, area.w, area.h].map(|one| (one.round() as i64).to_string())); }
    let done = asks.output().map_err(|problem| problem.to_string())?;
    println!("{} {}", file.display(), String::from_utf8_lossy(&done.stdout).trim());
    Ok(())
}
