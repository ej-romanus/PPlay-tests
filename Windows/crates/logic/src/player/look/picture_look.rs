//! How one film or series is shown, and what the Picture page of Settings keeps.

use super::needs::KnownTitle;
use super::picture_plan::{Kind, PictureSteps};
use super::{ShaderSet, Shaders};
use crate::player::Film;
use pplay_base::settings::{Kept, Value};
use pplay_base::tidy::Saved;
use pplay_base::{Setting, Settings, kept_enum, tr};
use serde::{Deserialize, Deserializer, Serialize};
use std::ops::RangeInclusive;

kept_enum!(
    /// What is done to a film's picture. All but the first and the last are filled in by what the film, the screen and the device
    /// are.
    pub enum PicturePreset {
        /// The film as it was made, only sized for the screen.
        Plain = "plain",
        /// By what kind of film it is.
        Automatic = "automatic",
        Cinema = "cinema",
        Film = "film",
        FilmRepair = "filmRepair",
        Anime = "anime",
        AnimeRepair = "animeRepair",
        Drawn = "drawn",
        Old = "old",
        Saver = "saver",
        /// The shaders that the viewer picked.
        Own = "own",
    }
);

impl PicturePreset {
    pub fn name(self) -> String {
        match self {
            PicturePreset::Plain => tr!("As it was made"),
            PicturePreset::Automatic => tr!("Automatic"),
            PicturePreset::Cinema => tr!("Cinema"),
            PicturePreset::Film => tr!("Films"),
            PicturePreset::FilmRepair => tr!("Films, poor quality"),
            PicturePreset::Anime => tr!("Anime"),
            PicturePreset::AnimeRepair => tr!("Anime, poor quality"),
            PicturePreset::Drawn => tr!("Animation"),
            PicturePreset::Old => tr!("Old films"),
            PicturePreset::Saver => tr!("Battery saver"),
            PicturePreset::Own => tr!("My shaders"),
        }
    }

    pub fn about(self) -> String {
        match self {
            PicturePreset::Plain => tr!("Only sized for the screen"),
            PicturePreset::Automatic => tr!("Fits the film, the screen and the battery"),
            PicturePreset::Cinema => tr!("Sharp sizing, nothing cleaned or smoothed"),
            PicturePreset::Film => tr!("The most detail for films and series"),
            PicturePreset::FilmRepair => tr!("Cleans off what heavy compression left"),
            PicturePreset::Anime => tr!("Sharp lines, as they were drawn"),
            PicturePreset::AnimeRepair => tr!("Restores soft, old or compressed releases"),
            PicturePreset::Drawn => tr!("Clean edges and smooth colours"),
            PicturePreset::Old => tr!("For DVDs and old broadcasts"),
            PicturePreset::Saver => tr!("The least work, only for small films"),
            PicturePreset::Own => tr!("The ones you pick, in your order"),
        }
    }

    /// The few that are offered first. The others are one step further.
    /// - `kind`: what plays. The one made for that is among them.
    /// - `chosen`: is always there, so that what is on can be seen.
    pub fn few(kind: Kind, chosen: Option<PicturePreset>) -> Vec<PicturePreset> {
        let suited = match kind { Kind::Film => PicturePreset::Film, Kind::Anime => PicturePreset::Anime, Kind::Drawn => PicturePreset::Drawn };
        let mut few = vec![PicturePreset::Plain, PicturePreset::Automatic, suited, PicturePreset::Saver];
        if let Some(chosen) = chosen.filter(|chosen| !few.contains(chosen)) { few.push(chosen) }
        few
    }

    /// Someone who says what a film is gets more done to it.
    pub fn says_what_it_is(self) -> bool { !matches!(self, PicturePreset::Plain | PicturePreset::Automatic | PicturePreset::Cinema | PicturePreset::Saver) }

    /// What a film is to whoever picks this one, or `None` where it leaves that open.
    pub fn kind(self) -> Option<Kind> {
        match self {
            PicturePreset::Cinema | PicturePreset::Film | PicturePreset::FilmRepair => Some(Kind::Film),
            PicturePreset::Anime | PicturePreset::AnimeRepair => Some(Kind::Anime),
            PicturePreset::Drawn => Some(Kind::Drawn),
            PicturePreset::Plain | PicturePreset::Automatic | PicturePreset::Old | PicturePreset::Saver | PicturePreset::Own => None,
        }
    }
}

