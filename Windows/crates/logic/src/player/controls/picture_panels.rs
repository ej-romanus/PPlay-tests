//! What the panels about the picture show and do: which of their lines are there, what they say, and what a choice makes of the look.

use super::{PanelShape, PlayerLayout};
use crate::player::look::{
    Chroma, HDRGlow, HDRLift, Luma, PictureColours, PictureLoad, PictureLook, PicturePreset, PictureSettings, PictureState, PictureSteps, ShaderSet, Shaders, Slider, TrialState, engine,
};
use pplay_base::tr;
use std::ops::RangeInclusive;

/// What is done to the picture. All but smoother motion and what counts for all anime is kept for the film or series.
pub struct PicturePanel;

impl PicturePanel {
    /// How often its words look again.
    pub const LOOKS: f64 = 1.0;

    /// Those of the second panel. The viewer's shaders have a line of their own there.
    /// - `few`: those of the first.
    pub fn more(few: &[PicturePreset]) -> impl Iterator<Item = PicturePreset> {
        PicturePreset::ALL.iter().copied().filter(|preset| *preset != PicturePreset::Own && !few.contains(preset))
    }
    /// Below a preset's name.
    pub fn about(preset: PicturePreset, look: &PictureLook, is_anime: bool) -> String {
        (preset == PicturePreset::Own).then(|| Shaders::title(&look.own_shaders().unwrap_or_default(), is_anime)).flatten().unwrap_or_else(|| preset.about())
    }

    /// Beside "My shaders".
    pub fn own_value(look: &PictureLook, is_anime: bool) -> String {
        if look.preset.unwrap_or_else(PictureSettings::preset) != PicturePreset::Own { return String::new() }
        Shaders::title(&look.own_shaders().unwrap_or_default(), is_anime).unwrap_or_else(|| tr!("None"))
    }
    /// Beside a line that opens more.
    pub fn changed(is_plain: bool) -> String { if is_plain { String::new() } else { tr!("Changed") } }

    /// Below "Show in HDR".
    pub fn about_lift(lift: HDRLift, uses_apple: bool) -> Option<String> {
        (lift != HDRLift::Off).then(|| if uses_apple { lift.about() } else { tr!("Only Apple’s player can do this, and mpv plays this film.") })
    }
    /// The button that makes this film's choice that of every film, where it is another one.
    pub fn lift_for_all(look: &PictureLook) -> Option<String> {
        let own = look.lift.filter(|own| *own != PictureSettings::lift())?;
        Some(if own == HDRLift::Off { tr!("Off for every film") } else { tr!("HDR for every film") })
    }

    /// Below the words about the picture: how much work it is, once something is done to it.
    pub fn load_words(load: Option<&PictureLoad>, uses_apple: bool, now: &PictureState, is_anime: bool) -> Option<String> {
        load.filter(|load| load.milliseconds > 0.0 && uses_apple && now.short(is_anime).is_some()).map(PictureLoad::words)
    }
    /// The button below that, and the words before it: `Some(true)` for "Keep it on anyway", and `Some(false)` for "Ease off again".
    pub fn easing(state: &PictureState, is_anime: bool) -> Option<bool> {
        if PictureSettings::eases_off() { state.eased_off().then_some(true) } else { state.short(is_anime).map(|_| false) }
    }
}

/// Says below the slider for lines when its network isn't what draws them. A network takes a moment to load, also after each step of the slider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinesNote { without: u32 }

impl LinesNote {
    /// Once a second. Whether to say it.
    pub fn look(&mut self, state: &PictureState, load: Option<&PictureLoad>) -> bool {
        let is_without = *state == PictureState::TooMuch || load.is_some_and(|load| !load.uses_neural_engine);
        self.without = if is_without { self.without + 1 } else { 0 };
        self.without > 5
    }
    pub fn words() -> String { tr!("Something simpler draws the lines right now, because the neural engine isn’t ready or can’t keep up.") }
}

