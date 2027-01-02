//! How "Like HDR releases" turns an ordinary film into HDR.

use super::HDRGlow;
use base64::Engine;
use pplay_base::places;
use rustc_hash::FxHashMap;
use serde::Deserialize;
use std::sync::{Arc, LazyLock};

/// Whom it was found for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeKind { Title, Studio, Anime, Others }

/// The gamma of the screen a film was made for, and how many times as bright each tone gets. The figures come from films that are sold in both ways, see
/// scripts/models/hdr.
#[derive(Clone, Debug, PartialEq)]
pub struct HDRRecipe {
    pub kind: RecipeKind,
    pub gamma: f32,
    pub base: f32,
    pub shade: f32,
    pub foot: f32,
    pub white: f32,
    pub power: f32,
    /// What is left to a title's own colours, as the engine takes it: how many times as bright red, green and blue get on top.
    pub tints: Option<Arc<[u8]>>,
}

const TINTS: usize = 13 * 13 * 13 * 3;

impl HDRRecipe {
    /// Anime is put into HDR as it is, with white at 100 nits, as a usual screen shows it.
    pub const ANIME: HDRRecipe = HDRRecipe { kind: RecipeKind::Anime, gamma: 2.2, base: 1.0, shade: 0.0, foot: 1.0, white: 0.0, power: 1.0, tints: None };
    /// Nearly all others, drawn or filmed, follow one curve closely: 1.5 to 2 times as bright up to the middle tones, and four to five times in white.
    pub const OTHERS: HDRRecipe = HDRRecipe { kind: RecipeKind::Others, gamma: 2.4, base: 1.157, shade: 0.128, foot: 0.077, white: 3.22, power: 3.76, tints: None };

    /// For titles whose two versions were compared, by their number at IMDb. Nothing in an ordinary film tells what was done to its HDR version, so
    /// only the comparison helps with those that went their own way. Where several films of one studio agree, the list also has others of its films.
    ///
    /// The list takes a few milliseconds to read, so the player asks for it once in `blocking` before a film begins (`HDRRecipe::prepare`).
    pub fn titles() -> &'static FxHashMap<String, HDRRecipe> {
        static TITLES: LazyLock<FxHashMap<String, HDRRecipe>> = LazyLock::new(|| HDRRecipe::read(&places::resource("HDRRecipes.json").unwrap_or_default()));
        &TITLES
    }

    pub fn prepare() { HDRRecipe::titles(); }

    /// The one that comes closest to the real HDR version, as far as anyone knows.
    pub fn best(imdb: Option<&str>, is_anime: bool) -> HDRRecipe { HDRRecipe::best_of(imdb, is_anime, HDRRecipe::titles()) }

    pub fn best_of(imdb: Option<&str>, is_anime: bool, titles: &FxHashMap<String, HDRRecipe>) -> HDRRecipe {
        imdb.and_then(|imdb| titles.get(imdb)).cloned().unwrap_or(if is_anime { HDRRecipe::ANIME } else { HDRRecipe::OTHERS })
    }

    /// A list of titles, each with its six figures in the order they have here. One that no film could have is left out.
    pub fn read(list: &[u8]) -> FxHashMap<String, HDRRecipe> {
        #[derive(Deserialize)]
        struct Entry<'a> { imdb: String, recipe: Option<Vec<f32>>, studio: Option<bool>, #[serde(borrow)] tints: Option<std::borrow::Cow<'a, str>> }
        let entries: Vec<Entry> = serde_json::from_slice(list).unwrap_or_default();
        entries.into_iter().filter_map(|entry| {
            let [gamma, base, shade, foot, white, power] = entry.recipe?[..] else { return None };
            let tints = entry.tints.and_then(|tints| base64::prelude::BASE64_STANDARD.decode(tints.as_bytes()).ok()).filter(|tints| tints.len() == TINTS);
            let kind = if entry.studio == Some(true) { RecipeKind::Studio } else { RecipeKind::Title };
            let recipe = HDRRecipe { kind, gamma, base, shade, foot, white, power, tints: tints.map(Into::into) };
            recipe.is_sound().then_some((entry.imdb, recipe))
        }).collect()
    }

    /// The light of a tone from 0 to 1, where 1 is 100 nits.
    pub fn light(&self, tone: f32) -> f32 { tone.powf(self.gamma) * (self.base + self.shade / (tone + self.foot) + self.white * tone.powf(self.power)) }

    /// Brighter stays brighter, and white is neither dimmer than half of ordinary white nor beyond 1,000 nits.
    pub fn is_sound(&self) -> bool {
        if !((1.8..=3.0).contains(&self.gamma) && self.foot > 0.0 && self.power >= 1.0) { return false }
        let mut last = self.light(0.0);
        for step in 1..=64 {
            let next = self.light(step as f32 / 64.0);
            if !(last <= next) { return false }
            last = next;
        }
        (0.5..=10.0).contains(&last)
    }

    /// As bright as the viewer wants it. Where that would go beyond 1,000 nits, or make something bright darker than what is around it, it goes as
    /// far as it can.
    pub fn with(&self, glow: HDRGlow) -> HDRRecipe {
        if glow.is_plain() { return self.clone() }
        for part in (1..=10).rev().map(|part| part as f64 / 10.0) {
            let (all, lights) = (HDRGlow::times(glow.brightness).powf(part) as f32, HDRGlow::times(glow.highlights).powf(part) as f32);
            let mut next = self.clone();
            // White gets that much brighter, and darker tones less and less.
            let more = self.light(1.0) * (lights - 1.0);
            if self.white == 0.0 && more > 0.0 { next.power = 4.0 }
            (next.base, next.shade, next.white) = (self.base * all, self.shade * all, (self.white + more) * all);
            if next.is_sound() { return next }
        }
        self.clone()
    }

    /// For the statistics.
    pub fn words(&self) -> &'static str {
        match self.kind {
            RecipeKind::Title => "HDR like this title’s own release",
            RecipeKind::Studio => "HDR like other releases of its studio",
            RecipeKind::Anime => "HDR like releases of anime",
            RecipeKind::Others => "HDR like releases",
        }
    }
}