/// One slider over a part of `T`, by its name.
pub struct Slider<T> { pub name: String, pub get: fn(&T) -> i64, pub set: fn(&mut T, i64) }

/// From -50 to 50 each, with 0 for the film's own.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PictureColours { pub brightness: i64, pub contrast: i64, pub saturation: i64, pub gamma: i64, pub hue: i64 }

/// The same for what draws, as parts of 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DrawnColours { pub brightness: f32, pub contrast: f32, pub saturation: f32, pub gamma: f32, pub hue: f32 }

impl PictureColours {
    pub const RANGE: RangeInclusive<i64> = -50..=50;

    pub fn sliders() -> [Slider<PictureColours>; 5] {
        [
            Slider { name: tr!("Brightness"), get: |all| all.brightness, set: |all, to| all.brightness = to },
            Slider { name: tr!("Contrast"), get: |all| all.contrast, set: |all, to| all.contrast = to },
            Slider { name: tr!("Colour"), get: |all| all.saturation, set: |all, to| all.saturation = to },
            Slider { name: tr!("Shadows"), get: |all| all.gamma, set: |all, to| all.gamma = to },
            Slider { name: tr!("Tint"), get: |all| all.hue, set: |all, to| all.hue = to },
        ]
    }

    pub fn are_plain(&self) -> bool { *self == PictureColours::default() }

    /// For what draws over Apple's player.
    pub fn engine(&self) -> DrawnColours {
        let part = |value: i64| value as f32 / 100.0;
        DrawnColours { brightness: part(self.brightness), contrast: part(self.contrast), saturation: part(self.saturation), gamma: part(self.gamma), hue: part(self.hue) }
    }
}

kept_enum!(
    /// How wide the picture is for its height. The names are mpv's.
    #[derive(Default)]
    pub enum PictureShape {
        #[default]
        Own = "auto",
        Wide = "16:9",
        Widest = "21:9",
        Tall = "16:10",
        Classic = "4:3",
    }
);

impl PictureShape {
    pub fn name(self) -> String { if self == PictureShape::Own { tr!("The film’s own") } else { self.raw().to_owned() } }

    pub fn ratio(self) -> Option<f64> {
        match self {
            PictureShape::Own => None,
            PictureShape::Wide => Some(16.0 / 9.0),
            PictureShape::Widest => Some(21.0 / 9.0),
            PictureShape::Tall => Some(1.6),
            PictureShape::Classic => Some(4.0 / 3.0),
        }
    }
}

/// An ordinary film in HDR, while it plays.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum HDRLift {
    #[default]
    Off,
    Natural,
    Strong,
    /// Like the HDR version of a film that came out in both.
    Release,
}

kept_enum!(HDRLift { Off = "off", Natural = "natural", Strong = "strong", Release = "release" });

impl<'de> Deserialize<'de> for HDRLift {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<HDRLift, D::Error> { Ok(HDRLift::from_kept(&String::deserialize(from)?).unwrap_or_default()) }
}

impl HDRLift {
    /// "adaptive" was once a choice too: a small model that guessed each scene's brightness. In films that are sold it came no closer.
    pub fn from_kept(kept: &str) -> Option<HDRLift> { HDRLift::from_raw(if kept == "adaptive" { "release" } else { kept }) }

    pub fn name(self) -> String {
        match self {
            HDRLift::Off => tr!("Off"),
            HDRLift::Natural => tr!("Natural"),
            HDRLift::Strong => tr!("Strong"),
            HDRLift::Release => tr!("Like HDR releases"),
        }
    }

    pub fn about(self) -> String {
        match self {
            HDRLift::Off => tr!("Lights get no brighter than white."),
            HDRLift::Natural => tr!("Lights get up to twice as bright as white. All else stays as it was made."),
            HDRLift::Strong => tr!("Lights get up to three times as bright as white. All else stays as it was made."),
            HDRLift::Release => tr!("As in films that came out in both. Titles that were compared follow their own HDR version. Of the others, anime gets slightly deeper shade and no brighter lights, and the rest gets about half as bright again, with lights up to four times as bright."),
        }
    }

