//! What "Pick for me" picks from, and what runs past before it stops.

use super::Seen;
use crate::core::KeptTitle;
use crate::home::Dice;
use crate::look::Measures;
use pplay_base::tr;
use pplay_draw::{Size, size};
use rustc_hash::FxHashSet;
use std::cell::RefCell;

/// What "Pick for me" picks from, and what runs past before it stops. Apart from the view, so that it can be tested.
#[derive(Clone, Debug, PartialEq)]
pub struct Reel {
    /// The ones the viewer hasn't begun.
    pub titles: Vec<KeptTitle>,
}

// The last one, also after the page was closed.
thread_local! { static LAST: RefCell<Option<String>> = const { RefCell::new(None) }; }

impl Reel {
    /// So many posters are in a run, with the one it stops on.
    pub const LENGTH: usize = 14;
    /// How far it goes past the winner.
    pub const PAST: f64 = 8.0;
    /// Between two posters.
    pub const GAP: f64 = 10.0;
    /// The column has to be on screen in its first place before it can leave it, in seconds.
    pub const REST: f64 = 0.03;

    pub fn new(titles: &[KeptTitle]) -> Reel { Reel { titles: titles.iter().filter(|title| title.seen() == Seen::NotStarted).cloned().collect() } }

    /// Any of them, but not the same one twice in a row.
    pub fn winner(&self, last: Option<&str>, dice: &mut Dice) -> Option<&KeptTitle> {
        let others: Vec<&KeptTitle> = self.titles.iter().filter(|title| Some(title.id.as_str()) != last).collect();
        dice.pick(&others).or(self.titles.first())
    }

    /// The same, for the page, which remembers the last one.
    pub fn next_winner(&self, dice: &mut Dice) -> Option<&KeptTitle> {
        let next = self.winner(LAST.with_borrow(Clone::clone).as_deref(), dice)?;
        LAST.set(Some(next.id.clone()));
        Some(next)
    }

    /// Whose pictures a run asks for: the winner, then those that can be shown at once, and then others.
    pub fn candidates<'a>(&'a self, winner: &'a KeptTitle, is_there: impl Fn(&KeptTitle) -> bool, dice: &mut Dice) -> Vec<&'a KeptTitle> {
        let mut others: Vec<&KeptTitle> = self.titles.iter().filter(|title| title.id != winner.id).collect();
        dice.shuffle(&mut others);
        let (there, rest): (Vec<&KeptTitle>, Vec<&KeptTitle>) = others.into_iter().partition(|title| is_there(title));
        std::iter::once(winner).chain(there).chain(rest).take(Reel::LENGTH).collect()
    }

    /// The posters from top to bottom. It runs down, so the winner is near the top, with one more above it for the moment in which it
    /// goes a little too far.
    /// - `ready`: whose pictures are there. The others stay out of it. With fewer than two there is nothing to run.
    /// - `last`: the one that is in the window, so the run begins with it.
    pub fn column<'a>(
        winner: &'a KeptTitle, titles: &[&'a KeptTitle], ready: &FxHashSet<&str>, last: Option<&'a KeptTitle>, dice: &mut Dice,
    ) -> Vec<&'a KeptTitle> {
        let mut others: Vec<&KeptTitle> = titles.iter().copied().filter(|title| title.id != winner.id && ready.contains(title.id.as_str())).collect();
        dice.shuffle(&mut others);
        if others.len() <= 1 { return vec![winner] }
        // A small library comes round again.
        let mut column: Vec<&KeptTitle> = others.iter().copied().cycle().take(Reel::LENGTH - 1).collect();
        if let Some(last) = last {
            // Not the same one twice in a row.
            if column.last().is_some_and(|one| one.id == last.id) { column.pop(); }
            column.push(last);
        }
        column.insert(1, winner);
        column
    }

    /// Where the winner is in it.
    pub fn place(count: usize) -> usize { usize::from(count > 1) }

    // The run

    /// How far the column is moved down when it stops.
    pub fn end(count: usize, poster: f64) -> f64 { -(Reel::place(count) as f64) * (poster + Reel::GAP) }
    /// And when it starts, with its last poster in the window.
    pub fn start(count: usize, poster: f64) -> f64 { -(count.saturating_sub(1) as f64) * (poster + Reel::GAP) }
    /// In seconds.
    pub fn time(is_again: bool) -> f64 { if is_again { 0.7 } else { 1.3 } }

    /// It waits for pictures, but not long, and a little longer for the one it stops on.
    /// - `turn`: how often it looked before, once in 20 milliseconds.
    /// - `wanted`: how many it asked for.
    pub fn has_waited(turn: usize, ready: &FxHashSet<&str>, wanted: usize, winner: &str) -> bool {
        turn >= 35 || ready.len() == wanted || turn >= 15 && ready.contains(winner)
    }

    pub fn is_low(measures: &Measures) -> bool { measures.page_height() < 480.0 }

    pub fn poster(measures: &Measures) -> Size {
        let bar = if measures.has_top_bar() { 0.0 } else { measures.safe.top + Measures::BAR + measures.bar_below() };
        let room = measures.page_height() - bar - if Reel::is_low(measures) { 70.0 } else { 260.0 };
        let height = room.clamp(140.0, 390.0).round();
        size((height / 1.5).round(), height)
    }

    pub fn words(winner: &KeptTitle) -> String { tr!("Tonight: %@", winner.name) }
}