/// Below "Smoother motion" once its pictures in between give way.
pub struct BetweensNote;
impl BetweensNote { pub fn words(leaves_out: bool) -> Option<String> { (PictureSettings::smooths_motion() && leaves_out).then(|| tr!("Left out, too much for this device")) } }

/// The single steps behind the presets, in the player and in Settings. They hold for every film.
pub struct StepLines;

impl StepLines {
    /// Without what this device doesn't have, and with `None` for the preset's own.
    pub fn lumas() -> Vec<Option<Luma>> {
        let has = |luma: &Luma| match luma {
            Luma::Apple => engine().can("Apple upscaler", 640, 360, 8),
            Luma::MetalFX => engine().can("MetalFX upscaler", 640, 360, 8),
            Luma::Model => engine().can("Neural model", 640, 360, 8),
            _ => true,
        };
        std::iter::once(None).chain(Luma::ALL.iter().copied().filter(has).map(Some)).collect()
    }
    pub fn luma_name(luma: Option<Luma>) -> String { luma.map_or_else(by_the_preset, Luma::name) }
    pub fn chromas() -> Vec<Option<Chroma>> { std::iter::once(None).chain(Chroma::ALL.iter().copied().map(Some)).collect() }
    pub fn chroma_name(chroma: Option<Chroma>) -> String { chroma.map_or_else(by_the_preset, Chroma::name) }

    pub const BANDS: [Option<i64>; 5] = [None, Some(0), Some(1), Some(2), Some(3)];
    pub fn bands_name(bands: Option<i64>) -> String {
        match bands {
            None => by_the_preset(),
            Some(0) => tr!("Left alone"),
            Some(1) => tr!("Smoothed a little"),
            Some(2) => tr!("Smoothed"),
            Some(_) => tr!("Smoothed a lot"),
        }
    }
    pub const TEXTURES: [Option<bool>; 3] = [None, Some(true), Some(false)];
    pub fn texture_name(keeps: Option<bool>) -> String { match keeps { None => by_the_preset(), Some(true) => tr!("Keep texture"), Some(false) => tr!("Plain") } }

    pub fn change(change: impl FnOnce(&mut PictureSteps)) -> PictureSteps {
        let mut steps = PictureSettings::steps();
        change(&mut steps);
        PictureSettings::set_steps(steps);
        steps
    }
}

fn by_the_preset() -> String { tr!("By the preset") }

/// The colours, over the film.
pub struct ColoursBar;

impl ColoursBar {
    pub fn columns(layout: &PlayerLayout) -> usize { if layout.is_compact() { 1 } else { 2 } }
    /// `None` where nothing changes.
    pub fn changed(look: &PictureLook, slider: &Slider<PictureColours>, value: i64) -> Option<PictureLook> {
        let mut next = look.clone();
        (slider.set)(&mut next.colours, value);
        (next.colours != look.colours).then_some(next)
    }
}

/// How far an ordinary film goes in HDR, over the film.
pub struct GlowBar;

impl GlowBar {
    /// Natural and Strong only touch lights, so there is nothing else to make brighter.
    pub fn sliders(lift: HDRLift) -> Vec<Slider<HDRGlow>> {
        let lights = |slider: &Slider<HDRGlow>| {
            let mut one = HDRGlow::default();
            (slider.set)(&mut one, 1);
            one.highlights == 1
        };
        HDRGlow::sliders().into_iter().filter(|slider| lift == HDRLift::Release || lights(slider)).collect()
    }
    pub fn columns(layout: &PlayerLayout, sliders: usize) -> usize { if layout.is_compact() || sliders < 2 { 1 } else { 2 } }
    /// What the film keeps of it. Nothing where it is as in Settings.
    pub fn kept(glow: HDRGlow) -> Option<HDRGlow> { (glow != PictureSettings::glow()).then_some(glow) }
}

/// A slider with its name and its value, and 0 in the middle.
pub struct AmountLine;

