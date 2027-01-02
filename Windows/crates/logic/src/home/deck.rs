//! The titles of "What shall I watch?", apart from the views, so that it can be tested.

use super::Dice;
use crate::core::{Poster, PosterShape};
use crate::look::Measures;
use pplay_draw::{Size, size};
use rustc_hash::FxHashSet;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckSide {
    /// Not tonight. It is gone from here, and from nowhere else.
    Left,
    /// Into the library.
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeckGone {
    pub title: Poster,
    pub side: DeckSide,
    /// It wasn't in the library before.
    pub is_new: bool,
}

/// The titles of "What shall I watch?", which one goes through one at a time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck { left: VecDeque<Poster>, gone: Vec<DeckGone> }

impl Deck {
    pub const SIZE: usize = 20;
    /// So many are on the table: the one in front and those that look out behind it.
    pub const SHOWN: usize = 3;

    pub fn new(titles: Vec<Poster>) -> Deck { Deck { left: titles.into(), gone: Vec::new() } }

    pub fn left(&self) -> &VecDeque<Poster> { &self.left }
    pub fn gone(&self) -> &[DeckGone] { &self.gone }
    pub fn front(&self) -> Option<&Poster> { self.left.front() }
    pub fn table(&self) -> impl Iterator<Item = &Poster> + Clone { self.left.iter().take(Deck::SHOWN) }

    pub fn take(&mut self, side: DeckSide, is_new: bool) -> Option<&DeckGone> {
        self.gone.push(DeckGone { title: self.left.pop_front()?, side, is_new });
        self.gone.last()
    }

    /// Brings the last one back.
    pub fn undo(&mut self) -> Option<DeckGone> {
        let last = self.gone.pop()?;
        self.left.push_front(last.title.clone());
        Some(last)
    }

    /// One of each list in turn, and of each list in another order every time.
    /// - `leaves`: what isn't to come, such as what the viewer has watched.
    pub fn mixed(lists: &[&[Poster]], leaves: impl Fn(&Poster) -> bool, dice: &mut Dice) -> Vec<Poster> {
        let (mut used, mut mixed) = (FxHashSet::<&str>::default(), Vec::with_capacity(Deck::SIZE));
        let mut lists: Vec<_> = lists.iter().map(|list| {
            let mut list: Vec<&Poster> = list.iter().filter(|title| title.poster.is_some() && title.shape == PosterShape::Poster && !leaves(title)).collect();
            dice.shuffle(&mut list);
            list.into_iter()
        }).collect();
        while mixed.len() < Deck::SIZE && lists.iter().any(|list| list.len() > 0) {
            for list in &mut lists {
                if mixed.len() >= Deck::SIZE { break }
                // One that another list had already doesn't cost this one its turn.
                if let Some(title) = list.find(|title| used.insert(&title.id)) { mixed.push(title.clone()) }
            }
        }
        mixed
    }
}

/// What a finger does to the card in front.
pub struct DeckSwipe;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckEnd { Back, Open, Away(DeckSide) }

impl DeckSwipe {
    /// In degrees. As if it was held below its middle.
    pub fn turn(across: f64) -> f64 { (across / 20.0).clamp(-10.0, 10.0) }

    /// How much one sees of the word that says what letting go will do.
    pub fn word(across: f64) -> f64 { ((across.abs() - 40.0) / 60.0).clamp(0.0, 1.0) }

    /// By where the card would come to rest, so a flick counts as much as a long way.
    pub fn end(moved: Size, speed: Size, width: f64) -> DeckEnd {
        let (across, down) = (moved.w + speed.w * 0.2, moved.h + speed.h * 0.2);
        if across.abs() >= down.abs() {
            if across.abs() <= width * 0.4 { return DeckEnd::Back }
            return DeckEnd::Away(if across > 0.0 { DeckSide::Right } else { DeckSide::Left })
        }
        if down < -width * 0.35 { DeckEnd::Open } else { DeckEnd::Back }
    }

    /// Where it goes: out of the window, on a line with the finger's last movement.
    pub fn exit(side: DeckSide, card: f64, window: f64, from: Size, speed: Size) -> Size {
        let far = (card * 1.3).max(window / 2.0 + card * 0.7);
        size(if side == DeckSide::Right { far } else { -far }, from.h + (speed.h * 0.2).clamp(-200.0, 200.0))
    }
}

/// How large the card is, and what stands around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckPlace {
    pub card: Size,
    /// A phone on its side has no room for words on the card, nor for buttons below it.
    pub is_low: bool,
}

impl DeckPlace {
    pub const HEAD: f64 = 52.0;
    pub const BUTTONS: f64 = 96.0;
    /// How far the last card looks out below the first.
    pub const BEHIND: f64 = 28.0;

    pub fn new(measures: &Measures) -> DeckPlace {
        let is_low = !measures.has_top_bar() && measures.has_wide_hero();
        let bottom = if measures.has_top_bar() { 24.0 } else { Measures::BAR + measures.bar_below() + 8.0 };
        let buttons = if is_low { 0.0 } else { DeckPlace::BUTTONS };
        let room = measures.page_height() - measures.top() - DeckPlace::HEAD - DeckPlace::BEHIND - 12.0 - bottom - buttons;
        let height = room.clamp(120.0, 640.0);
        // A narrow card is still a poster, and a wide one leaves room for the turning.
        let width = 420.0_f64.min(if is_low { 300.0 } else { measures.page() - 48.0 }).min(height / if is_low { 1.5 } else { 1.35 });
        DeckPlace { card: size(width.round(), height.min(width * 1.5).round()), is_low }
    }
}
