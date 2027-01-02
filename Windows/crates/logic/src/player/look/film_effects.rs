//! What is drawn of a film and how: which shaders, colours and light, from what the viewer chose and what the film, the screen and the device are.
//! The drawing itself is the engine's. It gets a `Wish`, and says with `PictureLoad` and `DrawingFault` what came of it.

use super::needs::{KnownTitle, Surroundings, engine};
use super::picture_plan::{Bands, Kind, Luma, PicturePlan, PictureState, Source, Wants};
use super::{DolbyMode, FilmGrain, FilmRoom, HDRGlow, HDRLift, HDRRecipe, PictureColours, PictureDisplay, PictureLook, PicturePreset, PictureSettings, ShaderSet, Shaders};
use crate::player::Film;
use pplay_base::{dates, tr, tr_known};
use pplay_draw::geom::Size;
use std::time::Duration;

/// How hard the device works for a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureLoad {
    pub milliseconds: f64,
    /// What there is between two pictures.
    pub limit: f64,
    pub skipped: i64,
    /// Pictures that came to the screen after their time.
    pub late: i64,
    /// Pictures that nobody saw because the next covered them, and pictures that stayed for clearly longer or shorter than they should.
    pub covered: i64,
    pub uneven: i64,
    /// How many times a second the clock behind the drawing comes, and for how much of the film pictures were made ahead of their time.
    pub clock: f64,
    pub stocked: f64,
    /// Pictures that are there before their time.
    pub waiting: i64,
    /// Pictures like the one before, for which nothing had to be worked out again.
    pub stills: i64,
    /// Pictures of which only a part was worked out, because the rest was like the one before.
    pub parts: i64,
    /// What the graphics chip took on average, with those two kinds. Zero where that isn't known.
    pub average: f64,
    pub uses_neural_engine: bool,
    /// The film stands still, so nothing is drawn until something changes.
    pub rests: bool,
    /// How much of each picture the neural engine does, where the graphics chip does the same work on the rest.
    pub engine_share: f64,
    /// How often other shaders took over, which empties what was made ahead.
    pub changes: i64,
}

impl Default for PictureLoad {
    fn default() -> PictureLoad {
        PictureLoad {
            milliseconds: 0.0, limit: 0.0, skipped: 0, late: 0, covered: 0, uneven: 0, clock: 0.0, stocked: 0.0, waiting: 0, stills: 0, parts: 0, average: 0.0,
            uses_neural_engine: false, rests: false, engine_share: 1.0, changes: 0,
        }
    }
}

impl PictureLoad {
    pub fn words(&self) -> String {
        let share = self.milliseconds / self.limit.max(1.0);
        let time = tr!("%@ of %@ ms", self.milliseconds.ceil() as i64, self.limit as i64);
        // As long as pictures are there before their time, none comes too late, however little is left over. Where the neural engine's aren't made ahead, the
        // next one is begun while this one shows.
        let is_ahead = self.waiting > 1 || (self.uses_neural_engine && self.stocked < 0.5);
        let how = if share < 0.6 { tr!("Running smoothly") } else if share < 0.95 || (is_ahead && share < 1.0) { tr!("Nearly all this device can do") }
            else { tr!("Too much for this device") };
        how + ", " + &tr!("%@ a picture", time)
    }
}

/// Where the picture is while nothing can be drawn over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Away { Television, SmallWindow, Background }

impl Away {
    pub fn words(self) -> String {
        match self {
            Away::Television => tr!("A television gets the film itself, so shaders and colours don’t show there. With Screen Mirroring they do."),
            Away::SmallWindow => tr!("In Picture in Picture the film shows as it was made."),
            Away::Background => String::new(),
        }
    }
}

