//! The end of a title's page: who made it, who plays in it, and what else is known.

use crate::core::{Details, Url};
use crate::home::HomeWords;
use crate::shell::TitleRef;
use pplay_base::dates::{Style, region_name, regions_in};
use pplay_base::words::Language;
use pplay_base::{AppLanguage, Calendar, Date, tr, tr_known};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::LazyLock;

/// Something that is known, such as "Made in" and "Japan, France".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleFact { pub name: String, pub value: String }

/// The end of a title's page: who made it, who plays in it, and what else is known. A name leads to what else they did.
pub struct TitleAbout;

/// Some add-ons name everyone down to the last extra.
const MOST_NAMES: usize = 15;

static CODES: LazyLock<FxHashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut codes = FxHashMap::default();
    for (code, name) in regions_in(Language::English) { codes.entry(name).or_insert(code); }
    codes
});

impl TitleAbout {
    /// Each once, because some are there twice, such as someone who plays two parts.
    pub fn names(names: &[String]) -> Vec<String> {
        let mut seen = FxHashSet::default();
        names.iter().filter_map(|name| HomeWords::story(name)).filter(|name| seen.insert(name.to_lowercase())).take(MOST_NAMES).collect()
    }

    /// Add-ons name countries in English.
    fn country(name: &str) -> String {
        if AppLanguage::is_english() { return name.to_owned() }
        let code = match name {
            "USA" | "United States of America" => Some("US"),
            "UK" => Some("GB"),
            "West Germany" => Some("DE"),
            _ => CODES.get(name).copied(),
        };
        code.and_then(region_name).unwrap_or(name).to_owned()
    }

    /// - `awards`: in English, as their list has them.
    pub fn facts(details: &Details, awards: Option<&str>, now: Date) -> Vec<TitleFact> {
        let (genres, countries) = (TitleAbout::names(&details.genres), TitleAbout::names(&details.countries));
        let listed = |names: &[String], word: fn(&str) -> String| names.iter().map(|name| word(name)).collect::<Vec<_>>().join(", ");
        let mut facts = vec![];
        if !genres.is_empty() { facts.push(TitleFact { name: if genres.len() == 1 { tr!("Genre") } else { tr!("Genres") }, value: listed(&genres, tr_known) }) }
        // What is still to come stands further up.
        if let Some(released) = details.released && released - now < 0.0 { facts.push(TitleFact { name: tr!("Came out"), value: TitleAbout::day(released) }) }
        if let Some(awards) = awards && AppLanguage::is_english()
            && !awards.is_empty() { facts.push(TitleFact { name: tr!("Awards"), value: awards.to_owned() }) }
        if !countries.is_empty() { facts.push(TitleFact { name: tr!("Made in"), value: listed(&countries, TitleAbout::country) }) }
        facts
    }

    /// Most add-ons only know the day, and write it as midnight in London. Further west that would be the day before.
    fn day(released: Date) -> String {
        if released.since_1970() % 86_400.0 == 0.0 { released.formatted_in(Style::DayAndYear, &Calendar::with_offset(0, 1)) }
            else { released.formatted(Style::DayAndYear) }
    }

    /// Beside each other. There is room for three besides the directors, so the awards go under where it was made.
    pub fn columns(facts: &[TitleFact]) -> Vec<Vec<&TitleFact>> {
        match facts { [one, two, three, four, ..] => vec![vec![one], vec![two], vec![four, three]], _ => facts.iter().map(|fact| vec![fact]).collect() }
    }

    /// Over the page's end.
    pub fn title(details: &Details) -> String { tr!("About %@", details.name) }
    /// Over who directed it.
    pub fn directors(count: usize) -> String { if count == 1 { tr!("Director") } else { tr!("Directors") } }
    /// What a tap on a name does.
    /// - `is_known`: there is a page about them.
    pub fn hint(is_known: bool) -> String { if is_known { tr!("Shows what else they did") } else { tr!("Searches for more with this name") } }
}

impl TitleRef {
    /// A page about it that anyone can open, for passing it on. Only what IMDb numbers has one.
    pub fn page(&self) -> Option<Url> {
        let number = self.id.strip_prefix("tt")?;
        if !(1..=12).contains(&number.len()) || !number.bytes().all(|letter| letter.is_ascii_digit()) { return None }
        Url::parse(&format!("https://www.imdb.com/title/{}/", self.id)).ok()
    }
}
