//! How a film is shown and heard: what the viewer can choose, and the rules by which the rest is chosen for them. What draws and plays is the engine's.

mod anime_lines_slider;
mod black_bars;
mod film_effects;
mod hdr_recipe;
mod late_pictures;
mod letter_lines;
mod light_check;
mod needs;
mod own_fonts;
mod picture_display;
mod picture_look;
mod picture_plan;
mod shader_trial;
mod shaders;
mod sound_look;
mod subtitle_block;
mod subtitle_look;
mod subtitle_sample;

pub use anime_lines_slider::AnimeLinesSlider;
pub use black_bars::{BarsJudge, BarsWatch, BlackBars, Dots};
pub use film_effects::{AfterFault, Away, DrawingFault, FilmEffects, OwnOnly, PictureLoad, SecondEnd, Wish, state_of};
pub use hdr_recipe::{HDRRecipe, RecipeKind};
pub use late_pictures::LatePictures;
pub use letter_lines::{LetterColour, LetterLines, LetterStep, LetterSwitch};
pub use light_check::LightCheck;
pub use needs::{KnownTitle, PictureEngine, ShaderProblem, Surroundings, use_engine};
pub(crate) use needs::engine;
pub use own_fonts::{FontProblem, OwnFonts};
pub use picture_display::{FilmWish, PictureDisplay};
pub use picture_look::{
    AnimeLines, DolbyMode, DrawnColours, FilmGrain, FilmRoom, HDRGlow, HDRLift, HDRMode, PictureColours, PictureLook, PicturePreset, PictureSettings, PictureShape, Slider,
};
pub use picture_plan::{Bands, Chroma, Display, Kind, Luma, PicturePlan, PictureState, PictureSteps, Source, Wants};
pub use shader_trial::{ShaderTrial, ShaderTrialRun, TrialFilm, TrialSecond, TrialState, TrialStep};
pub use shaders::{Group, Problem, ShaderSet, Shaders, Weight};
pub use sound_look::{DrawnSound, SoundConnection, SoundLook, SoundOutput, SoundSettings, SoundSwitch};
pub use subtitle_block::{Breaking, SubtitleBlock, SubtitleSpot, SubtitleSpread, SubtitleWords};
pub use subtitle_look::{Letters, MPVSubtitleStyle, OwnLetters, StyledSubtitles, SubtitleLook, SubtitlePlace, SubtitleSettings, SubtitleStyle};
pub use subtitle_sample::{SampleEdge, SampleRing, SampleShadow, SubtitleSample, colour, digits};

#[cfg(test)]
mod tests;