/// Everything that decides what is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    /// The lightest first, and what is wanted last.
    pub sizes: Vec<Vec<String>>,
    /// One of the engine's, for HDR. The one after the last only changes colours.
    pub effect: Option<usize>,
    pub colours: PictureColours,
    pub dolby: Option<DolbyMode>,
    pub keeps_size: bool,
    /// An ordinary film in HDR.
    pub lift: HDRLift,
    /// For its light, and for how soon its colour follows light.
    pub is_drawn: bool,
    /// For the way of releases.
    pub recipe: HDRRecipe,
    pub glow: HDRGlow,
    /// It was drawn, so many pictures look like the one before.
    pub is_held: bool,
    /// Without the steps that eight bits leave in skies. Anime4K makes them clearer, and so does a sharper size.
    pub is_smooth: bool,
    /// How much more contrast an ordinary film gets than the system gives it.
    pub room: FilmRoom,
    pub grain: FilmGrain,
    /// PPlay's network for anime enlarges it, and before that red and blue go back to where green is.
    pub upscales: bool,
    /// The noise of a film in HDR goes where it is made smaller, and nothing is drawn.
    pub quiets: bool,
    /// A preset that has nothing for films like this one.
    pub is_left_alone: bool,
    /// Something was wanted for a film that is stored on its side, and nothing is drawn there.
    pub is_lying: bool,
    /// Only enlarged better than the plain way, which nobody asked for, so nothing is said about it.
    pub is_quiet: bool,
}

impl Default for Wish {
    fn default() -> Wish {
        Wish {
            sizes: vec![], effect: None, colours: PictureColours::default(), dolby: None, keeps_size: false, lift: HDRLift::Off, is_drawn: false, recipe: HDRRecipe::OTHERS,
            glow: HDRGlow::default(), is_held: false, is_smooth: false, room: FilmRoom::Bright, grain: FilmGrain::Off, upscales: false, quiets: false, is_left_alone: false,
            is_lying: false, is_quiet: false,
        }
    }
}

impl Wish {
    pub fn is_empty(&self) -> bool { self.sizes.is_empty() && self.effect.is_none() && self.colours.are_plain() }
    pub fn names(&self) -> &[String] { self.sizes.last().map_or(&[], Vec::as_slice) }

    /// Stored again, a film always has ten bits. What the system has for pictures in between and for enlarging only takes eight.
    pub fn bits(&self, film: Film) -> i64 {
        let takes_eight = |name: &String| name == Shaders::BETWEEN_PICTURES || name == "Apple upscaler";
        if film.is_redrawn && !self.sizes.iter().flatten().any(takes_eight) { 10 } else { film.bits }
    }

    /// Another way to treat Dolby Vision begins afresh, and so do a layer for HDR and pictures with more or fewer bits.
    pub fn begins_afresh(&self, shown: &Wish, film: Film) -> bool {
        let is_end = |lift| lift == HDRLift::Off || lift == HDRLift::Release;
        let changes_layer = self.lift != shown.lift && (is_end(self.lift) || is_end(shown.lift));
        self.dolby != shown.dolby || changes_layer || self.bits(film) != shown.bits(film) || self.is_empty()
    }

    /// What the viewer is told as soon as this is wanted, before the first picture is drawn.
    pub fn first_state(&self, film: Film) -> PictureState {
        if self.is_lying { return PictureState::Elsewhere(tr!("This video is stored turned, and only Apple’s own picture sets it upright. So it shows as it was made.")) }
        if self.is_empty() { return if self.is_left_alone { PictureState::LeftAlone { hdr: film.is_hdr() } } else { PictureState::Plain } }
        if self.names().is_empty() && self.effect.is_none() { PictureState::Plain } else { PictureState::Preparing(self.names().to_vec()) }
    }

    /// What is done without anybody's wish goes by without a word.
    pub fn tells(&self, next: PictureState) -> PictureState {
        match next {
            PictureState::Preparing(_) | PictureState::Working(_) | PictureState::Lighter(_) | PictureState::TooMuch if self.is_quiet => PictureState::Plain,
            next => next,
        }
    }

    /// For the statistics.
    /// - `chain`: the shaders that are drawn now.
    /// - `lifted_to`: how many times as bright as white its lights get.
    pub fn words(&self, chain: &[String], lifted_to: f64) -> String {
        let mut names: Vec<String> = chain.iter().map(|file| Shaders::name(file)).collect();
        match self.lift {
            HDRLift::Off => {}
            HDRLift::Release => names.push(self.recipe.words().to_owned()),
            _ => names.push(tr!("HDR, up to %@ times as bright as white", dates::decimals(lifted_to, 1, 1))),
        }
        if self.room != FilmRoom::Bright { names.push(self.room.name()) }
        if self.grain != FilmGrain::Off { names.push(tr!("Film grain")) }
        if !names.is_empty() { return names.join(", ") }
        match self.effect {
            None => tr!("Sharp sizing"),
            Some(effect) => Shaders::EFFECTS.get(effect).map_or_else(|| tr!("Colours"), |name| (*name).to_owned()),
        }
    }
}

