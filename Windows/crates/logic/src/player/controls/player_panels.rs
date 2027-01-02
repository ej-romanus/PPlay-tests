//! The panels of the player, and which of them subtitles can stand beside.

use super::{PanelShape, PlayerLayout};
use crate::player::PlayerButton;
use pplay_base::{kept_enum, tr};

kept_enum!(
    pub enum PlayerPanel {
        Speed = "speed",
        Tracks = "tracks",
        Sound = "sound",
        FindSubtitles = "findSubtitles",
        SecondSubtitles = "secondSubtitles",
        Timing = "timing",
        MoveSubtitles = "moveSubtitles",
        Letters = "letters",
        Episodes = "episodes",
        More = "more",
        Sleep = "sleep",
        Picture = "picture",
        MorePicture = "morePicture",
        Colours = "colours",
        Glow = "glow",
        Shaders = "shaders",
        Trial = "trial",
        Steps = "steps",
        Kept = "kept",
        Chapters = "chapters",
        Moment = "moment",
        UpNext = "upNext",
        AddFilms = "addFilms",
        Buttons = "buttons",
    }
);

impl PlayerPanel {
    /// A low bar above the lower edge. The others are a card at the side or a sheet from below, see `PlayerLayout::panel`, and `Tracks` has a sheet of its own.
    pub fn is_bar(self) -> bool {
        use PlayerPanel::*;
        matches!(self, Speed | Timing | MoveSubtitles | Sleep | Colours | Glow | Trial | Moment)
    }

    /// The film moves up in an upright window, so that it stands above the sheet.
    pub fn lifts(self, layout: &PlayerLayout) -> bool { layout.is_tall() && !self.is_bar() }

    /// Subtitles would stand behind its words. They go above the low ones.
    pub fn covers_subtitles(self, layout: &PlayerLayout) -> bool {
        use PlayerPanel::*;
        match self {
            Speed | Timing | MoveSubtitles | Trial => false,
            // On an upright iPhone there is no room above them, only the picture.
            Moment | Colours | Glow => layout.is_compact(),
            Tracks => !layout.tracks_leave_subtitles(),
            _ => true,
        }
    }

    /// `None` for a button that does something at once.
    pub fn of(button: PlayerButton) -> Option<PlayerPanel> {
        match button {
            PlayerButton::Speed => Some(PlayerPanel::Speed),
            PlayerButton::Tracks => Some(PlayerPanel::Tracks),
            PlayerButton::Picture => Some(PlayerPanel::Picture),
            PlayerButton::Chapters => Some(PlayerPanel::Chapters),
            PlayerButton::Moment => Some(PlayerPanel::Moment),
            PlayerButton::Sleep => Some(PlayerPanel::Sleep),
            PlayerButton::Episodes => Some(PlayerPanel::Episodes),
            PlayerButton::Sources | PlayerButton::Lock | PlayerButton::Next | PlayerButton::Airplay | PlayerButton::Window | PlayerButton::Fill | PlayerButton::Turn => None,
        }
    }

    /// Each comes from the edge that it stands on, from so far to the right and below.
    pub fn way(self, layout: &PlayerLayout) -> (f64, f64) {
        if self.is_bar() { return (0.0, 14.0) }
        if self == PlayerPanel::Tracks || layout.panel() == PanelShape::Sheet { (0.0, 60.0) } else { (24.0, 0.0) }
    }

    /// Below the panels whose choices are kept for the title.
    pub fn kept(is_series: bool) -> String { if is_series { tr!("What you pick is kept for this series.") } else { tr!("What you pick is kept for this film.") } }
}
