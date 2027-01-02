//! Puts films in order of how much they are like another.

use super::AlikeTitle;
use crate::taste::{Scored, TasteOrder, TasteTable, in_order};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

/// Puts films in order of how much they are like another: what the same people love comes first, as `TasteTable` knows it, and then what
/// has the same rare genres, belongs to the same moods, or goes on with the same story.
///
/// Genres made it worse when `scripts/taste` measured what else someone likes, so `TasteOrder` does without them. But that is another
/// question: whoever loves "Knives Out" loves "Inception" too, and still wants to see a whodunit here. How good and how well known a title
/// is only decides between those that are equally close.
pub struct AlikeOrder;

const FOR_QUALITY: f64 = 0.0028;
const FOR_FAME: f64 = 0.01;
const FOR_GENRES: f64 = 0.18;
const FOR_MOODS: f64 = 0.18;
const FOR_STORY: f64 = 0.15;
const FOR_YEARS: f64 = 0.05;
/// Two titles can begin with the same words and have nothing else to do with each other.
const LEAST_OF_STORY: f64 = 0.15;
/// The first ones are worth an evening, unless they go on with the same story.
const FRONT: usize = 12;
const GOOD_IN_FRONT: f64 = 55.0;
/// Below this, two titles have too little to do with each other. Where there are many that are closer, it takes more.
const LEAST: f64 = 0.25;
const SHARE: f64 = 0.7;
/// So many are picked with care for some variety. Few look further.
const VARIED: usize = 40;

impl AlikeOrder {
    /// - `today`: as "2026-12-26". What isn't out by then is left out, as nobody can watch it.
    pub fn sorted<'a>(others: impl IntoIterator<Item = &'a AlikeTitle>, like: &AlikeTitle, today: &str, table: &'static TasteTable) -> Vec<&'a AlikeTitle> {
        if like.genres.is_empty() && table.known(&like.id).is_none() { return Vec::new() }
        let order = TasteOrder::like(table.entry(like).place, table);
        let (saga, year) = (TasteOrder::saga(&like.name), like.year());
        let moods: &[Arc<str>] = table.moods.get(&like.id).map_or(&[], Vec::as_slice);
        let mut all: Vec<(Scored, f64, bool)> = others.into_iter().filter_map(|other| {
            if other.id == like.id || other.r#type != like.r#type || !AlikeOrder::is_out(other, today) { return None }
            let entry = table.entry(other);
            if entry.quality < TasteTable::WORTH_IT { return None }
            let fit = order.fit(&entry.place);
            let is_same = fit >= LEAST_OF_STORY && TasteOrder::saga(&other.name) == saga;
            let mut score = fit + FOR_QUALITY * (entry.quality - 61.0) + FOR_FAME * entry.fame
                + FOR_GENRES * AlikeOrder::shared(&like.genres, &other.genres, &table.genre_weights);
            if !moods.is_empty() && let Some(own) = table.moods.get(&other.id) {
                score += FOR_MOODS * (moods.iter().filter(|mood| own.contains(mood)).count() as f64 / moods.len().min(3) as f64).min(1.0)
            }
            if is_same { score += FOR_STORY }
            if let Some((year, its)) = year.zip(other.year()) { score -= FOR_YEARS * ((year - its).abs() as f64 / 30.0).min(1.0) }
            Some((Scored { title: other, entry, score }, fit, is_same))
        }).collect();
        let mut fits: Vec<f64> = all.iter().map(|one| one.1).collect();
        let close = match fits.len() {
            0 => 0.0,
            count => *fits.select_nth_unstable_by(count.min(10) - 1, |one, other| other.total_cmp(one)).1,
        };
        let same: FxHashSet<&str> = all.iter().filter(|one| one.2).map(|one| one.0.title.id.as_str()).collect();
        // Those that come out even stay in their order.
        all.retain(|one| one.2 || one.1 >= LEAST.max(close * SHARE));
        let sorted = in_order(all.into_iter().map(|one| one.0).collect());
        let picked = TasteOrder::varied(&sorted, VARIED, false);
        let (mut shown, mut rest) = (Vec::with_capacity(sorted.len()), Vec::with_capacity(VARIED));
        for one in &picked {
            let is_front = shown.len() < FRONT && (one.entry.quality >= GOOD_IN_FRONT || same.contains(one.title.id.as_str()));
            if is_front { shown.push(one.title) } else { rest.push(one.title) }
        }
        shown.append(&mut rest);
        let is_shown: FxHashSet<&str> = shown.iter().map(|title| title.id.as_str()).collect();
        shown.extend(sorted.iter().map(|one| one.title).filter(|title| !is_shown.contains(title.id.as_str())));
        shown
    }

    /// How much of their genres two titles share, from 0 to 1. The rare ones count more.
    pub fn shared(one: &[String], other: &[String], weights: &FxHashMap<String, f64>) -> f64 {
        let weight = |genre: &String| weights.get(genre).copied().unwrap_or(1.0);
        let common: f64 = one.iter().filter(|genre| other.contains(genre)).map(weight).sum();
        let all = one.iter().map(weight).sum::<f64>() + other.iter().map(weight).sum::<f64>() - common;
        if all > 0.0 { common / all } else { 0.0 }
    }

    pub fn is_out(title: &AlikeTitle, today: &str) -> bool {
        if let Some(day) = title.day.as_deref().filter(|day| day.chars().count() == 10) { return day <= today }
        title.year().zip(today.get(..4).and_then(|year| year.parse().ok())).is_none_or(|(year, now): (i64, i64)| year <= now)
    }
}