    /// How many times as bright as white. What was filmed has bright spots everywhere, so those go less far.
    pub fn peak(self, is_drawn: bool, glow: HDRGlow) -> f64 {
        let usual = self.usual_peak(is_drawn);
        // The way of releases has it in its recipe.
        if matches!(self, HDRLift::Off | HDRLift::Release) { usual } else { 1.0 + (usual - 1.0) * HDRGlow::times(glow.highlights) }
    }

    fn usual_peak(self, is_drawn: bool) -> f64 {
        match self {
            HDRLift::Off => 1.0,
            HDRLift::Natural => if is_drawn { 2.0 } else { 1.7 },
            HDRLift::Strong => if is_drawn { 3.2 } else { 2.6 },
            HDRLift::Release => 10.0,      // 1,000 nits, which is what most releases stay below
        }
    }
}

/// How far an ordinary film goes in HDR, from -50 to 50 each, with 0 for what PPlay makes of it. Nobody knows what the HDR version of a title
/// would look like that never came out in both, so this is for the viewer's own eyes.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HDRGlow {
    /// Everything: twice as bright at 50, half at -50.
    pub brightness: i64,
    /// Only lights and other bright tones.
    pub highlights: i64,
}

impl HDRGlow {
    pub const RANGE: RangeInclusive<i64> = PictureColours::RANGE;

    pub fn sliders() -> [Slider<HDRGlow>; 2] {
        [
            Slider { name: tr!("Brightness"), get: |all| all.brightness, set: |all, to| all.brightness = to },
            Slider { name: tr!("Highlights"), get: |all| all.highlights, set: |all, to| all.highlights = to },
        ]
    }

    pub fn is_plain(&self) -> bool { *self == HDRGlow::default() }

    /// How many times as bright.
    pub fn times(value: i64) -> f64 { (value as f64 / 50.0).exp2() }
}

/// How crisp and dark PPlay makes the lines of anime. All take the same time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AnimeLines {
    AsDrawn = -2,
    Softer = -1,
    #[default]
    Natural = 0,
    Bolder = 1,
    Boldest = 2,
}

impl AnimeLines {
    pub const ALL: [AnimeLines; 5] = [AnimeLines::AsDrawn, AnimeLines::Softer, AnimeLines::Natural, AnimeLines::Bolder, AnimeLines::Boldest];
    pub fn raw(self) -> i64 { self as i64 }
    pub fn from_raw(raw: i64) -> Option<AnimeLines> { AnimeLines::ALL.into_iter().find(|lines| lines.raw() == raw) }

    pub fn name(self) -> String {
        match self {
            AnimeLines::AsDrawn => tr!("Almost as drawn"),
            AnimeLines::Softer => tr!("Softer"),
            AnimeLines::Natural => tr!("Natural"; "lines"),
            AnimeLines::Bolder => tr!("Bolder"),
            AnimeLines::Boldest => tr!("Boldest"),
        }
    }
}

impl Kept for AnimeLines {
    fn read(value: &Value) -> Option<AnimeLines> { AnimeLines::from_raw(value.as_int()?) }
    fn write(&self) -> Value { Value::Int(self.raw()) }
}

/// How one film or series is shown.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PictureLook {
    /// `None` for what Settings says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<PicturePreset>,
    pub colours: PictureColours,
    pub shape: PictureShape,
    pub reduces_noise: bool,
    /// The shaders for `Own`, or `None` for those in Settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shaders: Option<Vec<String>>,
    /// `None` for what Settings says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lift: Option<HDRLift>,
    /// `None` for what counts for every film.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<HDRGlow>,
    /// Whether PPlay's network for anime enlarges this one, or `None` for what Settings says: all anime or none. Nothing tells a cartoon that is
    /// drawn with lines from one that isn't, so a viewer turns it on for each. `false` keeps the switch for a title that nobody knows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upscales: Option<bool>,
}

