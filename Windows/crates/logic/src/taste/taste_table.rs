//! Where films and series stand among all others.

use crate::pictures::usual;
use crate::title::AlikeTitle;
use pplay_base::places;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Deserialize;
use std::borrow::Cow;
use std::ops::{Add, AddAssign, Mul};
use std::sync::{Arc, OnceLock};

/// Where a film or series stands among all others: close to what the same people love, far from what they don't care for.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(align(32))]
pub struct TastePlace(pub [f32; 64]);

impl Default for TastePlace { fn default() -> TastePlace { TastePlace([0.0; 64]) } }

impl TastePlace {
    /// Around 0 for two that have nothing to do with each other, and 1 for the same.
    pub fn likeness(&self, other: &TastePlace) -> f64 { f64::from(self.dot(other)) }

    /// Every title of a list is compared with dozens of others, so this is written in the way that becomes a few wide steps.
    fn dot(&self, other: &TastePlace) -> f32 {
        let mut sums = [0.0_f32; 16];
        for (one, two) in self.0.as_chunks::<16>().0.iter().zip(other.0.as_chunks::<16>().0) {
            for ((sum, one), two) in sums.iter_mut().zip(one).zip(two) { *sum += one * two }
        }
        sums.iter().sum()
    }

    /// Of length 1, as all places are.
    pub fn unit(self) -> TastePlace {
        let length = self.dot(&self).sqrt();
        if length > 0.0 { TastePlace(self.0.map(|number| number / length)) } else { self }
    }
}

impl Mul<f32> for TastePlace { type Output = TastePlace; fn mul(self, much: f32) -> TastePlace { TastePlace(self.0.map(|number| number * much)) } }
impl Add for TastePlace { type Output = TastePlace; fn add(mut self, other: TastePlace) -> TastePlace { self += other; self } }
impl AddAssign for TastePlace { fn add_assign(&mut self, other: TastePlace) { for (one, two) in self.0.iter_mut().zip(other.0) { *one += two } } }

/// What a title counts for in the table.
#[derive(Clone, Copy, Debug)]
pub struct TasteEntry {
    pub place: TastePlace,
    /// From 0 to 100. Most are around 60, and what is below 48 isn't worth recommending.
    pub quality: f64,
    /// How many know it, from -3 to 3.
    pub fame: f64,
}

/// The places of 12,500 films and series, and the names of the good ones among them. `scripts/taste` made it, mostly from the ratings that
/// 330,000 people gave to films on MovieLens. Nothing is asked of anyone for it, and nothing about the viewer leaves the device.
pub struct TasteTable {
    /// All of the ones worth recommending that it has a name for.
    pub titles: Vec<AlikeTitle>,
    /// By the names in `Mood`.
    pub collections: FxHashMap<String, FxHashSet<String>>,
    /// The other way round: which of them a title is in. Without those that only say that it is well known.
    pub moods: FxHashMap<String, Vec<Arc<str>>>,
    /// How much a genre tells about a title. Every second one is a drama, but only one in twenty is a mystery.
    pub genre_weights: FxHashMap<String, f64>,

    bytes: Cow<'static, [u8]>,
    count: usize,
    scale: f32,
    /// Which way each genre, country and time leads.
    ways: FxHashMap<String, TastePlace>,
}

const GENRES: [&str; 23] = [
    "Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy", "History", "Horror", "Mystery",
    "Romance", "Sci-Fi", "Sport", "Thriller", "War", "Western", "Reality-TV", "Talk-Show", "Game-Show", "Music",
];
/// What is in these has nothing else in common.
const WELL_KNOWN: [&str; 3] = ["classicsbig", "kindsofnew", "cultfavourites"];
const HEAD: usize = 16;
const WIDE: usize = 53;
const LONG: usize = 6 + WIDE;
const IN_ENGLISH: [&str; 8] = ["United States", "USA", "United Kingdom", "UK", "Canada", "Australia", "Ireland", "New Zealand"];
const TIMES: [(i64, &str); 7] = [(1950, "#1950"), (1965, "#1965"), (1980, "#1980"), (1990, "#1990"), (2000, "#2000"), (2010, "#2010"), (2020, "#2020")];

impl TasteTable {
    /// Below this nothing is suggested.
    pub const WORTH_IT: f64 = 48.0;

