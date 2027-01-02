//! What the viewer likes, and what that says about other titles.

use super::{TasteEntry, TastePlace, TasteTable};
use crate::title::AlikeTitle;
use rustc_hash::{FxHashMap, FxHashSet};

/// A title that says something about what the viewer likes.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    pub title: AlikeTitle,
    /// How much it says. 1 is for what they said they love.
    pub weight: f64,
}

/// What the viewer likes, as far as they have shown it: by thumbs, by stars on Letterboxd, and by what they watched to its end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taste {
    pub liked: Vec<Sign>,
    pub unwanted: Vec<Sign>,
}

impl Taste {
    /// More say hardly more, and each one is compared with every title.
    pub const MOST: usize = 80;
    /// One title that they love is enough to go by, and one film that they watched isn't.
    pub const ENOUGH: f64 = 1.0;

    pub fn is_known(&self) -> bool { self.liked.iter().map(|sign| sign.weight).sum::<f64>() >= Taste::ENOUGH }

    /// - `liked`, `unwanted`: a title can come more than once. Then the strongest counts.
    pub fn new(mut liked: Vec<Sign>, unwanted: Vec<Sign>) -> Taste {
        let no: FxHashSet<&str> = unwanted.iter().map(|sign| sign.title.id.as_str()).collect();
        liked.retain(|sign| !no.contains(sign.title.id.as_str()));
        Taste { liked: best(liked), unwanted: best(unwanted) }
    }
}

fn best(mut signs: Vec<Sign>) -> Vec<Sign> {
    signs.retain(|sign| sign.weight > 0.0);
    signs.sort_by(|one, other| other.weight.total_cmp(&one.weight).then_with(|| one.title.id.cmp(&other.title.id)));
    let mut seen: FxHashSet<String> = FxHashSet::default();
    signs.retain(|sign| seen.len() < Taste::MOST && seen.insert(sign.title.id.clone()));
    signs
}

/// A title and how well it goes with what the viewer likes.
#[derive(Clone, Copy, Debug)]
pub struct Scored<'a> {
    pub title: &'a AlikeTitle,
    pub entry: TasteEntry,
    pub score: f64,
}

/// Puts titles in the order in which the viewer will probably like them.
///
/// Each number in here was measured on people of whom the ratings are public: from ten films that someone likes, it had to find others
/// they like, and none that they dislike. `scripts/taste` does that again.
#[derive(Clone)]
pub struct TasteOrder {
    pub table: &'static TasteTable,
    pub is_known: bool,
    /// How much of what they like are series, from 0.3 to 0.7, so that both always have a place.
    pub series_share: f64,
    middle: TastePlace,
    unwanted: Vec<TastePlace>,
}

/// So many of what they don't want say if a title is like those.
const CLOSEST: usize = 3;
const AGAINST_UNWANTED: f64 = 0.2;
const FOR_QUALITY: f64 = 0.08 / 15.0;
const FOR_FAME: f64 = 0.03;

impl TasteOrder {
    /// The first time, `TasteTable::shared()` takes a moment.
    pub fn new(taste: &Taste, table: &'static TasteTable) -> TasteOrder {
        // Without genres a title that the table doesn't have says nothing.
        let place = |title: &AlikeTitle| -> Option<TastePlace> {
            table.known(&title.id).map(|entry| entry.place).or_else(|| (!title.genres.is_empty()).then(|| table.entry(title).place))
        };
        let liked: Vec<(TastePlace, f32)> = taste.liked.iter().filter_map(|sign| Some((place(&sign.title)?, sign.weight as f32))).collect();
        let sum: f64 = taste.liked.iter().map(|sign| sign.weight).sum();
        let series: f64 = taste.liked.iter().filter(|sign| sign.title.r#type == "series").map(|sign| sign.weight).sum();
        let all = liked.iter().map(|one| one.1).sum::<f32>().max(0.001);
        TasteOrder {
            table, is_known: taste.is_known(), series_share: if sum > 0.0 { (series / sum).clamp(0.3, 0.7) } else { 0.5 },
            middle: liked.iter().fold(TastePlace::default(), |middle, one| middle + one.0 * (one.1 / all)),
            unwanted: taste.unwanted.iter().filter_map(|sign| place(&sign.title)).collect(),
        }
    }

    /// Of someone of whom nothing is known.
    pub fn of_nobody(table: &'static TasteTable) -> TasteOrder { TasteOrder::new(&Taste::default(), table) }

    /// What is like one title.
    pub fn like(place: TastePlace, table: &'static TasteTable) -> TasteOrder {
        TasteOrder { table, is_known: true, series_share: 0.5, middle: place, unwanted: Vec::new() }
    }

    /// How well it goes with what the viewer likes, whatever it is worth. About 0 when nothing is known of them.
    pub fn fit(&self, place: &TastePlace) -> f64 {
        let fit = self.middle.likeness(place);
        if self.unwanted.is_empty() { return fit }
        fit - AGAINST_UNWANTED * mean_of_highest(self.unwanted.iter().map(|one| one.likeness(place))).max(0.0)
    }

    pub fn scored<'a>(&self, title: &'a AlikeTitle) -> Scored<'a> {
        let entry = self.table.entry(title);
        Scored { title, entry, score: self.fit(&entry.place) + FOR_QUALITY * (entry.quality - 61.0) + FOR_FAME * entry.fame }
    }

