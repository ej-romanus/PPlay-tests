//! The buttons of the player, and which of them the viewer wants.

use pplay_base::{Settings, kept_enum, tr};
use rustc_hash::FxHashSet;

kept_enum!(
    /// A button that the viewer can put on the player or take off it. Whatever isn't there is in More.
    pub enum PlayerButton {
        // In the row below the timeline, in this order.
        Speed = "speed",
        Lock = "lock",
        Episodes = "episodes",
        Tracks = "tracks",
        Picture = "picture",
        Chapters = "chapters",
        Moment = "moment",
        Sleep = "sleep",
        Sources = "sources",
        Next = "next",
        // At the top.
        Airplay = "airplay",
        Window = "window",
        Fill = "fill",
        Turn = "turn",
    }
);

impl PlayerButton {
    pub fn name(self) -> String {
        match self {
            PlayerButton::Speed => tr!("Speed"),
            PlayerButton::Tracks => tr!("Audio & subtitles"),
            PlayerButton::Picture => tr!("Picture"),
            PlayerButton::Chapters => tr!("Chapters"),
            PlayerButton::Moment => tr!("Repeat"),
            PlayerButton::Sleep => tr!("Sleep timer"),
            PlayerButton::Sources => tr!("Sources"),
            PlayerButton::Lock => tr!("Lock"),
            PlayerButton::Episodes => tr!("Episodes"),
            PlayerButton::Next => tr!("Next episode"),
            PlayerButton::Airplay => "AirPlay".to_owned(),
            PlayerButton::Window => tr!("Picture in Picture"),
            PlayerButton::Fill => tr!("Fill the screen"),
            PlayerButton::Turn => tr!("Turn the picture"),
        }
    }

    /// The name of its icon.
    pub fn icon(self) -> &'static str {
        match self {
            PlayerButton::Speed => "speed",
            PlayerButton::Tracks => "subs",
            PlayerButton::Picture => "picture",
            PlayerButton::Chapters => "chapters",
            PlayerButton::Moment => "repeat",
            PlayerButton::Sleep => "moon",
            PlayerButton::Sources => "film",
            PlayerButton::Lock => "lock",
            PlayerButton::Episodes => "list",
            PlayerButton::Next => "next",
            PlayerButton::Airplay => "airplay",
            PlayerButton::Window => "pip",
            PlayerButton::Fill => "fill",
            PlayerButton::Turn => "turn",
        }
    }

    /// Where there is little room.
    pub fn short_name(self) -> String {
        match self {
            PlayerButton::Tracks => tr!("Audio & subs"),
            PlayerButton::Next => tr!("Next"),
            PlayerButton::Sleep => tr!("Sleep"),
            _ => self.name(),
        }
    }

    /// What holding it does, or `None` for nothing.
    pub fn held(self) -> Option<String> {
        Some(match self {
            PlayerButton::Speed => tr!("Normal speed and back"),
            PlayerButton::Tracks => tr!("Subtitles on or off"),
            PlayerButton::Picture => tr!("See the original"),
            PlayerButton::Chapters => tr!("Next chapter"),
            PlayerButton::Moment => tr!("Start or end the part"),
            PlayerButton::Sleep => tr!("30 minutes, or off"),
            _ => return None,
        })
    }

    pub const TOP: [PlayerButton; 4] = [PlayerButton::Airplay, PlayerButton::Window, PlayerButton::Fill, PlayerButton::Turn];
    pub fn row() -> impl Iterator<Item = PlayerButton> { PlayerButton::ALL.iter().copied().filter(|button| !PlayerButton::TOP.contains(button)) }

    /// What this device can do anything with. The window has a button for the whole screen, and nobody touches it by accident.
    pub fn all() -> impl Iterator<Item = PlayerButton> {
        PlayerButton::ALL.iter().copied().filter(|button| ![PlayerButton::Lock, PlayerButton::Fill, PlayerButton::Airplay].contains(button))
    }
}

/// Which of them the viewer wants to see.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerButtons { shown: FxHashSet<PlayerButton> }

const USUAL: [PlayerButton; 10] = [
    PlayerButton::Speed, PlayerButton::Lock, PlayerButton::Episodes, PlayerButton::Tracks, PlayerButton::Picture, PlayerButton::Chapters, PlayerButton::Next,
    PlayerButton::Airplay, PlayerButton::Window, PlayerButton::Fill,
];

