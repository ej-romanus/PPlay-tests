//! Which shaders a film gets, from what it, the screen and the device are.
//!
//! The choices and costs come from StremioMPV, where they were measured with real footage that was made smaller, compressed
//! and enlarged again. In short:
//! - Films and drawings from 1.2 times on: PPlay's own network, which was trained on films as they are streamed (28 December). It makes
//!   the colour as well (29 December). For anime it is closer than the others with many bits and with few.
//! - Films where there is no neural engine for it: FSRCNNX, and RAVU where there is little time. Shaders for colour change next to nothing.
//! - Films from poor streams, without that: ArtCNN DS, which takes off what compression left. On a clean film it takes off grain.
//! - Drawings without it: FSRCNNX from good files, and ArtCNN DS or CuNNy for the rest. Who wants a drawing repaired gets ArtCNN DS.
//! - Up to 1.3 times without it: RAVU. SSimSuperRes came out further from the original than plain sizing (27 December).
//! - Colour of drawings, without PPlay's own: ArtCNN's network where there is time for it, and CfL for streams.
//! - Anime, for who turned "Upscale anime" on: PPlay's network for anime, whatever the preset, wherever there is time for it.
//! - Anime4K, CAS and sharpening end up further from the original than plain sizing does, so only who asks for them gets them.

use super::shaders::Group;
use super::{AnimeLines, PicturePreset, ShaderSet, Shaders};
use crate::player::Film;
use pplay_base::{dates, kept_enum, tr};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind { #[default] Film, Drawn, Anime }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Bands { #[default] Off, Light, Medium, Strong }

impl Bands {
    pub fn raw(self) -> i64 { self as i64 }
    pub fn from_raw(raw: i64) -> Option<Bands> { [Bands::Off, Bands::Light, Bands::Medium, Bands::Strong].into_iter().find(|bands| bands.raw() == raw) }
}

kept_enum!(
    /// What enlarges the picture. Anime4K also restores it.
    #[derive(Default)]
    pub enum Luma {
        #[default]
        Plain = "plain",
        Fine = "fine",
        Network = "network",
        Film = "film",
        ArtCNN16 = "artCNN16",
        ArtCNN32 = "artCNN32",
        ArtCNN16Clean = "artCNN16Clean",
        ArtCNN32Clean = "artCNN32Clean",
        ArtCNN16Sharp = "artCNN16Sharp",
        ArtCNN32Sharp = "artCNN32Sharp",
        Anime4K = "anime4K",
        CuNNy16 = "cuNNy16",
        CuNNy32 = "cuNNy32",
        Nnedi64 = "nnedi64",
        Nnedi128 = "nnedi128",
        Ravu = "ravu",
        Apple = "apple",
        MetalFX = "metalFX",
        Model = "model",
    }
);

impl Luma {
    /// The networks that make a film twice as large, before it is sized for the screen. They begin at 1.3 times, and the one for films at 1.2.
    pub fn doubles(self) -> bool { self.is_art_cnn() || matches!(self, Luma::Network | Luma::CuNNy16 | Luma::CuNNy32) }
    pub fn is_art_cnn(self) -> bool {
        matches!(self, Luma::Film | Luma::ArtCNN16 | Luma::ArtCNN32 | Luma::ArtCNN16Clean | Luma::ArtCNN32Clean | Luma::ArtCNN16Sharp | Luma::ArtCNN32Sharp)
    }
    /// Only drawn over Apple's player.
    pub fn needs_apple(self) -> bool { matches!(self, Luma::Apple | Luma::MetalFX | Luma::Model) }
}

kept_enum!(
    #[derive(Default)]
    pub enum Chroma {
        #[default]
        Plain = "plain",
        FromLuma = "fromLuma",
        Bilateral = "bilateral",
        ArtCNN = "artCNN",
    }
);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub width: i64,
    pub height: i64,
    pub bits: i64,
    pub fps: f64,
    /// A second, or 0 when nobody said.
    pub megabits: f64,
    pub kind: Kind,
    pub hdr: bool,
    /// HEVC or AV1, which come as far with fewer bits.
    pub dense: bool,
}