    /// Reading it takes a moment the first time, so that belongs on another thread than the window's.
    pub fn shared() -> &'static TasteTable {
        static SHARED: OnceLock<TasteTable> = OnceLock::new();
        SHARED.get_or_init(|| {
            let file = |name: &str| places::resource(name).unwrap_or_default();
            let names = if is_demo() { Cow::default() } else { file("TasteTitles.tsv") };
            TasteTable::new(file("Taste.bin"), &names, &file("TasteCollections.json"), &file("TasteGuess.json"))
        })
    }

    /// Knows nothing, for tests and until the real one was read.
    pub fn none() -> &'static TasteTable {
        static NONE: OnceLock<TasteTable> = OnceLock::new();
        NONE.get_or_init(|| TasteTable::new(Cow::default(), &[], &[], &[]))
    }

    /// Empty ones are as good as none.
    pub fn new(places: Cow<'static, [u8]>, names: &[u8], collections: &[u8], guess: &[u8]) -> TasteTable {
        let (count, scale) = head(&places).unwrap_or((0, 1.0));
        let titles: Vec<AlikeTitle> = String::from_utf8_lossy(names).split('\n').filter_map(title).collect();
        let collections: FxHashMap<String, FxHashSet<String>> = serde_json::from_slice::<FxHashMap<String, Vec<u64>>>(collections)
            .unwrap_or_default().into_iter().map(|(mood, numbers)| (mood, numbers.into_iter().map(id).collect())).collect();
        let mut moods: FxHashMap<String, Vec<Arc<str>>> = FxHashMap::default();
        for (mood, ids) in collections.iter().filter(|(mood, _)| !WELL_KNOWN.contains(&mood.as_str())) {
            let mood: Arc<str> = mood.as_str().into();
            for id in ids { moods.entry(id.clone()).or_default().push(mood.clone()) }
        }
        let mut counts: FxHashMap<&str, f64> = FxHashMap::default();
        for genre in titles.iter().flat_map(|title| &title.genres) { *counts.entry(genre).or_default() += 1.0 }
        let genre_weights = counts.into_iter().map(|(genre, count)| (genre.to_owned(), (titles.len() as f64 / count).ln())).collect();
        #[derive(Deserialize)]
        struct Guess { features: Vec<String>, map: Vec<Vec<f32>> }
        let mut ways = FxHashMap::default();
        if let Ok(guess) = serde_json::from_slice::<Guess>(guess) {
            for (feature, numbers) in guess.features.into_iter().zip(guess.map) { ways.entry(feature).or_insert_with(|| place(&numbers)); }
        }
        TasteTable { titles, collections, moods, genre_weights, bytes: places, count, scale, ways }
    }

    // What it knows

    /// Where a mood is, in the middle of its titles.
    pub fn middle(&self, mood: &str) -> Option<TastePlace> {
        self.collections.get(mood)?.iter().filter_map(|id| self.known(id)).map(|entry| entry.place).reduce(Add::add).map(TastePlace::unit)
    }

    /// `None` for a title that isn't in it.
    pub fn known(&self, id: &str) -> Option<TasteEntry> {
        let wanted: u32 = id.strip_prefix("tt")?.parse().ok()?;
        let rows = self.bytes.get(HEAD..HEAD + self.count * LONG)?;
        let number = |row: usize| rows[row * LONG..][..4].try_into().map(u32::from_le_bytes).unwrap_or(0);
        let (mut low, mut high) = (0, self.count);
        while low < high {
            let middle = (low + high) / 2;
            if number(middle) < wanted { low = middle + 1 } else { high = middle }
        }
        if low >= self.count || number(low) != wanted { return None }
        let row = &rows[low * LONG..][..LONG];
        let mut place = TastePlace::default();
        for (number, byte) in place.0.iter_mut().zip(&row[6..]) { *number = f32::from(*byte as i8) * self.scale }
        Some(TasteEntry { place, quality: f64::from(row[4]), fame: f64::from(row[5]) / 42.0 - 3.0 })
    }

    /// For any title, also one that is newer than the table: then its genres, country and year say roughly where it belongs.
    pub fn entry(&self, title: &AlikeTitle) -> TasteEntry {
        let voted = voted(title);
        if let Some(mut known) = self.known(&title.id) {
            if let Some(voted) = voted { known.quality = (known.quality + voted) / 2.0 }
            return known;
        }
        let watched = title.trend.map_or(-0.5, |trend| (((trend.max(0) as f64 + 1.0).ln() - 1.5) / 1.2).min(1.5));
        // A few fans can give anything a 9, and nobody knows how many it were.
        TasteEntry { place: self.guess(title), quality: voted.unwrap_or(50.0).min(70.0), fame: watched.max(-1.0) }
    }

    fn guess(&self, title: &AlikeTitle) -> TastePlace {
        if self.ways.is_empty() { return TastePlace::default() }
        let mut place = self.ways.get("#1").copied().unwrap_or_default();
        let mut go = |way: &str, much: f32| if let Some(way) = self.ways.get(way) { place += *way * much };
        for genre in &title.genres { go(genre, 1.0) }
        let country = title.country.as_deref().map(|country| if country == "USA" { "United States" } else { country });
        if let Some(country) = country { go(&format!("@{country}"), 1.0) }
        if title.r#type == "series" { go("#series", 1.0) }
        let year = title.year().unwrap_or(2015);
        for (time, way) in TIMES {
            let near = 1.0 - (year - time).abs() as f32 / 12.0;
            if near > 0.0 { go(way, near) }
        }
        let has = |genre: &str| title.genres.iter().any(|one| one == genre);
        let is_drawn = has("Animation");
        let is_anime = is_drawn && country == Some("Japan");
        if is_anime { go("#anime", 1.0) }
        let mut place = place.unit();
        // The last five say what kind it is: from real life, for children, drawn, anime, or in another language.
        let is_real = ["Documentary", "Reality-TV", "Talk-Show", "Game-Show"].into_iter().any(has);
        for (at, is) in [is_real, is_drawn && has("Family"), is_drawn && !is_anime, is_anime].into_iter().enumerate() {
            place.0[48 + at] = if is { 0.35 } else { 0.0 }
        }
        place.0[52] = if is_anime || country.is_none_or(|country| IN_ENGLISH.contains(&country)) { 0.0 } else { 0.55 };
        place.unit()
    }
}