/// These give way first where there isn't room for all.
const WEAKEST: [PlayerButton; 7] = [
    PlayerButton::Sources, PlayerButton::Sleep, PlayerButton::Moment, PlayerButton::Chapters, PlayerButton::Lock, PlayerButton::Picture, PlayerButton::Speed,
];

impl PlayerButtons {
    pub const KEY: &'static str = "PlayerButtons";

    /// - `kept`: as it is on the device, or nothing for the usual ones.
    pub fn new(kept: &str) -> PlayerButtons {
        if kept.is_empty() { return PlayerButtons { shown: USUAL.into_iter().collect() } }
        // Sound and subtitles had a button each once.
        let button = |raw: &str| if ["sound", "subtitles"].contains(&raw) { Some(PlayerButton::Tracks) } else { PlayerButton::from_raw(raw) };
        PlayerButtons { shown: kept.split(',').filter_map(button).collect() }
    }

    pub fn saved() -> PlayerButtons { PlayerButtons::new(&Settings::text(PlayerButtons::KEY).unwrap_or_default()) }
    pub fn save(&self) { Settings::set(PlayerButtons::KEY, self.kept()) }

    pub fn shown(&self) -> &FxHashSet<PlayerButton> { &self.shown }

    pub fn kept(&self) -> String {
        // Without any it still has to be more than nothing, or the usual ones would come back.
        if self.shown.len() == USUAL.len() && USUAL.iter().all(|button| self.shown.contains(button)) { return String::new() }
        "own,".to_owned() + &PlayerButton::ALL.iter().filter(|button| self.shown.contains(button)).map(PlayerButton::raw).collect::<Vec<_>>().join(",")
    }

    pub fn set(&mut self, button: PlayerButton, on: bool) { if on { self.shown.insert(button); } else { self.shown.remove(&button); } }

    /// - `possible`: what this film has any use for.
    /// - `most`: how many there is room for.
    pub fn row(&self, possible: &FxHashSet<PlayerButton>, most: usize) -> Vec<PlayerButton> {
        let mut row: Vec<PlayerButton> = PlayerButton::row().filter(|button| self.shown.contains(button) && possible.contains(button)).collect();
        for weak in WEAKEST { if row.len() > most { row.retain(|button| *button != weak) } }
        row.truncate(most);
        row
    }
}

impl Default for PlayerButtons { fn default() -> PlayerButtons { PlayerButtons::new("") } }

#[cfg(test)]
mod tests {
    use super::PlayerButton::*;
    use super::*;

    fn set(buttons: &[PlayerButton]) -> FxHashSet<PlayerButton> { buttons.iter().copied().collect() }

    #[test]
    fn the_usual_ones_are_not_kept() {
        let mut buttons = PlayerButtons::default();
        assert!(buttons.kept().is_empty());
        buttons.set(Sleep, true);
        assert_eq!(PlayerButtons::new(&buttons.kept()), buttons);
        buttons.set(Sleep, false);
        assert!(buttons.kept().is_empty());
    }

    #[test]
    fn none_at_all_stays_none() {
        let mut buttons = PlayerButtons::default();
        for button in PlayerButton::ALL { buttons.set(*button, false) }
        assert!(PlayerButtons::new(&buttons.kept()).shown().is_empty());
    }

    #[test]
    fn the_less_needed_give_way() {
        let (all, usual) = (set(PlayerButton::ALL), PlayerButtons::default());
        assert_eq!(usual.row(&all, 11), [Speed, Lock, Episodes, Tracks, Picture, Chapters, Next]);
        assert_eq!(usual.row(&all, 6), [Speed, Lock, Episodes, Tracks, Picture, Next]);
        assert_eq!(usual.row(&set(&[Tracks, Fill]), 6), [Tracks]);
    }

    /// They had one button each before.
    #[test]
    fn sound_and_subtitles_became_one() {
        assert_eq!(*PlayerButtons::new("own,speed,sound").shown(), set(&[Speed, Tracks]));
        assert_eq!(*PlayerButtons::new("own,sound,subtitles,next").shown(), set(&[Tracks, Next]));
        assert_eq!(*PlayerButtons::new("own,speed").shown(), set(&[Speed]));
    }

    #[test]
    fn every_button_has_one_place() { assert_eq!(PlayerButton::row().count() + PlayerButton::TOP.len(), PlayerButton::ALL.len()) }
}