impl Default for Source {
    fn default() -> Source { Source { width: 1920, height: 1080, bits: 8, fps: 24.0, megabits: 0.0, kind: Kind::Film, hdr: false, dense: false } }
}

impl Source {
    /// Bits for each dot of each picture, or 0 when nobody said. Good discs have five times as many as poor streams.
    fn share(&self) -> f64 { if self.megabits > 0.0 { self.megabits * 1e6 / ((self.width * self.height) as f64 * self.fps.max(10.0)) } else { 0.0 } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    /// In its own dots.
    pub width: f64,
    pub height: f64,
    /// Of the graphics chip, next to an M1 Pro's.
    pub speed: f64,
    pub is_charging: bool,
    pub saves_power: bool,
    /// Of the neural engine, next to an M1's, or 0 where it can't be used.
    pub neural: f64,
    /// The large networks are only fast enough where they are drawn over Apple's player.
    pub has_extras: bool,
}

impl Default for Display {
    fn default() -> Display { Display { width: 0.0, height: 0.0, speed: 0.5, is_charging: false, saves_power: false, neural: 0.0, has_extras: false } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PicturePlan {
    pub luma: Luma,
    /// Of Anime4K, from 0 to 3.
    pub size: usize,
    pub chroma: Chroma,
    pub bands: Bands,
    /// SSimDownscaler where the film is larger than the screen. Only for who picks it: PPlay's own sizing keeps more, and stays closer (PPSizing.h).
    pub keeps_texture: bool,
    pub sharpens: bool,
    /// Makes a picture between every two.
    pub fills_in: bool,
    /// `Film` is PPlay's network for anime then, which has two layers more than the one for films.
    pub draws_anime: bool,
    /// How bold that makes the lines.
    pub lines: AnimeLines,
}

/// What else is wanted of a plan. Nothing, for most.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wants {
    pub steps: PictureSteps,
    pub fills_in: bool,
    /// A drawing gets PPlay's network for anime in place of whatever else would enlarge it.
    pub upscales_anime: bool,
    pub lines: AnimeLines,
}

/// Milliseconds that an M1's neural engine takes for a million dots with PPlay's own networks. The one for anime has nine layers, the other seven.
const NETWORK_COST: f64 = 11.8;
const ANIME_COST: f64 = 14.6;

impl PicturePlan {
    /// Presets leave HDR as it was made, and a 4K film has all that these screens can show.
    pub fn may_touch(width: i64, hdr: bool) -> bool { !hdr && width > 0 && width < 3000 }
    pub fn may_touch_film(film: Film) -> bool { PicturePlan::may_touch(film.width, film.is_hdr()) }

    /// How many times as large a film has to be shown for PPlay's network for anime.
    pub const ANIME_BEGINS: f64 = 1.2;

