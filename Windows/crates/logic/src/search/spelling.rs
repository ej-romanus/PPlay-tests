//! What people get wrong when they type, and something for those who can't decide what to type.

use crate::home::Dice;
use crate::letterboxd::SeenTitles;
use crate::taste::TasteOrder;
use crate::title::{AlikeOrder, AlikeTitle};
use std::borrow::Borrow;

pub struct Spelling;

impl Spelling {
    /// So many letters may be wrong in a word. Short ones are all like each other.
    pub fn limit(count: usize) -> usize {
        match count { 0..4 => 0, 4..7 => 1, 7..11 => 2, _ => 3 }
    }

    /// The same in a whole name.
    pub fn limit_of_name(count: usize) -> usize {
        match count { 0..5 => 0, 5..8 => 1, 8..13 => 2, _ => 3 }
    }

    /// How well a mistyped word stands for another, up to 0.7. 0 when it doesn't.
    /// - `is_last`: it may not be typed to its end.
    pub fn likeness(typed: &[char], word: &[char], is_last: bool) -> f64 {
        let limit = Spelling::limit(typed.len());
        if limit == 0 { return 0.0 }
        let begins_alike = typed.first() == word.first();
        if let Some(wrong) = Spelling::distance(typed, word, limit) {
            return 0.8 - 0.12 * wrong as f64 - if begins_alike { 0.0 } else { 0.1 };
        }
        if !is_last || typed.len() <= 4 || word.len() <= typed.len() || !begins_alike {
            return 0.0;
        }
        let is_near =
            [typed.len(), typed.len() + 1, typed.len() - 1].iter().any(|&count| count < word.len() && Spelling::distance(typed, &word[..count], 1).is_some());
        if is_near { 0.56 } else { 0.0 }
    }

    /// How many letters are missing, too many, wrong or in each other's place. `None` for more than the limit.
    pub fn distance(one: &[char], other: &[char], limit: usize) -> Option<usize> {
        if one.len().abs_diff(other.len()) > limit { return None }
        if one.is_empty() || other.is_empty() { return Some(one.len().max(other.len())) }
        // Three lines of the table in one piece of memory. Names of up to 63 letters need none from the heap.
        let wide = other.len() + 1;
        let (mut small, mut large);
        let table: &mut [usize] = if wide <= 64 { small = [0; 192]; &mut small[..wide * 3] } else { large = vec![0; wide * 3]; &mut large };
        let (mut before, rest) = table.split_at_mut(wide);
        let (mut last, mut line) = rest.split_at_mut(wide);
        for (column, cell) in last.iter_mut().enumerate() { *cell = column }
        for row in 1..=one.len() {
            line[0] = row;
            let mut least = row;
            for column in 1..wide {
                let mut next = (last[column] + 1).min(line[column - 1] + 1).min(last[column - 1] + usize::from(one[row - 1] != other[column - 1]));
                if row > 1 && column > 1 && one[row - 1] == other[column - 2] && one[row - 2] == other[column - 1] { next = next.min(before[column - 2] + 1) }
                line[column] = next;
                least = least.min(next);
            }
            if least > limit { return None }
            (before, last, line) = (last, line, before);
        }
        Some(last[other.len()]).filter(|wrong| *wrong <= limit)
    }
}

/// Picks one title for someone who can't decide.
pub struct Surprise;

impl Surprise {
    /// Everything among these is something they will probably like.
    const MOST: usize = 60;

    /// A good one that goes with what the viewer likes, and another one each time.
    pub fn pick<'a>(titles: &'a [impl Borrow<AlikeTitle>], taste: &TasteOrder, seen: &SeenTitles, day: &str, dice: &mut Dice) -> Option<&'a AlikeTitle> {
        let new = titles.iter().map(Borrow::borrow).filter(|title| title.poster.is_some() && AlikeOrder::is_out(title, day) && !seen.contains_alike(title));
        let good: Vec<&AlikeTitle> = taste.sorted(new).into_iter().filter(|one| one.entry.quality >= 62.0).take(Surprise::MOST).map(|one| one.title).collect();
        dice.pick(&good)
    }
}