impl PictureLook {
    pub fn is_plain(&self) -> bool { *self == PictureLook::default() }
    /// Nothing but the preset was chosen, and what is done to anime.
    pub fn is_plain_apart_from_preset(&self) -> bool {
        self.colours.are_plain() && self.shape == PictureShape::Own && !self.reduces_noise && self.lift.is_none() && self.glow.is_none()
    }

    fn preset_now(&self) -> PicturePreset { self.preset.unwrap_or_else(PictureSettings::preset) }

    /// The shaders that the viewer picked, if they are what counts.
    pub fn own_shaders(&self) -> Option<Vec<String>> {
        (self.preset_now() == PicturePreset::Own).then(|| self.shaders.clone().map_or_else(PictureSettings::shaders, ShaderSet::today))
    }

    /// What this title is. Nobody says that of a link, so there the viewer's preset does. After one that leaves it open, whoever turned the network for
    /// anime on keeps it.
    /// - `known`: what was found out about the title.
    pub fn kind(&self, known: KnownTitle) -> Kind {
        if known.is_anime == Some(true) { return Kind::Anime }
        if known.is_drawn == Some(true) { return Kind::Drawn }
        if known.is_anime.is_some() || known.is_drawn.is_some() { return Kind::Film }
        self.preset_now().kind().unwrap_or(if self.upscales == Some(true) { Kind::Drawn } else { Kind::Film })
    }

    /// Whether the viewer can turn the network for anime on. Who turned it off for a title that nobody knows can do so again.
    pub fn offers_upscaling(&self, known: KnownTitle) -> bool {
        // As if it was turned on, also where it was turned off.
        let on = PictureLook { preset: self.preset, upscales: self.upscales.map(|_| true), ..PictureLook::default() };
        on.kind(known) != Kind::Film
    }

    /// Whether PPlay's network for anime is to enlarge this title.
    pub fn wants_upscaling(&self, is_anime: bool) -> bool { self.upscales.unwrap_or_else(|| is_anime && PictureSettings::upscales_anime()) }

    /// Whether mpv has to draw the film for it. Apple's player can do everything else. PPlay's network for anime is only there, and goes before the viewer's
    /// own shaders.
    /// - `film`: what was read of it, or `None` as long as nobody knows whether the network can take it.
    pub fn needs_mpv(&self, is_anime: bool, film: Option<Film>) -> bool {
        let Some(files) = self.own_shaders() else { return false };
        if self.wants_upscaling(is_anime) && film.is_none_or(Shaders::can_upscale_anime) { return false }
        Shaders::need_mpv(&files)
    }

    /// What an ordinary film gets. Low Power Mode takes away what wasn't chosen for this very film.
    pub fn lifted(&self, saves_power: bool) -> HDRLift { self.lift.unwrap_or_else(|| if saves_power { HDRLift::Off } else { PictureSettings::lift() }) }
}

kept_enum!(
    /// What shaders and colours do to a film in Dolby Vision, whose picture only Apple can make.
    pub enum DolbyMode {
        /// Apple's picture stays, and only the edges change, by darkening beside them.
        Edges = "edges",
        /// The film's own Dolby Vision data stays, and fine detail changes by a little, so that the data still fits.
        Own = "own",
        /// The new picture with data made afresh for it.
        Rebuilt = "rebuilt",
        /// The new picture in HDR.
        Hdr = "hdr",
    }
);

impl DolbyMode {
    /// Until someone picks another. Where a film or a device can't do it, `Edges` takes over.
    pub const USUAL: DolbyMode = DolbyMode::Own;

    pub fn name(self) -> String {
        match self {
            DolbyMode::Edges => tr!("Keep it, sharpen edges"),
            DolbyMode::Own => tr!("Keep the film’s data"),
            DolbyMode::Rebuilt => tr!("Make new data"),
            DolbyMode::Hdr => tr!("Show it as HDR"),
        }
    }

    pub fn about(self) -> String {
        match self {
            DolbyMode::Edges => tr!("Dolby Vision stays as it is. Your shaders only bring out edges."),
            DolbyMode::Own => tr!("The film keeps its own Dolby Vision data, and your shaders change only fine detail. Where that isn’t possible, they only sharpen edges."),
            DolbyMode::Rebuilt => tr!("Your shaders do all they can, and PPlay makes new Dolby Vision data for each picture. The most work, and an experiment."),
            DolbyMode::Hdr => tr!("Your shaders do all they can, and the film shows in HDR without Dolby Vision."),
        }
    }
}