    pub fn make(preset: PicturePreset, source: &Source, display: &Display, wants: Wants) -> PicturePlan {
        let (mut plan, mut film, steps) = (PicturePlan { fills_in: wants.fills_in, ..PicturePlan::default() }, *source, wants.steps);
        if !PicturePlan::may_touch(film.width, film.hdr) || film.height <= 0 { return plan }
        let by = PicturePlan::enlarges(&film, display);
        // Who turned it on chose it, so it gets as much time as other choices do. Bands are smoothed on the graphics chip, beside the network. Pictures in
        // between don't count: what draws the film times both, and leaves those out before anything of the network goes.
        if wants.upscales_anime && source.kind != Kind::Film && by > PicturePlan::ANIME_BEGINS && display.neural > 0.0 && has_time_for_anime(&film, display) {
            (plan.luma, plan.draws_anime, plan.lines) = (Luma::Film, true, wants.lines);
        }
        if matches!(preset, PicturePreset::Plain | PicturePreset::Own) { return plan }
        let (limit, area) = (PicturePlan::allowance(&film, display, preset.says_what_it_is()), (film.width * film.height) as f64 / 1e6);
        // Small films gain from RAVU for next to nothing.
        let is_small = preset == PicturePreset::Saver && display.has_extras && by >= 1.6;
        if (preset == PicturePreset::Saver || preset == PicturePreset::Automatic && display.saves_power) && steps.are_automatic() {
            if !plan.draws_anime { plan.luma = if is_small { Luma::Ravu } else { Luma::Plain } }
            return plan;
        }
        film.kind = preset.kind().unwrap_or(film.kind);
        let (is_drawn, repairs) = (film.kind != Kind::Film, matches!(preset, PicturePreset::FilmRepair | PicturePreset::AnimeRepair));
        let bits = film.share() * if film.dense { 1.7 } else { 1.0 };
        // A film is taken to be clean until its size says otherwise, and a drawing the other way round.
        let is_worn = repairs || if is_drawn { bits <= 0.1 } else { bits > 0.0 && bits < 0.15 };
        let fits_in = |plan: PicturePlan, luma: Luma, size: usize| {
            // A large network of 1080p takes more memory than there is.
            !(matches!(luma, Luma::ArtCNN32 | Luma::ArtCNN32Sharp) && area > 1.5) && PicturePlan { luma, size, ..plan }.cost(&film, display) <= limit
        };

        plan.bands = if preset == PicturePreset::Cinema { Bands::Off } else if repairs { Bands::Strong } else { bands_for(&film) };
        if preset == PicturePreset::Old && plan.bands == Bands::Off { plan.bands = Bands::Light }
        let now = plan;
        let fits = |luma: Luma| fits_in(now, luma, 0);

        // PPlay's own is closer than the others, for drawings too. It is made for the neural engine.
        let own = by > 1.2 && display.neural > 0.0 && fits(Luma::Film);
        let small = if is_drawn && display.neural <= 0.0 { Luma::CuNNy16 } else { Luma::ArtCNN16Sharp };
        plan.luma = if plan.draws_anime { Luma::Film }
            else if by <= 1.02 { Luma::Plain }
            else if preset == PicturePreset::Cinema { if own { Luma::Film } else { Luma::Ravu } }
            else if is_small { Luma::Ravu }
            else if preset == PicturePreset::AnimeRepair && !display.has_extras {
                plan.size = [if display.is_charging { 2 } else { 1 }, 1].into_iter().find(|size| fits_in(now, Luma::Anime4K, *size)).unwrap_or(0);
                Luma::Anime4K
            } else if by <= 1.3 || own && preset != PicturePreset::AnimeRepair { if own { Luma::Film } else { Luma::Ravu } }
            // For films the large one is hardly closer.
            else if is_worn && display.has_extras && is_drawn && fits(Luma::ArtCNN32Sharp) { Luma::ArtCNN32Sharp }
            else if is_worn && display.has_extras && fits(small) { small }
            else if fits(Luma::Network) { Luma::Network }
            else if is_drawn && fits(Luma::ArtCNN16) { Luma::ArtCNN16 }
            else { Luma::Ravu };

        if let Some(luma) = steps.luma.filter(|_| !plan.draws_anime) {
            if luma != plan.luma { plan.size = if luma == Luma::Anime4K { 1 } else { 0 } }
            plan.luma = luma;
        }
        if is_drawn { plan.colour(&film, display, bits, limit, steps.luma.is_none().then_some(small)) }
        if let Some(chroma) = steps.chroma { plan.chroma = chroma }
        if let Some(keeps) = steps.keeps_texture { plan.keeps_texture = keeps }
        if let Some(bands) = steps.bands.and_then(Bands::from_raw) { plan.bands = bands }
        plan.sharpens = steps.sharpens;
        plan
    }