/// What is used, next to what was wanted.
/// - `upscales_instead`: pictures in between gave way to PPlay's network for anime.
pub fn state_of(names: &[String], shown: &Wish, upscales_instead: bool) -> PictureState {
    if !upscales_instead { return if names == shown.names() { PictureState::Working(names.to_vec()) } else { PictureState::Lighter(names.to_vec()) } }
    let without = |names: &[String]| -> Vec<String> { names.iter().filter(|name| *name != Shaders::BETWEEN_PICTURES).cloned().collect() };
    let rest = without(names);
    if rest == without(shown.names()) { PictureState::WithoutBetweens(rest) } else { PictureState::Lighter(rest) }
}

/// How many dots the film had, and its place on the screen, when pictures in between turned out too much beside PPlay's network for anime. With that it has
/// only its own since then, also when it is opened once more. What only heat ended gets another chance after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnOnly { pub film: i64, pub screen: f64, pub is_hot: bool }

impl OwnOnly {
    /// Pictures in between get another chance when the switch is turned, when there is clearly less to do for each, when it was only the heat, and once all of
    /// it should stay anyway.
    pub fn may_fill_again(&self, next: &Wish, shown: &Wish, film: Film, size: Size) -> bool {
        !PictureSettings::smooths_motion() || next.keeps_size && !shown.keeps_size || film.width * film.height < self.film
            || size.w * size.h < self.screen * 0.75 || self.is_hot && !Surroundings::now().is_hot
    }
}

/// Why the drawing stopped by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawingFault {
    /// No pictures came for a while, for example because the film was moved. That passes.
    NoPictures,
    TooWarm,
    TooSlow,
    /// One of the shaders can't be translated.
    Broken,
    /// More than the graphics chip has room for.
    TooLarge,
    Other,
}

/// What follows from that. The film goes on without what was drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AfterFault {
    pub state: Option<PictureState>,
    pub notice: Option<String>,
    /// The notice is only for the first time in a film, until the look changes.
    pub is_told_once: bool,
    pub tries_again: Option<Duration>,
}

impl DrawingFault {
    /// Where no pictures came, the last one would lie over a film that goes on.
    pub fn fades(self) -> bool { matches!(self, DrawingFault::TooWarm | DrawingFault::TooSlow) }

    /// - `has_shaders`: some were drawn.
    /// - `retries`: how often it was tried again within the last two minutes. One that went well for longer has nothing to do with the next fault, and a
    ///   long film can have several.
    pub fn after(self, shown: &Wish, has_shaders: bool, retries: u32) -> AfterFault {
        let has_shaders = has_shaders && !shown.is_quiet;
        if self == DrawingFault::NoPictures && retries < 3 {
            return AfterFault { tries_again: Some(Duration::from_secs(2 * (retries as u64 + 1))), ..AfterFault::default() };
        }
        // Whoever wants it anyway is told when even that isn't possible.
        if self != DrawingFault::TooWarm && !shown.keeps_size && !matches!(self, DrawingFault::Broken | DrawingFault::TooLarge) {
            let notice = has_shaders.then(|| tr!("This was too much work for this device, so the film plays as it was made. Under Picture you can keep it on anyway."));
            return AfterFault { state: Some(PictureState::TooMuch), notice, is_told_once: true, tries_again: None };
        }
        let words = match self {
            DrawingFault::TooWarm => tr!("Shaders are off while this device cools down."),
            DrawingFault::Broken => tr!("One of these shaders doesn’t work, so the film plays without them."),
            DrawingFault::TooLarge => tr!("Together these shaders need more memory than there is for this film."),
            _ => tr!("This device can’t draw these shaders for this film at all, so it plays as it was made."),
        };
        AfterFault { notice: has_shaders.then(|| words.clone()), state: Some(PictureState::Stopped(words)), ..AfterFault::default() }
    }