kept_enum!(
    /// How much contrast ordinary films get. Studios finish them in a dark room, on a screen with a gamma of 2.4 (BT.1886). Apple shows them with 1.961,
    /// which it chose for bright surroundings, and there shade is brighter and flatter than the studio saw it.
    pub enum FilmRoom { Bright = "bright", Dim = "dim", Dark = "dark" }
);

impl FilmRoom {
    /// For whoever didn't choose one.
    pub const USUAL: FilmRoom = FilmRoom::Dim;

    pub fn name(self) -> String {
        match self {
            FilmRoom::Bright => tr!("Bright room"),
            FilmRoom::Dim => tr!("Dim room"),
            FilmRoom::Dark => tr!("Dark room"),
        }
    }

    pub fn about(self) -> String {
        match self {
            FilmRoom::Bright => tr!("Apple’s own way, which is made for daylight."),
            FilmRoom::Dim => tr!("Deeper shade and more contrast, for the evening."),
            FilmRoom::Dark => tr!("As the studio saw it, for a dark room."),
        }
    }

    /// Of the screen that a film is meant for, or 0 for Apple's own.
    pub fn gamma(self) -> f64 {
        match self {
            FilmRoom::Bright => 0.0,
            FilmRoom::Dim => 2.2,
            FilmRoom::Dark => 2.4,
        }
    }
}

kept_enum!(
    /// Compression takes the grain off a film, and nothing brings back the film's own. This adds some like it to ordinary films. That gets a picture no closer
    /// to the original dot by dot (ColorVideoVDP takes 0.1 to 0.2 of 10 off for Fine, and 0.4 to 0.8 for Strong), but it looks less smooth than a
    /// stream does, so it is for who likes that.
    pub enum FilmGrain { Off = "off", Fine = "fine", Strong = "strong" }
);

impl FilmGrain {
    pub fn name(self) -> String {
        match self {
            FilmGrain::Off => tr!("Off"),
            FilmGrain::Fine => tr!("Fine"),
            FilmGrain::Strong => tr!("Strong"),
        }
    }

    /// Of all from black to white. The finest texture in calm places of five films was 0.003 before they were compressed, and 0.001 afterwards.
    pub fn strength(self) -> f64 {
        match self {
            FilmGrain::Off => 0.0,
            FilmGrain::Fine => 0.006,
            FilmGrain::Strong => 0.012,
        }
    }
}

kept_enum!(
    /// How HDR films are shown where mpv has them. The names are the engine's.
    pub enum HDRMode { Automatic = "Automatic", AsIs = "Passthrough", Ordinary = "SDR tone mapping" }
);

impl HDRMode {
    pub fn name(self) -> String {
        match self {
            HDRMode::Automatic => tr!("Automatic"),
            HDRMode::AsIs => tr!("As HDR always"),
            HDRMode::Ordinary => tr!("As an ordinary picture"),
        }
    }
}

/// What the Picture page of Settings keeps.
pub struct PictureSettings;

impl PictureSettings {
    pub const PRESET: Setting<PicturePreset> = Setting::new("PicturePreset", PicturePreset::Plain);
    pub const SHADERS: &'static str = "OwnShaders";
    pub const MOTION: Setting<bool> = Setting::new("SmootherMotion", false);
    pub const STEPS: &'static str = "PictureSteps";
    pub const DOLBY: &'static str = "DolbyShaders";
    pub const EASES_OFF: Setting<bool> = Setting::new("ShadersEaseOff", true);
    pub const SECOND_LAYER: Setting<bool> = Setting::new("DolbySecondLayer", true);
    pub const LIFT: &'static str = "OrdinaryInHDR";
    pub const BARS: Setting<bool> = Setting::new("CutBlackBars", true);
    pub const ROOM: Setting<FilmRoom> = Setting::new("FilmRoom", FilmRoom::USUAL);
    pub const SHARP_HDR: Setting<bool> = Setting::new("SharpSizingHDR", true);
    pub const GRAIN: Setting<FilmGrain> = Setting::new("FilmGrain", FilmGrain::Off);
    pub const ANIME: Setting<bool> = Setting::new("UpscaleAnime", PictureSettings::USUALLY_UPSCALES_ANIME);
    pub const ANIME_LINES: Setting<AnimeLines> = Setting::new("AnimeLines", AnimeLines::Natural);
    /// The engine reads this one.
    pub const HDR: Setting<HDRMode> = Setting::new("HDRMode30", HDRMode::Automatic);
    pub const GLOW: &'static str = "OrdinaryInHDRGlow";