    /// - `small`: what brightness may do with instead, to make room.
    fn colour(&mut self, film: &Source, display: &Display, bits: f64, limit: f64, small: Option<Luma>) {
        let now = *self;
        let with = |chroma: Chroma, luma: Option<Luma>| {
            let next = PicturePlan { chroma, luma: luma.unwrap_or(now.luma), ..now };
            (next.cost(film, display) <= limit).then_some(next)
        };
        // PPlay's own network makes the colour as well, where the neural engine runs it.
        if self.luma == Luma::Film && display.neural > 0.0 { return }
        let has_network = display.has_extras && self.luma.doubles() && film.width * film.height <= 1_500_000
            && if film.kind == Kind::Anime { !(bits > 0.0 && bits < 0.02) } else { bits > 0.25 };
        // It adds more than the larger network for brightness does, so that one makes room.
        let better = if has_network {
            with(Chroma::ArtCNN, None).or_else(|| if now.luma == Luma::ArtCNN32Sharp { with(Chroma::ArtCNN, Some(small?)) } else { None })
        } else { None };
        if let Some(better) = better {
            *self = better;
        } else if film.kind == Kind::Drawn {
            *self = with(if bits > 0.25 { Chroma::Bilateral } else { Chroma::FromLuma }, None).unwrap_or(now);
        } else if bits > 0.0 && bits < 0.09 {
            *self = with(Chroma::FromLuma, None).unwrap_or(now);
        }
    }

    /// The next one with less work that still looks much the same, or the same one when there is none.
    pub fn lighter(&self) -> PicturePlan {
        let mut plan = *self;
        if self.chroma == Chroma::ArtCNN {
            plan.chroma = Chroma::Plain;
            return plan;
        }
        match self.luma {
            Luma::Model | Luma::ArtCNN32 => plan.luma = Luma::ArtCNN16,
            Luma::Anime4K if self.size > 0 => plan.size -= 1,
            Luma::ArtCNN32Clean => plan.luma = Luma::ArtCNN16Clean,
            Luma::ArtCNN32Sharp => plan.luma = Luma::ArtCNN16Sharp,
            Luma::Nnedi128 => plan.luma = Luma::Nnedi64,
            Luma::CuNNy32 => plan.luma = Luma::CuNNy16,
            // Those run on the neural engine where there is one. What follows needs the graphics chip, and grows with the screen.
            Luma::Film | Luma::ArtCNN16 | Luma::ArtCNN16Clean | Luma::ArtCNN16Sharp | Luma::Network | Luma::Nnedi64 | Luma::CuNNy16 => plan.luma = Luma::Ravu,
            Luma::Anime4K | Luma::Ravu | Luma::Apple | Luma::MetalFX => plan.luma = Luma::Plain,
            Luma::Fine => (plan.luma, plan.chroma, plan.keeps_texture, plan.sharpens) = (Luma::Plain, Chroma::Plain, false, false),
            Luma::Plain if plan.chroma != Chroma::Plain || plan.keeps_texture || plan.sharpens =>
                (plan.chroma, plan.keeps_texture, plan.sharpens) = (Chroma::Plain, false, false),
            Luma::Plain if plan.fills_in => plan.fills_in = false,
            Luma::Plain => plan.bands = Bands::Off,
        }
        plan
    }

    /// The same with less work, so many steps down. The last ones leave the picture as it was.
    pub fn lighter_by(&self, steps: usize) -> PicturePlan { (0..steps).fold(*self, |plan, _| plan.lighter()) }

    /// All of them, the lightest first and this one last.
    pub fn ladder(&self) -> Vec<PicturePlan> {
        let mut all = vec![*self];
        while let Some(next) = all.last().map(PicturePlan::lighter).filter(|next| Some(next) != all.last()) { all.push(next) }
        all.reverse();
        all
    }

