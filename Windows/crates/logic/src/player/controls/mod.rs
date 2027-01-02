//! What the player's controls know without drawing anything: where they stand, what they say, and the sums behind them.

mod film_timeline;
mod kept_panel;
mod moment_bar;
mod panel_shell;
mod picture_panels;
mod player_button;
mod player_layout;
mod player_panels;
mod player_words;
mod shader_library;
mod subtitle_area;
mod subtitle_mover;
mod subtitle_seeker;
mod timeline_place;

pub use film_timeline::{Bubble, FilmTimeline, LoopMark, TimelineTold, over_finger};
pub use kept_panel::KeptPanel;
pub use moment_bar::MomentWords;
pub use panel_shell::{PanelShell, PulledSheet};
pub use picture_panels::{AmountLine, BetweensNote, ColoursBar, GlowBar, LinesNote, PicturePanel, ShadersPanel, SplitLine, StepLines, TrialWords};
pub use player_button::{PlayerButton, PlayerButtons};
pub use player_layout::{Covers, LayoutCard, PanelShape, PlayerLayout};
pub use player_panels::PlayerPanel;
pub use player_words::PlayerWords;
pub use shader_library::{ShaderLibrary, ShaderRow};
pub use subtitle_area::SubtitleArea;
pub use subtitle_mover::{MoverScene, SubtitleMover};
pub use subtitle_seeker::{SoughtFilm, SubtitleSeeker};
pub use timeline_place::TimelinePlace;

#[cfg(test)]
mod tests;
