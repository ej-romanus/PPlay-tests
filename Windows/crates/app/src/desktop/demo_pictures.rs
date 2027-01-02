//! Pictures of the app's pages without a window, a graphics card or Windows:
//!
//! ```text
//! pplay -shot <folder> -demo http://127.0.0.1:7777 -demoReset YES -show search -do "wait 3; shot one; click Night; wait 1; shot two"
//! ```
//!
//! What `-show` and the other arguments of the Swift app's `Showcase` do is in `shell/showcase.rs`. `-size 1280x800` is the window, `-scale 2` its
//! pixels for each point. `-do` has what happens, one after the other. Without it there is one picture after five seconds.
//!
//! | | |
//! |---|---|
//! | `wait 2.5` | seconds that go by |
//! | `shot name` | saves `name.png` |
//! | `click Words`, `right Words`, `hover Words` | on what is called so, or has these words, or at `120,300` |
//! | `wheel -400`, `across -400` | turns the wheel over the middle of the window, or over what was last hovered |
//! | `type words`, `key Escape`, `key ctrl+f` | the keyboard |
//! | `size 1600x900` | the window gets another size |
//!
//! Without `-shot` the same happens in the app's real window, see `rehearsal.rs`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pplay_draw::Renderer;
use pplay_soft::Soft;
use pplay_ui::stage::Stage as Window;
use pplay_window::Event;

use super::steps::{Hand, size_of};
use crate::prelude::*;
use crate::shell::StartView;

pub(super) fn asked_pictures(arguments: &[String]) -> Option<PathBuf> { arguments.iter().position(|one| one == "-shot").and_then(|at| arguments.get(at + 1)).map(PathBuf::from) }

/// Opens the app in a window that is only a picture, and does what the arguments say in real time.
pub(super) fn take_pictures(folder: &Path) {
    if let Err(problem) = std::fs::create_dir_all(folder) { return eprintln!("{}: {problem}", folder.display()) }
    super::prepare();
    Core::shared().start();
    let window = Settings::text("size").as_deref().and_then(size_of).unwrap_or(MainWindow::USUAL);
    let scale = Settings::float("scale").unwrap_or(1.0);
    let mut room = Room { window: Window::scaled(window, scale, |_| StartView.el()), scale, hand: Hand { at: point(window.w / 2.0, window.h / 2.0) }, folder };
    let steps = Settings::text("do").unwrap_or_else(|| format!("wait 5; shot {}", Settings::text("show").unwrap_or_else(|| "home".into()).replace('/', "-")));
    for step in steps.split(';').map(str::trim).filter(|step| !step.is_empty()) {
        if let Err(problem) = room.take(step) { eprintln!("“{step}”: {problem}") }
    }
}

struct Room<'a> { window: Window, scale: f64, hand: Hand, folder: &'a Path }

impl Room<'_> {
    fn take(&mut self, step: &str) -> Result<(), String> {
        let (what, with) = step.split_once(' ').unwrap_or((step, ""));
        let with = with.trim();
        match what {
            "wait" => self.wait(with.parse().map_err(|_| "this needs a number".to_owned())?),
            "shot" => {
                let mut soft = Soft::new();
                soft.draw(&self.window.scene);
                let file = self.folder.join(format!("{with}.png"));
                soft.save(&file).map_err(|problem| problem.to_string())?;
                println!("{}", file.display());
            }
            "size" => { let to = size_of(with).ok_or("as 1280x800")?; self.window.send(Event::Resized { size: to, scale: self.scale }); }
            _ => for event in self.hand.events(what, with, |name| self.window.find(name))? { self.window.send(event); }
        }
        self.wait(0.03);
        Ok(())
    }

    fn wait(&mut self, time: f64) {
        let start = Instant::now();
        while start.elapsed().as_secs_f64() < time { std::thread::sleep(Duration::from_millis(6)); self.window.draw(); }
    }
}