    /// In the order they run. The names of the bands and of what isn't a shader are the engine's.
    pub fn shaders(&self) -> Vec<String> {
        let mut names: Vec<&str> = Vec::new();
        if self.fills_in { names.push(Shaders::BETWEEN_PICTURES) }
        match self.bands {
            Bands::Off => {}
            Bands::Light => names.push("Deband light"),
            Bands::Medium => names.push("Deband"),
            Bands::Strong => names.push("Deband strong"),
        }
        match self.luma {
            Luma::Plain | Luma::Fine => {}
            Luma::Network => names.push("FSRCNNX_x2_16-0-4-1.glsl"),
            Luma::Film => names.push(if self.draws_anime { Shaders::for_anime(self.lines) } else { "ArtCNN_C4F16_Film.glsl" }),
            Luma::ArtCNN16 => names.push("ArtCNN_C4F16.glsl"),
            Luma::ArtCNN32 => names.push("ArtCNN_C4F32.glsl"),
            Luma::ArtCNN16Clean => names.push("ArtCNN_C4F16_DN.glsl"),
            Luma::ArtCNN32Clean => names.push("ArtCNN_C4F32_DN.glsl"),
            Luma::ArtCNN16Sharp => names.push("ArtCNN_C4F16_DS.glsl"),
            Luma::ArtCNN32Sharp => names.push("ArtCNN_C4F32_DS.glsl"),
            Luma::CuNNy16 => names.push("CuNNy-4x16-DS.glsl"),
            Luma::CuNNy32 => names.push("CuNNy-8x32-DS.glsl"),
            Luma::Nnedi64 => names.push("nnedi3-nns64-win8x4.glsl"),
            Luma::Nnedi128 => names.push("nnedi3-nns128-win8x4.glsl"),
            Luma::Ravu => names.push("ravu-zoom-ar-r3.glsl"),
            Luma::Apple => names.push("Apple upscaler"),
            Luma::MetalFX => names.push("MetalFX"),
            Luma::Model => names.push("Neural model"),
            Luma::Anime4K => names.extend(ShaderSet::anime_names(self.size, false)),
        }
        match self.chroma {
            Chroma::Plain => {}
            Chroma::FromLuma => names.push("CfL_Prediction.glsl"),
            Chroma::Bilateral => names.push("KrigBilateral.glsl"),
            Chroma::ArtCNN => names.push("ArtCNN_C4F32_Chroma.glsl"),
        }
        if self.luma == Luma::Fine { names.push("SSimSuperRes.glsl") }
        if self.keeps_texture { names.push("SSimDownscaler.glsl") }
        if self.sharpens { names.push("adaptive-sharpen.glsl") }
        names.into_iter().map(str::to_owned).collect()
    }

    // What it costs

    pub fn enlarges(film: &Source, display: &Display) -> f64 {
        if film.width <= 0 || film.height <= 0 || display.width <= 0.0 || display.height <= 0.0 { return 1.0 }
        (display.width / film.width as f64).min(display.height / film.height as f64)
    }