/// The demo has its own made-up titles, and real ones between them would look odd.
fn is_demo() -> bool {
    #[cfg(debug_assertions)]
    return crate::core::Demo::is_on();
    #[cfg(not(debug_assertions))]
    false
}

/// How many titles are in it, and what its numbers are to be multiplied with. `None` for a file that isn't whole.
fn head(bytes: &[u8]) -> Option<(usize, f32)> {
    let four = |at: usize| bytes.get(at..at + 4)?.try_into().ok();
    if bytes.len() < HEAD || &bytes[..4] != b"TST1" || usize::from(u16::from_le_bytes([bytes[4], bytes[5]])) != WIDE { return None }
    let count = u32::from_le_bytes(four(12)?) as usize;
    if bytes.len() < count.checked_mul(LONG)?.checked_add(HEAD)? { return None }
    Some((count, f32::from_le_bytes(four(8)?) / 127.0))
}

fn place(numbers: &[f32]) -> TastePlace {
    let mut place = TastePlace::default();
    for (one, number) in place.0.iter_mut().zip(numbers) { *one = *number }
    place
}

fn id(number: u64) -> String { format!("tt{number:07}") }

/// A line of five: its kind, its number at IMDb, its name, its year, and a letter for each genre.
fn title(line: &str) -> Option<AlikeTitle> {
    let mut parts = line.split('\t');
    let (kind, number, name, year, genres) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() { return None }
    let id = id(number.parse().ok()?);
    // Those with a capital aren't in any add-on's list, and nobody promises wide pictures of them.
    let wide = |picture: &str| if kind == "M" { None } else { usual(picture, &id) };
    Some(AlikeTitle {
        r#type: if kind == "s" { "series" } else { "movie" }.into(), name: name.into(), poster: usual("poster", &id),
        release: (!year.is_empty()).then(|| year.into()),
        genres: genres.bytes().filter_map(|letter| GENRES.get(usize::from(letter.checked_sub(b'a')?))).map(|genre| (*genre).into()).collect(),
        background: wide("background"), logo: wide("logo"), id, ..AlikeTitle::default()
    })
}

/// IMDb's rating on the table's scale. A series gets a higher one than a film that is as good, and horror a lower one.
fn voted(title: &AlikeTitle) -> Option<f64> {
    let rating = title.rating?;
    let mut usual = if title.r#type == "series" { 6.8 } else { 6.0 };
    if title.genres.iter().any(|genre| genre == "Horror") { usual -= 0.4 }
    if title.genres.iter().any(|genre| genre == "Documentary") { usual += 0.4 }
    Some((35.0 + (rating - usual) * 24.0).clamp(0.0, 100.0))
}
