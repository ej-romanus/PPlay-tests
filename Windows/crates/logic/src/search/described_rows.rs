//! What the search page offers to ask or to describe.

use super::Surprise;
use crate::core::Core;
use crate::home::{Dice, HomePlan};
use crate::shell::TitleRef;
use crate::taste::TasteKeeper;
use crate::title::{AlikeTitle, PopularLists};
use pplay_base::{Date, Signal, blocking, spawn, tr, untracked};
use std::rc::Rc;

/// The films and series that fit what the viewer described, each kind in a row of its own.
pub struct DescribedRows;

impl DescribedRows {
    /// - `left_out`: a word of the description that nothing here goes by.
    pub fn remark(left_out: &str) -> String { tr!("Without “%@”, which PPlay doesn’t know", left_out) }
}

/// Shows that one can describe something too, or have a title picked.
pub struct DescribeStrip {
    pub picking: Signal<bool>,
    pub has_failed: Signal<bool>,
}

impl Default for DescribeStrip { fn default() -> DescribeStrip { DescribeStrip { picking: Signal::new(false), has_failed: Signal::new(false) } } }

impl DescribeStrip {
    /// `Wished` understands them in every language, and the tests make sure of it.
    pub fn examples() -> [String; 20] {
        [
            tr!("Feel-good films"), tr!("Korean thrillers"), tr!("90s comedies"), tr!("Films under 90 minutes"), tr!("Scary films from the 80s"),
            tr!("British crime series"), tr!("Hidden gems"), tr!("Films about time travel"), tr!("Oscar-winning dramas"), tr!("Nordic crime series"),
            tr!("Sci-fi series"), tr!("Films with robots"), tr!("French comedies"), tr!("Heist films"), tr!("Best documentaries"), tr!("Animated family films"),
            tr!("Spy films"), tr!("Classic westerns"), tr!("Japanese films"), tr!("New horror films"),
        ]
    }

    /// `Question` understands these.
    pub fn questions() -> [String; 6] {
        [
            tr!("Highest rated films on Metacritic"), tr!("Longest films ever"), tr!("Films with the most Oscars"), tr!("Best films by Christopher Nolan"),
            tr!("Highest grossing films"), tr!("Best series on IMDb"),
        ]
    }

    /// Others every day.
    /// - `day`: as "2026-12-26".
    pub fn offered(day: &str) -> Vec<String> {
        let mut dice = Dice::new(&format!("{day}/examples"));
        let (mut questions, mut others) = (DescribeStrip::questions(), DescribeStrip::examples());
        dice.shuffle(&mut questions);
        dice.shuffle(&mut others);
        questions.into_iter().zip(others).take(3).flat_map(|(question, other)| [question, other]).collect()
    }

    pub fn offered_today() -> Vec<String> { DescribeStrip::offered(&Date::now().iso_day()) }

    /// What is on the button.
    pub fn pick_words(&self) -> String { if self.has_failed.get() { tr!("Nothing to pick from") } else { tr!("Pick for me") } }

    /// Goes on when the page goes away.
    pub fn pick(self: &Rc<DescribeStrip>, core: &'static Core, open: impl FnOnce(TitleRef) + 'static) {
        if self.picking.peek() { return }
        self.picking.set(true);
        let (strip, seen) = (self.clone(), untracked(|| core.seen_titles()));
        spawn(async move {
            let taste = TasteKeeper::shared().now(core).await;
            let listed = PopularLists::shared().titles(&HomePlan::usual(None)).await.unwrap_or_default();
            let title = blocking(move || {
                let all = AlikeTitle::once_of(listed.iter().chain(&taste.table.titles));
                Surprise::pick(&all, &taste, &seen, &Date::now().iso_day(), &mut Dice::by_chance()).map(AlikeTitle::as_poster)
            }).await;
            strip.picking.set(false);
            strip.has_failed.set(title.is_none());
            if let Some(title) = title { open(TitleRef::from(&title)) }
        });
    }
}