    pub fn preset() -> PicturePreset { PictureSettings::PRESET.get() }

    /// File names, in the order they run.
    pub fn shaders() -> Vec<String> { ShaderSet::today(Settings::texts(PictureSettings::SHADERS).unwrap_or_default()) }
    pub fn set_shaders(files: Vec<String>) { Settings::set(PictureSettings::SHADERS, files) }

    /// What the viewer fixed of the presets.
    pub fn steps() -> PictureSteps { Saved::read(Settings::data(PictureSettings::STEPS).as_deref(), &PictureSteps::default(), &[]).unwrap_or_default() }
    pub fn set_steps(steps: PictureSteps) {
        if steps.are_automatic() { Settings::remove(PictureSettings::STEPS) } else { Settings::set_json(PictureSettings::STEPS, &steps) }
    }

    pub fn dolby() -> DolbyMode { PictureSettings::picked_dolby().unwrap_or(DolbyMode::USUAL) }

    /// `None` until someone picks one by hand.
    pub fn picked_dolby() -> Option<DolbyMode> { Settings::with(PictureSettings::DOLBY, |value| DolbyMode::read(value?)) }

    /// Lighter shaders when the device can't keep up. Off, only heat takes some away.
    pub fn eases_off() -> bool { PictureSettings::EASES_OFF.get() }
    pub fn set_eases_off(on: bool) { PictureSettings::EASES_OFF.set(on) }

    /// For every ordinary film that nothing else was chosen for.
    pub fn lift() -> HDRLift { Settings::with(PictureSettings::LIFT, |value| HDRLift::from_kept(value?.as_text()?)).unwrap_or_default() }
    pub fn set_lift(lift: HDRLift) { Settings::set(PictureSettings::LIFT, lift.raw()) }

    /// How far those go.
    pub fn glow() -> HDRGlow { Saved::read(Settings::data(PictureSettings::GLOW).as_deref(), &HDRGlow::default(), &[]).unwrap_or_default() }
    pub fn set_glow(glow: HDRGlow) { if glow.is_plain() { Settings::remove(PictureSettings::GLOW) } else { Settings::set_json(PictureSettings::GLOW, &glow) } }

    /// Whether Apple's player gets help with the second layer of Dolby Vision films from a 4K Blu-ray.
    pub fn adds_second_layer() -> bool { PictureSettings::SECOND_LAYER.get() }

    /// Whether black bars that are part of a film go off the screen where that makes the film larger.
    pub fn cuts_bars() -> bool { PictureSettings::BARS.get() }

    /// Whether PPlay itself makes films in HDR and Dolby Vision as large as the screen. On unless the viewer turned it off.
    pub fn sharpens_hdr() -> bool { PictureSettings::SHARP_HDR.get() }

    pub fn room() -> FilmRoom { PictureSettings::ROOM.get() }

    pub fn grain() -> FilmGrain { PictureSettings::GRAIN.get() }

    pub fn smooths_motion() -> bool { PictureSettings::MOTION.get() }
    pub fn set_smooths_motion(on: bool) { PictureSettings::MOTION.set(on) }

    /// Whether "Upscale anime" is on for whoever never touched it.
    pub const USUALLY_UPSCALES_ANIME: bool = false;

    /// Whether PPlay's network for anime enlarges all anime below 4K, whatever else is chosen.
    pub fn upscales_anime() -> bool { PictureSettings::ANIME.get() }

    /// How bold it makes them.
    pub fn anime_lines() -> AnimeLines { PictureSettings::ANIME_LINES.get() }

    pub fn hdr() -> HDRMode { PictureSettings::HDR.get() }
}