    /// Once a full translation found which of them it is. `problem` is a sentence of the engine's.
    pub fn broken_words(file: &str, problem: &str) -> String { tr!("%@ doesn’t work. %@", Shaders::name(file), tr_known(problem)) }
}

/// What became of Dolby Vision's second layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SecondEnd { #[default] Nothing, Slow, Broken }

impl SecondEnd {
    /// What becomes of the second layer, for the statistics, or `None` when there is none.
    /// - `adds`: what it takes for a picture, while it is added.
    pub fn words(self, adds: Option<f64>, film: Film) -> Option<String> {
        if let Some(milliseconds) = adds { return Some(tr!("Added, %@ ms a picture", format!("{milliseconds:.1}"))) }
        if film.dolby_profile != 7 { return None }
        match self {
            SecondEnd::Slow => Some(tr!("Left out, too much for this device")),
            SecondEnd::Broken => Some(tr!("Left out, this device can’t add it")),
            SecondEnd::Nothing => None,
        }
    }
}

/// The rules by which a film is drawn. Ask on the window's thread.
#[derive(Clone, Copy)]
pub struct FilmEffects<'a> {
    pub film: Film,
    pub fps: f64,
    pub megabits: f64,
    pub look: &'a PictureLook,
    pub known: KnownTitle<'a>,
    /// How many dots of the screen there are to a point.
    pub scale: f64,
    /// Whether the screen can show HDR.
    pub shows_hdr: bool,
    /// HDR can't be sized here any more.
    pub second_end: SecondEnd,
}