impl AmountLine {
    pub fn place(value: i64, range: &RangeInclusive<i64>) -> f64 { value.clamp(*range.start(), *range.end()) as f64 }
    /// The middle is easy to find again.
    pub fn value(place: f64) -> i64 { let whole = place.round() as i64; if whole.abs() < 2 { 0 } else { whole } }
    pub fn words(value: i64) -> String { if value > 0 { format!("+{value}") } else if value < 0 { format!("−{}", -value) } else { "0".to_owned() } }
}

/// The shaders for this film or series.
pub struct ShadersPanel;

impl ShadersPanel {
    /// The look with these shaders picked.
    pub fn pick(look: &PictureLook, files: Vec<String>) -> PictureLook {
        let mut look = look.clone();
        look.preset = if files.is_empty() && look.preset == Some(PicturePreset::Own) { None } else { Some(PicturePreset::Own) };
        let is_usual = files.is_empty() && look.preset.is_none() && PictureSettings::preset() != PicturePreset::Own;
        look.shaders = if is_usual { None } else { Some(files) };
        look
    }
    /// "Use for every film" would change something.
    pub fn can_be_for_all(look: &PictureLook) -> bool { look.shaders.as_ref().is_some_and(|shaders| *shaders != PictureSettings::shaders()) }
    /// How high its list is at most. Or the search field would leave the screen over a keyboard.
    pub fn tallest_list(layout: &PlayerLayout) -> Option<f64> { (layout.panel() == PanelShape::Sheet).then(|| (layout.size.h * 0.55).max(220.0)) }
}

/// The test that shows the film with each size of Anime4K for a few seconds, and says which is the most this device keeps up with.
pub struct TrialWords;

impl TrialWords {
    /// A test for the softer lines, if the film has those.
    pub fn is_soft(look: &PictureLook) -> bool { look.own_shaders().is_some_and(|files| files.iter().any(|file| file.contains("_Soft_"))) }

    pub fn head(state: &TrialState) -> String {
        match state {
            TrialState::Testing { size, .. } => tr!("Trying %@", ShaderSet::sizes()[*size]),
            TrialState::Found(Some(size)) => tr!("%@ is the best for this device", ShaderSet::sizes()[*size]),
            TrialState::Found(None) => tr!("Better without Anime4K"),
            TrialState::Stopped(_) => tr!("Nothing was changed"),
        }
    }

    pub fn words(state: &TrialState) -> String {
        match state {
            TrialState::Testing { .. } => tr!("Each size plays for some seconds. This takes about half a minute."),
            TrialState::Found(Some(size)) if *size == ShaderSet::sizes().len() - 1 => tr!("It keeps up with all of them. This film has the largest now."),
            TrialState::Found(Some(size)) => tr!("The next size skips pictures. This film has %@ now.", ShaderSet::sizes()[*size]),
            TrialState::Found(None) => tr!("Even the smallest size is too much here. The film plays as before."),
            TrialState::Stopped(why) => why.clone(),
        }
    }
}

/// The line between the film as it was made and the film as it is shown. Its handle moves it.
pub struct SplitLine;

impl SplitLine {
    /// The middle of the words beside it, from the top. Upright, the film's subtitles are where the handle would be.
    /// - `under_labels`: what the title and its labels end at.
    pub fn words_y(layout: &PlayerLayout, under_labels: f64) -> f64 { (layout.top() + 76.0).max(under_labels + 14.0) }
    pub fn handle_y(layout: &PlayerLayout) -> f64 { layout.size.h * if layout.is_compact() { 0.79 } else { 0.6 } }
    /// - `start`: where the line was when the finger came down.
    pub fn moved(start: f64, by: f64, layout: &PlayerLayout) -> f64 { start + by / layout.size.w.max(1.0) }
    /// A step of a screen reader.
    pub const STEP: f64 = 0.1;
    pub fn now(state: &PictureState, is_anime: bool) -> String { state.short(is_anime).unwrap_or_else(|| tr!("As it is shown")) }
    pub fn value(split: f64) -> String { tr!("%@ percent", (split * 100.0) as i64) }
}