    /// Milliseconds for a picture.
    pub fn cost(&self, film: &Source, display: &Display) -> f64 {
        let inside = (film.width * film.height) as f64 / 1e6;
        let outside = inside * PicturePlan::enlarges(film, display).powi(2);
        let (mut time, mut beside) = (1.2 * outside, 0.0);
        let has_engine = display.neural > 0.0;
        match self.luma {
            Luma::Plain | Luma::Apple | Luma::MetalFX => {}
            Luma::Fine => time += 0.45 * outside,
            Luma::Network | Luma::CuNNy16 => time += 8.0 * inside,
            // The neural engine takes half as long for these, and draws less power.
            // It works on the next picture while the graphics chip draws this one, so the slower of them counts (timed on an M1 Pro, 29 December).
            Luma::Film if has_engine => {
                time += 0.2 * outside;
                let engine = if self.draws_anime { ANIME_COST } else { NETWORK_COST } * inside / display.neural;
                beside = (engine - time / display.speed.max(0.05)).max(0.0);
            }
            Luma::Film => time += 10.0 * inside,
            Luma::ArtCNN16 | Luma::ArtCNN16Clean | Luma::ArtCNN16Sharp => if has_engine { beside = 9.0 * inside / display.neural } else { time += 10.0 * inside },
            Luma::ArtCNN32 | Luma::ArtCNN32Clean | Luma::ArtCNN32Sharp => if has_engine { beside = 17.0 * inside / display.neural } else { time += 34.0 * inside },
            Luma::Anime4K => time += [2.9, 3.5, 8.7, 14.0][self.size.min(3)] * inside,
            Luma::Model => time += 40.0 * inside,
            Luma::Nnedi64 => time += 9.0 * inside,
            Luma::Nnedi128 => time += 17.0 * inside,
            Luma::CuNNy32 => time += 58.0 * inside,
            Luma::Ravu => time += 0.2 * outside,
        }
        // Those for colour work at the size that brightness has by then.
        time += match self.chroma {
            Chroma::Plain => 0.0,
            Chroma::ArtCNN => 33.0,
            _ if !self.luma.doubles() => 1.2,
            Chroma::Bilateral => 3.4,
            Chroma::FromLuma => 2.2,
        } * inside;
        if self.bands != Bands::Off { time += 0.4 * inside }
        if self.keeps_texture { time += 0.8 * outside }
        if self.sharpens { time += 0.8 * outside }
        // With pictures in between, everything is drawn twice as often.
        (time / display.speed.max(0.05) + beside) * if self.fills_in { 2.0 } else { 1.0 }
    }

    /// How much of the time between two pictures to spend. Less from the battery, to keep the device cool, but someone who
    /// chose what the film is gets more.
    pub fn allowance(film: &Source, display: &Display, chosen: bool) -> f64 { between(film) * if display.is_charging { 0.7 } else if chosen { 0.6 } else { 0.4 } }

    /// How fast a graphics chip is, by the name it gives. Only where to begin, because the engine notices when it is too slow.
    pub fn speed_of_chip(name: &str) -> f64 {
        let known = [("Max", 1.8), ("Ultra", 3.0), ("M1 Pro", 1.0), ("M1", 0.55), ("M2", 0.75), ("M3", 0.85), ("A14", 0.25), ("A15", 0.33), ("A16", 0.38)];
        if let Some((_, speed)) = known.iter().find(|(chip, _)| name.contains(chip)) { return *speed }
        if name.contains(" M") { return 0.95 }
        if [" A10", " A11", " A12", " A13"].iter().any(|chip| name.contains(chip)) { 0.2 } else { 0.45 }
    }
}

/// Milliseconds between two pictures.
fn between(film: &Source) -> f64 { 1000.0 / if film.fps > 0.0 { film.fps } else { 24.0 }.clamp(10.0, 120.0) }

/// Whether PPlay's network for anime keeps up with a film, for who turned it on.
fn has_time_for_anime(film: &Source, display: &Display) -> bool {
    let allowed = PicturePlan::allowance(film, display, true);
    if (PicturePlan { luma: Luma::Film, draws_anime: true, ..PicturePlan::default() }).cost(film, display) <= allowed { return true }
    // The neural engine works beside the graphics chip, so each has the time for itself, and the engine draws less power. An M1 needs that for 25
    // and 30 pictures a second. With 60 the engine would hardly ever rest. What is left for the chip is as much work as RAVU.
    let engine = ANIME_COST * (film.width * film.height) as f64 / 1e6 / display.neural;
    film.fps < 31.0 && engine <= 0.92 * between(film) && (PicturePlan { luma: Luma::Ravu, ..PicturePlan::default() }).cost(film, display) <= allowed
}

fn bands_for(film: &Source) -> Bands {
    let (bits, drawn) = (film.share(), film.kind != Kind::Film);
    if film.bits > 8 { return if drawn && bits > 0.0 && bits < 0.03 { Bands::Light } else { Bands::Off } }
    if drawn { return if bits > 0.15 { Bands::Light } else { Bands::Medium } }
    if bits > 0.3 { Bands::Off } else { Bands::Light }
}

/// Single steps that the viewer fixed by hand. `None` leaves one to the preset.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PictureSteps {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub luma: Option<Luma>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chroma: Option<Chroma>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keeps_texture: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bands: Option<i64>,
    pub sharpens: bool,
}

impl PictureSteps { pub fn are_automatic(&self) -> bool { *self == PictureSteps::default() } }

impl Luma {
    pub fn name(self) -> String {
        match self {
            Luma::Plain => tr!("Plain sizing"),
            Luma::Fine => "SSimSuperRes".into(),
            Luma::Network => "FSRCNNX".into(),
            Luma::Film => tr!("PPlay’s network for films"),
            Luma::ArtCNN16 => "ArtCNN".into(),
            Luma::ArtCNN32 => tr!("ArtCNN, large"),
            Luma::ArtCNN16Clean => tr!("ArtCNN, cleaner"),
            Luma::ArtCNN32Clean => tr!("ArtCNN, cleaner, large"),
            Luma::ArtCNN16Sharp => tr!("ArtCNN, cleaner and sharper"),
            Luma::ArtCNN32Sharp => tr!("ArtCNN, cleaner and sharper, large"),
            Luma::Anime4K => "Anime4K".into(),
            Luma::CuNNy16 => "CuNNy".into(),
            Luma::CuNNy32 => tr!("CuNNy, large"),
            Luma::Nnedi64 => "NNEDI3".into(),
            Luma::Nnedi128 => tr!("NNEDI3, large"),
            Luma::Ravu => "RAVU".into(),
            Luma::Apple => tr!("Apple’s upscaler"),
            Luma::MetalFX => "MetalFX".into(),
            Luma::Model => tr!("Your Core ML model"),
        }
    }

