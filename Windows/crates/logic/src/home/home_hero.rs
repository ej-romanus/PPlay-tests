//! The featured title on its card, with what can be done with it.

use super::HomeFeatured;
use crate::core::{Core, PosterShape, listed};
use crate::library::Keeping;
use crate::look::Measures;
use pplay_base::{Settings, tr};
use pplay_draw::{Rect, Unit, unit};
use std::cell::RefCell;
use std::time::Duration;

/// The featured title on its card. The rest of the card leads to its page.
pub struct HomeHero;

thread_local! { static SCORES: RefCell<Option<HeroScores>> = const { RefCell::new(None) }; }

impl HomeHero {
    pub fn inset(measures: &Measures) -> f64 { measures.home_inset() }

    /// Of the words.
    pub fn width(measures: &Measures) -> f64 {
        let width = measures.home_card() - 2.0 * measures.home_inset();
        if measures.is_home_card_tall() { width } else { width.min(470.0) }
    }

    /// Of the title's name.
    pub fn size(measures: &Measures) -> f64 {
        if measures.is_home_card_tall() { return 44.0 }
        match measures.home_hero() { high if high < 330.0 => 36.0, high if high < 420.0 => 48.0, _ => 66.0 }
    }

    /// A low card and a phone's have no room for it. The title's own page has all of it.
    pub fn has_story(measures: &Measures) -> bool { !measures.is_home_card_tall() && measures.home_hero() >= 420.0 }

    pub fn anchor(measures: &Measures) -> Unit {
        if measures.has_wide_hero() { unit(0.7, 0.0) } else { unit(0.5, if measures.is_home_card_tall() { 0.2 } else { 0.26 }) }
    }

    /// What Metacritic said, so that a card has it from its first picture on. One that came later would push the other facts aside.
    pub fn score(id: &str) -> Option<String> { SCORES.with_borrow_mut(|scores| scores.get_or_insert_with(HeroScores::saved).of(id).map(str::to_owned)) }

    pub fn keep_score(score: &str, id: &str) {
        SCORES.with_borrow_mut(|scores| {
            let scores = scores.get_or_insert_with(HeroScores::saved);
            if scores.keep(score, id) { Settings::set_json(HeroScores::KEY, &scores.kept) }
        })
    }

    /// What the button for the library says: on it, for the screen reader, and what it would do there.
    pub fn library_words(featured: &HomeFeatured) -> (String, String, String) {
        if featured.in_library() {
            (tr!("In library"), tr!("In your library"), tr!("Removes it from your library"))
        } else {
            (tr!("Library"), tr!("Add to library"), String::new())
        }
    }

    /// Into the library, or out of it. True if it was kept, which one feels.
    /// - `area`: where its picture is in the window.
    pub fn keep(featured: &HomeFeatured, area: Option<Rect>, core: &'static Core) -> bool {
        let title = listed(&featured.title, PosterShape::default());
        if featured.in_library() {
            Keeping::shared().remove(title, None, core);
            return false;
        }
        Keeping::shared().keep(title, area, Duration::ZERO, None, core);
        true
    }

    /// Two buttons over the whole width: halves, unless one of them needs more. The library has the rest, not the most of it.
    /// - `main`, `other`: how wide they want to be. Gives how wide the main one is, and `None` where both don't fit, and another way takes its place.
    pub fn main_first(width: f64, main: f64, other: f64) -> Option<f64> {
        const GAP: f64 = HomeHero::BETWEEN_BUTTONS;
        if main + other + GAP > width { return None }
        Some(main.max(((width - GAP) / 2.0).min(width - GAP - other)))
    }

    pub const BETWEEN_BUTTONS: f64 = 8.0;
    pub const BUTTON: f64 = 46.0;
}

/// The scores of the titles that stood at the top of Home, the last ones at the end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeroScores {
    /// An id and its score.
    kept: Vec<Vec<String>>,
}

impl HeroScores {
    pub const KEY: &'static str = "HeroScores";
    const MOST: usize = 40;

    pub fn saved() -> HeroScores { HeroScores { kept: Settings::json(HeroScores::KEY).unwrap_or_default() } }

    pub fn of(&self, id: &str) -> Option<&str> { self.kept.iter().rev().find(|one| one.len() == 2 && one[0] == id).map(|one| one[1].as_str()) }

    /// False if it was known.
    pub fn keep(&mut self, score: &str, id: &str) -> bool {
        if self.of(id) == Some(score) { return false }
        self.kept.retain(|one| one.first().is_none_or(|known| known != id));
        self.kept.push(vec![id.into(), score.into()]);
        self.kept.drain(..self.kept.len().saturating_sub(HeroScores::MOST));
        true
    }
}