    /// Those worth watching, the best for the viewer first. Those that come out even stay in their order.
    pub fn sorted<'a>(&self, titles: impl IntoIterator<Item = &'a AlikeTitle>) -> Vec<Scored<'a>> { self.sorted_with(titles, |_, _| 0.0) }

    /// - `extra`: what else counts for a title at its place in the list.
    pub fn sorted_with<'a>(&self, titles: impl IntoIterator<Item = &'a AlikeTitle>, extra: impl Fn(usize, &AlikeTitle) -> f64) -> Vec<Scored<'a>> {
        in_order(titles.into_iter().enumerate().filter_map(|(place, title)| {
            let mut scored = self.scored(title);
            if scored.entry.quality < TasteTable::WORTH_IT { return None }
            scored.score += extra(place, title);
            Some(scored)
        }).collect())
    }

    /// The first ones of these, but not five of the same: what is much like one that is already there waits, and so do more than two
    /// parts of one story.
    pub fn varied<'a>(sorted: &[Scored<'a>], count: usize, stories_apart: bool) -> Vec<Scored<'a>> {
        struct Left<'a, 's> { title: &'s Scored<'a>, story: &'a str, closeness: f64 }
        let mut left: Vec<Left> =
            sorted.iter().take(count * 5).map(|title| Left { title, story: TasteOrder::story(&title.title.name), closeness: 0.0 }).collect();
        let mut taken: Vec<Scored> = Vec::with_capacity(count);
        let (mut stories, mut names) = (FxHashMap::<&str, i32>::default(), FxHashSet::<&str>::default());
        while taken.len() < count && !left.is_empty() {
            let (mut best, mut best_score) = (0, f64::NEG_INFINITY);
            for (at, one) in left.iter().enumerate() {
                let parts = if stories_apart { stories.get(one.story).map_or(0, |count| (count - 1).max(0)) } else { 0 };
                let score = one.title.score - 0.2 * (one.closeness - 0.55).max(0.0) - 0.15 * f64::from(parts);
                if score > best_score { (best, best_score) = (at, score) }
            }
            let next = left.remove(best);
            for one in &mut left { one.closeness = one.closeness.max(one.title.entry.place.likeness(&next.title.entry.place)) }
            *stories.entry(next.story).or_default() += 1;
            // The new "Shogun" beside the old one looks like a mistake.
            if names.insert(&next.title.title.name) { taken.push(*next.title) }
        }
        taken
    }

    /// "The Dark Knight" for that and for "The Dark Knight Rises", more or less: the first two words that say something.
    pub fn story(name: &str) -> &str {
        let start = name.split(':').next().unwrap_or(name);
        let mut words = start.split(' ').filter(|word| !word.is_empty());
        let Some(first) = words.next() else { return start };
        let last = if is_article(&first.to_lowercase()) { words.nth(1) } else { words.next() };
        // Only when more words come after that one.
        match last { Some(last) if words.next().is_some() => &start[..last.as_ptr() as usize + last.len() - start.as_ptr() as usize], _ => start }
    }

    /// The same for all parts of a story, however they are numbered: "john wick" for "John Wick: Chapter 4", "godfather" for "The Godfather
    /// Part II". It takes two words that say something, or "How to Train Your Dragon" would go on with "How to Lose a Guy in 10 Days".
    pub fn saga(name: &str) -> String {
        let small = name.split(':').next().unwrap_or(name).to_lowercase();
        let mut words: Vec<&str> = small.split(' ').filter(|word| !word.is_empty()).collect();
        if words.len() > 1 && is_article(words[0]) { words.remove(0); }
        if words.len() > 1 {
            let last = words[words.len() - 1];
            let is_part = words.len() > 2 && PARTS.contains(&words[words.len() - 2]);
            if last.chars().all(char::is_numeric) || NUMERALS.contains(&last) || is_part && COUNTED.contains(&last) {
                words.truncate(words.len() - if is_part { 2 } else { 1 })
            }
        }
        if let Some((second, _)) = words.iter().enumerate().filter(|(_, word)| !WEAK.contains(word)).nth(1) { words.truncate(second + 1) }
        words.join(" ")
    }
}

/// The highest first. Those that come out even stay in their order. A title's place is large, so only its number moves while they are sorted.
pub(crate) fn in_order(all: Vec<Scored>) -> Vec<Scored> {
    let mut order: Vec<(f64, u32)> = all.iter().zip(0..).map(|(one, at)| (one.score, at)).collect();
    order.sort_unstable_by(|one, other| other.0.total_cmp(&one.0).then(one.1.cmp(&other.1)));
    order.into_iter().map(|(_, at)| all[at as usize]).collect()
}

fn is_article(word: &str) -> bool { ["the", "a", "an"].contains(&word) }

const PARTS: [&str; 6] = ["part", "chapter", "vol.", "vol", "volume", "episode"];
const NUMERALS: [&str; 9] = ["ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"];
const COUNTED: [&str; 5] = ["one", "two", "three", "four", "five"];
const WEAK: [&str; 26] = ["the", "a", "an", "of", "to", "in", "on", "at", "for", "from", "with", "and", "is", "it", "no", "my", "i", "you", "your", "we", "me",
                          "how", "what", "who", "all", "one"];

/// The mean of the highest few.
fn mean_of_highest(numbers: impl Iterator<Item = f64>) -> f64 {
    let (mut highest, mut count) = ([f64::NEG_INFINITY; CLOSEST], 0);
    for number in numbers {
        count += 1;
        if number <= highest[CLOSEST - 1] { continue }
        let mut at = CLOSEST - 1;
        while at > 0 && highest[at - 1] < number { highest[at] = highest[at - 1]; at -= 1 }
        highest[at] = number;
    }
    let count = count.min(CLOSEST);
    if count == 0 { 0.0 } else { highest[..count].iter().sum::<f64>() / count as f64 }
}