    pub fn about(self) -> String {
        match self {
            Luma::Plain => tr!("The least work"),
            Luma::Fine => tr!("Sharper, but further from the original"),
            Luma::Network => tr!("The closest for discs and good streams"),
            Luma::Film => tr!("The closest for streamed films, trained on them"),
            Luma::ArtCNN16 => tr!("For clean drawings"),
            Luma::ArtCNN16Clean => tr!("For drawings with noise or blocks"),
            Luma::ArtCNN16Sharp => tr!("The closest for poor streams"),
            Luma::ArtCNN32 | Luma::ArtCNN32Clean | Luma::ArtCNN32Sharp => tr!("The same with three times the work"),
            Luma::Anime4K => tr!("Bolder lines, further from the original"),
            Luma::CuNNy16 => tr!("For anime from poor streams"),
            Luma::CuNNy32 => tr!("Closer, with seven times the work"),
            Luma::Nnedi64 => tr!("No halos, but hardly closer than plain sizing"),
            Luma::Nnedi128 => tr!("The same with twice the work"),
            Luma::Ravu => tr!("Closer than plain sizing, with next to no work"),
            Luma::Apple => tr!("Very fast, for ordinary video up to 960 by 540"),
            Luma::MetalFX => tr!("Made for games, softer on films"),
            Luma::Model => tr!("From the models folder in Files"),
        }
    }
}

impl Chroma {
    pub fn name(self) -> String {
        match self {
            Chroma::Plain => tr!("Plain"),
            Chroma::FromLuma => tr!("From brightness"),
            Chroma::Bilateral => "KrigBilateral".into(),
            Chroma::ArtCNN => "ArtCNN".into(),
        }
    }
}

/// What became of a preset, for the viewer.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PictureState {
    /// Nobody asked for anything.
    #[default]
    Plain,
    /// HDR, or 4K.
    LeftAlone { hdr: bool },
    /// Getting the shaders ready, which takes a moment the first time.
    Preparing(Vec<String>),
    Working(Vec<String>),
    /// The device couldn't keep up, so less is done or nothing.
    Lighter(Vec<String>),
    /// All but pictures in between, which were too much beside PPlay's network for anime.
    WithoutBetweens(Vec<String>),
    /// The device couldn't keep up at all, so nothing is done. The viewer can want it anyway.
    TooMuch,
    /// Off until something else is chosen, and why.
    Stopped(String),
    /// Where the picture is, nothing of ours can be drawn.
    Elsewhere(String),
}