impl<'a> FilmEffects<'a> {
    pub fn new(film: Film, fps: f64, megabits: f64, look: &'a PictureLook) -> FilmEffects<'a> {
        FilmEffects { film, fps, megabits, look, known: KnownTitle::default(), scale: 1.0, shows_hdr: PictureDisplay::shows_hdr(), second_end: SecondEnd::Nothing }
    }

    /// - `size`: the film's place on the screen, in points.
    pub fn wish(&self, size: Size) -> Wish { self.wish_in(size, PictureSettings::room(), PictureSettings::grain()) }

    pub fn wish_in(&self, size: Size, room: FilmRoom, grain: FilmGrain) -> Wish {
        let (film, look) = (self.film, self.look);
        let (preset, saves_power) = (look.preset.unwrap_or_else(PictureSettings::preset), Surroundings::now().saves_power);
        let noise: Vec<String> = if look.reduces_noise { vec![Shaders::LESS_NOISE.to_owned()] } else { vec![] };
        let mut wish = Wish { colours: look.colours, keeps_size: !PictureSettings::eases_off(), ..Wish::default() };
        let betweens = PictureSettings::smooths_motion() && !film.is_hdr() && engine().can(Shaders::BETWEEN_PICTURES, film.width, film.height, film.bits);
        // PPlay's network for anime goes before the viewer's own shaders, where there is time for it.
        let upscales = self.upscales_anime() && self.planned(preset, size, betweens).last().is_some_and(|names| names.iter().any(|name| Shaders::is_for_anime(name)));
        let own = look.own_shaders();
        let has_own = own.is_some();
        wish.upscales = upscales;
        if let Some(files) = own.filter(|_| !upscales) {
            let usable: Vec<String> = files.iter().filter(|file| effect(file).is_none() && Shaders::problem(file).is_none()).cloned().collect();
            if film.is_hdr() && usable.is_empty() { wish.effect = files.iter().find_map(|file| effect(file)) }
            if !usable.is_empty() {
                let first = betweens.then(|| Shaders::BETWEEN_PICTURES.to_owned());
                wish.sizes = ShaderSet::ladder(&usable).into_iter().map(|names| first.iter().chain(&noise).cloned().chain(names).collect()).collect();
            }
        } else if PicturePlan::may_touch_film(film) {
            wish.sizes = self.planned(preset, size, betweens);
            for names in &mut wish.sizes {
                let first = usize::from(names.first().is_some_and(|name| name == Shaders::BETWEEN_PICTURES));
                names.splice(first..first, noise.iter().cloned());
            }
            wish.is_quiet = preset == PicturePreset::Plain && noise.is_empty() && !upscales;
            if preset == PicturePreset::Plain && !noise.is_empty() && !upscales { wish.sizes = vec![noise.clone()] }
        } else {
            wish.is_left_alone = preset != PicturePreset::Plain;
        }
        if wish.sizes.is_empty() && !noise.is_empty() { wish.sizes = vec![noise.clone()] }
        // There the film keeps its own brightness and all that it says about it.
        if film.is_hdr() && !noise.is_empty() && wish.sizes == [noise.as_slice()] && wish.effect.is_none() && wish.colours.are_plain()
            && self.second_end == SecondEnd::Nothing && (self.shrinks(size) || self.grows_hdr(size)) {
            wish.sizes = vec![];
            wish.quiets = true;
            wish.is_left_alone = false;
        }
        if !film.is_hdr() && wish.sizes.is_empty() && wish.colours.are_plain() && !has_own && preset != PicturePreset::Saver && (self.shrinks(size) || self.grows(size)) {
            wish.sizes = vec![vec![]];
            wish.is_quiet = true;
            wish.is_left_alone = false;
        }
        if film.is_hdr() && wish.sizes.is_empty() && wish.effect.is_none() && !wish.colours.are_plain() { wish.effect = Some(Shaders::EFFECTS.len()) }
        // Colours of an ordinary film are changed while it is drawn, whatever else is done to it.
        if !film.is_hdr() && wish.sizes.is_empty() && !wish.colours.are_plain() { wish.sizes = vec![vec![]] }
        // Of a title that nobody knows, only the viewer's preset says that it is drawn. That counts here while the network for anime draws it.
        wish.is_drawn = self.known.is_anime == Some(true) || self.known.is_drawn == Some(true) || upscales;
        if !film.is_hdr() && self.shows_hdr {
            wish.lift = look.lifted(saves_power);
            if wish.lift != HDRLift::Off {
                wish.glow = look.glow.unwrap_or_else(PictureSettings::glow);
                if wish.lift == HDRLift::Release { wish.recipe = HDRRecipe::best(self.known.imdb, self.known.is_anime == Some(true)).with(wish.glow) }
                if wish.sizes.is_empty() { wish.sizes = vec![vec![]] }
            }
        }
        let has_television = PictureDisplay::has_television();
        // The way of releases brings its own. A television has the contrast that was set there.
        if !film.is_hdr() && wish.lift != HDRLift::Release && !has_television && !saves_power {
            // The usual one is no reason to draw a film that is left alone because it has too many pictures a second, or to save power.
            let has_time = !wish.sizes.is_empty() || self.fps < 31.0 && preset != PicturePreset::Saver;
            if room != FilmRoom::USUAL || has_time && !PictureDisplay::is_reference() { wish.room = room }
            if wish.room != FilmRoom::Bright && wish.sizes.is_empty() { (wish.sizes, wish.is_quiet) = (vec![vec![]], true) }
        }
        let is_anime = wish.is_drawn || preset.kind().unwrap_or(Kind::Film) != Kind::Film;
        // What is drawn never had any.
        if grain != FilmGrain::Off && !film.is_hdr() && !is_anime && !has_television && !saves_power {
            wish.grain = grain;
            if wish.sizes.is_empty() { wish.sizes = vec![vec![]] }
        }
        wish.is_held = !film.is_hdr() && !wish.is_empty() && (is_anime || wish.names().iter().any(|name| name.starts_with("Anime4K") && !noise.contains(name)));
        // Not for who wants a film exactly as it is, nor after a step of the presets that does the same.
        wish.is_smooth = !film.is_hdr() && film.bits <= 8 && !wish.is_empty() && PictureSettings::steps().bands != Some(Bands::Off.raw())
            && (preset != PicturePreset::Cinema || has_own) && !wish.names().iter().any(|name| name.starts_with("Deband"));
        if film.dolby_profile > 0 && !wish.is_empty() {
            let mode = PictureSettings::dolby();
            wish.dolby = Some(if !wish.colours.are_plain() && mode != DolbyMode::Hdr { DolbyMode::Rebuilt } else { mode });
        }
        // What draws a film gets its pictures as they are stored, and only the system's own layer turns them.
        if film.is_turned {
            let is_asked = !wish.is_quiet || !wish.colours.are_plain() || wish.lift != HDRLift::Off;
            return Wish { is_left_alone: wish.is_left_alone, is_lying: is_asked && (!wish.is_empty() || wish.quiets), ..Wish::default() };
        }
        wish
    }

    /// Whether this film has more dots than its place on the screen, such as one in 4K, and is made smaller here. The plain way does that softly: of the
    /// finest detail that the screen can show, about a tenth is lost, and PPlay's way keeps nearly all of it.
    pub fn shrinks(&self, size: Size) -> bool {
        let by = self.grown(size);
        by > 0.4 && by < 0.99 && (!self.film.is_hdr() || PictureSettings::sharpens_hdr()) && self.has_time_for(size)
    }

    /// Whether this ordinary film is made a little larger here, by less than the networks begin with. The plain
    /// way is at its softest there: in 1080p, 1.09 times larger, a film loses 0.11 of 10 (ColorVideoVDP, eight films).
    fn grows(&self, size: Size) -> bool { !self.film.is_hdr() && self.film.width > 0 && self.grown(size) > 1.01 && self.has_time_for(size) }

    fn grown(&self, size: Size) -> f64 { if self.film.width > 0 { size.w * self.scale / self.film.width as f64 } else { 0.0 } }

    fn has_time_for(&self, size: Size) -> bool {
        let now = Surroundings::now();
        !now.saves_power && !now.has_television && FilmEffects::has_time(self.fps, self.film.is_hdr(), size.w * self.scale * size.h * self.scale, now.speed)
    }

    /// Whether a graphics chip sizes films with this many pictures a second in less than two fifths of the time. An M1 Pro takes 3.6 to 4 ms for
    /// 3.3 million dots while it runs slowly to save power. Every chip has the time up to 30 pictures. Ordinary films stay as they are above that:
    /// what draws those left out one of a hundred pictures at 60 a second on an M1 Pro, and HDR goes another way that left out nearly none.
    /// A film in HDR on a screen with more dots than 4K takes several times as long, so there it depends on the chip.
    pub fn has_time(fps: f64, is_hdr: bool, dots: f64, speed: f64) -> bool {
        fps < 31.0 && !(is_hdr && dots > 9e6) || is_hdr && fps < 61.0 && 0.9 * dots / 1e6 / speed.max(0.05) < 400.0 / if fps > 0.0 { fps } else { 24.0 }
    }

    /// Whether this film in HDR is made larger here, or has as many dots as its place already. The plain way does that softly, and colour, of which such
    /// films have very little, even more so: between 0.02 and 0.8 of 10 at most sizes, more in drawn films (30 December, real masters).
    pub fn grows_hdr(&self, size: Size) -> bool { self.film.is_hdr() && PictureSettings::sharpens_hdr() && self.grown(size) >= 0.99 && self.has_time_for(size) }

    /// Whether PPlay's network does that. It learned from ordinary films, and one trained on
    /// HDR was hardly closer (0.07 dB).
    pub fn enlarges_hdr(&self, size: Size) -> bool {
        self.grows_hdr(size) && self.film.width < 3000 && self.fps < 31.0
            && engine().can("Neural engine ArtCNN_C4F16_Film", self.film.width, self.film.height, 10) && self.grown(size) >= 1.05
    }

    /// Whether the viewer wants that for this film, and it is one that the network can take.
    fn upscales_anime(&self) -> bool { self.look.wants_upscaling(self.known.is_anime == Some(true)) && Shaders::can_upscale_anime(self.film) }

    fn planned(&self, preset: PicturePreset, size: Size, betweens: bool) -> Vec<Vec<String>> {
        let (film, engine) = (self.film, engine());
        let source = Source {
            width: film.width, height: film.height, bits: film.bits, fps: if self.fps > 0.0 { self.fps } else { 24.0 }, megabits: self.megabits,
            kind: self.look.kind(self.known), hdr: film.is_hdr(), dense: film.is_dense(),
        };
        let mut display = PictureDisplay::now();
        (display.width, display.height) = (size.w * self.scale, size.h * self.scale);
        display.has_extras = true;
        let can = |stage| engine.can(stage, film.width, film.height, film.bits);
        if can("Neural engine ArtCNN_C4F32") { display.neural = engine.engine_speed() }
        let mut steps = PictureSettings::steps();
        if steps.luma == Some(Luma::Apple) && !can("Apple upscaler") || steps.luma == Some(Luma::Model) && !can("Neural model") { steps.luma = None }
        let wants = Wants { steps, fills_in: betweens, upscales_anime: self.upscales_anime(), lines: PictureSettings::anime_lines() };
        let ladder: Vec<Vec<String>> = PicturePlan::make(preset, &source, &display, wants).ladder().iter().map(PicturePlan::shaders).collect();
        if ladder.last().is_some_and(|names| !names.is_empty()) { return ladder }
        // The plain way enlarges a little softly. Drawing it here is sharper, and only worth the work where it shows. RAVU keeps slanted
        // edges smooth, for next to no more work than the plain way, which takes over where it is too much.
        if PicturePlan::enlarges(&source, &display) <= 1.25 || display.saves_power || preset == PicturePreset::Saver { return vec![] }
        // PPlay's own network comes closer still, where the neural engine has time for it.
        let (ravu, best) = (PicturePlan { luma: Luma::Ravu, ..PicturePlan::default() }, PicturePlan { luma: Luma::Film, ..PicturePlan::default() });
        let fits = display.neural > 0.0 && best.cost(&source, &display) <= PicturePlan::allowance(&source, &display, false);
        let mut all = vec![vec![], ravu.shaders()];
        if fits { all.push(best.shaders()) }
        all
    }

    /// The viewer's shaders that can't be drawn here, with what to tell them once in a film. Those that are gone are among them.
    pub fn unused(&self) -> Vec<(String, String)> {
        let files = self.look.own_shaders().unwrap_or_default();
        files.into_iter().filter(|file| effect(file).is_none()).filter_map(|file| {
            let words = tr!("%@ isn’t used. %@", Shaders::name(&file), Shaders::problem(&file)?.words);
            Some((file, words))
        }).collect()
    }

    /// How many times as much of light's finest detail colour gets as usual. Compression takes the finest colour first, so a film with few bits has the most
    /// to gain, and one with many the most to lose. What is best for how many bits was measured with films whose originals are known.
    pub fn colour_detail(film: Film, fps: f64, megabits: f64) -> f64 {
        if megabits <= 0.0 || film.width <= 0 || film.height <= 0 { return 1.0 }
        // For each dot of each picture. H.264 needs more bits to come as far, and so does a film with fewer dots.
        let mut bits = megabits * 1e6 / ((film.width * film.height) as f64 * if fps > 0.0 { fps } else { 24.0 }.max(10.0));
        if !film.is_dense() { bits *= 0.6 }
        if film.width < 3000 { bits /= 1.5 }
        // An ordinary film loses nothing by it until it has twice as many.
        let (most, few, many): (f64, f64, f64) = if film.is_hdr() { (2.3, 0.15, 0.38) } else { (3.0, 0.36, 0.8) };
        1.0 + (most - 1.0) * ((many / bits).log2() / (many / few).log2()).clamp(0.0, 1.0)
    }

    /// What it takes to make an HDR film as large as the screen, for the statistics.
    /// - `network`: what PPlay's network took for a picture, or 0 without it.
    pub fn sizing_words(quiets: bool, has_full_colour: bool, network: f64, milliseconds: f64) -> String {
        let quiet = if quiets { tr!("Less noise") + ", " } else { String::new() };
        let network = if network > 0.0 { format!("{network:.1} + ") } else { String::new() };
        format!("{quiet}{}{}{network}{milliseconds:.1} ms", tr!("Sharp sizing"), if has_full_colour { ", 4:4:4, " } else { ", 4:2:0, " })
    }

    /// The player couldn't do what was asked for a film in Dolby Vision.
    pub fn dolby_notice(mode: DolbyMode) -> Option<String> {
        match mode {
            // Only news to someone who asked for it.
            DolbyMode::Own if PictureSettings::picked_dolby() == Some(DolbyMode::Own) =>
                Some(tr!("The film’s Dolby Vision data can’t be used here, so only its edges are sharper.")),
            DolbyMode::Rebuilt => Some(tr!("Dolby Vision can’t be made for this here. The film shows in HDR.")),
            _ => None,
        }
    }
}

/// Which of the engine's own effects for HDR this is.
fn effect(file: &str) -> Option<usize> { Shaders::EFFECTS.iter().position(|name| *name == file) }
