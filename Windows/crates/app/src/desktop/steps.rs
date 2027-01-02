//! What the steps of `-do` come to, for pictures without a window and for the rehearsal in one. The list of them is in `demo_pictures.rs`.

use pplay_window::{Button, Event, Pointer, WheelPhase};

use crate::prelude::*;

/// Where the last one was. A wheel turns there.
pub(super) struct Hand { pub at: Point }

impl Hand {
    /// What a step such as `click Night` or `key ctrl+f` sends to the window.
    /// - `find`: where something with this name or these words is.
    pub fn events(&mut self, what: &str, with: &str, find: impl Fn(&str) -> Option<Rect>) -> Result<Vec<Event>, String> {
        let number = || with.parse::<f64>().map_err(|_| "this needs a number".to_owned());
        let mods = Mods::default();
        let pressed = |at: Point, button: Button| vec![
            Event::Move { at, pointer: Pointer::Mouse, mods }, Event::Press { at, button, clicks: 1, pointer: Pointer::Mouse, mods },
            Event::Release { at, button, pointer: Pointer::Mouse, mods },
        ];
        Ok(match what {
            "click" | "right" | "hover" => {
                self.at = place(with, find)?;
                match what { "click" => pressed(self.at, Button::Left), "right" => pressed(self.at, Button::Right), _ => vec![Event::Move { at: self.at, pointer: Pointer::Mouse, mods }] }
            }
            "wheel" => vec![Event::Wheel { at: self.at, dx: 0.0, dy: number()?, phase: WheelPhase::Notch, mods }],
            "across" => vec![Event::Wheel { at: self.at, dx: number()?, dy: 0.0, phase: WheelPhase::Notch, mods }],
            "type" => vec![Event::Text(with.into())],
            "key" => {
                let (mut mods, mut key) = (mods, with);
                while let Some((name, rest)) = key.split_once('+').filter(|(_, rest)| !rest.is_empty()) {
                    match name { "ctrl" => mods.ctrl = true, "shift" => mods.shift = true, "alt" => mods.alt = true, _ => return Err("only ctrl, shift and alt".into()) }
                    key = rest;
                }
                let key = named(key).ok_or("there is no such key")?;
                vec![Event::KeyDown { key: key.clone(), repeats: false, mods }, Event::KeyUp { key, mods }]
            }
            _ => return Err("nobody knows how to do this".into()),
        })
    }
}

pub(super) fn size_of(text: &str) -> Option<Size> { let (w, h) = text.split_once('x')?; Some(size(w.trim().parse().ok()?, h.trim().parse().ok()?)) }

fn place(name: &str, find: impl Fn(&str) -> Option<Rect>) -> Result<Point, String> {
    if let Some((x, y)) = name.split_once(',') && let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse()) { return Ok(point(x, y)) }
    find(name).map(|area| area.mid()).ok_or_else(|| "it isn't there".into())
}

fn named(key: &str) -> Option<Key> {
    Some(match key {
        "Enter" => Key::Enter, "Escape" => Key::Escape, "Tab" => Key::Tab, "Space" => Key::Space, "Backspace" => Key::Backspace, "Delete" => Key::Delete,
        "Left" => Key::Left, "Right" => Key::Right, "Up" => Key::Up, "Down" => Key::Down, "Home" => Key::Home, "End" => Key::End, "PageUp" => Key::PageUp, "PageDown" => Key::PageDown,
        _ => { let mut letters = key.chars(); let first = letters.next()?; if letters.next().is_some() { return None } Key::Char(first) }
    })
}