impl PictureState {
    pub fn words(&self) -> Option<String> {
        Some(match self {
            PictureState::Plain => return None,
            PictureState::LeftAlone { hdr: true } => tr!("Presets leave HDR films as they were made. Your own shaders and the colours do work."),
            PictureState::LeftAlone { hdr: false } =>
                tr!("Presets leave films in 4K as they were made, because they need no help. Your own shaders and the colours do work."),
            PictureState::Preparing(_) => tr!("Getting ready"),
            PictureState::Working(names) if names.is_empty() => tr!("The picture needs no help on this screen."),
            PictureState::Working(names) => does(names),
            PictureState::TooMuch => too_much(),
            PictureState::Lighter(names) if names.is_empty() => too_much(),
            PictureState::Stopped(why) | PictureState::Elsewhere(why) => why.clone(),
            PictureState::Lighter(names) | PictureState::WithoutBetweens(names) => does(names) + " " + &tr!("This device can’t do more with it."),
        })
    }

    /// What is on, in a word or two. `None` when it is nothing.
    /// - `is_anime`: PPlay's network for anime has the name of the switch that turned it on, which is another one for cartoons.
    pub fn short(&self, is_anime: bool) -> Option<String> {
        match self {
            PictureState::Plain | PictureState::LeftAlone { .. } | PictureState::Elsewhere(_) => None,
            PictureState::Working(names) | PictureState::Lighter(names) if names.is_empty() => None,
            PictureState::Preparing(_) => Some(tr!("Getting ready")),
            PictureState::Working(names) | PictureState::WithoutBetweens(names) => Shaders::title(names, is_anime),
            PictureState::Lighter(names) => Shaders::title(names, is_anime).map(|title| tr!("%@, lighter", title)),
            PictureState::Stopped(_) | PictureState::TooMuch => Some(tr!("Paused")),
        }
    }

    /// The same where pictures in between have given way by themselves. Where they were all there was, nothing is left.
    pub fn leaving_out_betweens(&self) -> PictureState {
        let without = |names: &[String]| names.iter().filter(|name| *name != Shaders::BETWEEN_PICTURES).cloned().collect();
        match self {
            PictureState::Working(names) if *names == [Shaders::BETWEEN_PICTURES] => PictureState::Lighter(vec![]),
            PictureState::Working(names) => PictureState::Working(without(names)),
            PictureState::Lighter(names) => PictureState::Lighter(without(names)),
            other => other.clone(),
        }
    }

    /// Whether less is done than the viewer asked for, only because it is much work.
    pub fn eased_off(&self) -> bool { matches!(self, PictureState::Lighter(_) | PictureState::WithoutBetweens(_) | PictureState::TooMuch) }
}

fn too_much() -> String { tr!("This was too much work for this device, so the film plays as it was made.") }

fn does(names: &[String]) -> String {
    let any = |of: &dyn Fn(&str) -> bool| names.iter().any(|name| of(name));
    let mut parts: Vec<String> = Vec::new();
    if any(&|name| name.contains("Restore")) { parts.push(tr!("restores its lines")) }
    if any(&|name| Shaders::group(name) == Group::Sharper) { parts.push(tr!("enlarges it more finely")) }
    if any(&|name| Shaders::group(name) == Group::Colour) { parts.push(tr!("cleans up its colours")) }
    if any(&|name| name.starts_with("Deband")) { parts.push(tr!("smooths bands in the sky and in shadows")) }
    if any(&|name| name == Shaders::BETWEEN_PICTURES) { parts.push(tr!("makes a picture between every two")) }
    if parts.is_empty() { return tr!("Your shaders are on.") }
    tr!("For this film PPlay %@.", dates::list(&parts))
}
