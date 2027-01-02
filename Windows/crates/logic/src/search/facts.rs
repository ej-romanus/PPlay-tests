//! What Wikidata knows of the best-known films and series.

#[cfg(debug_assertions)]
use crate::core::Demo;
use crate::core::{Poster, PosterShape};
use crate::home::HomePlan;
use crate::people::Wikidata;
use crate::pictures::usual;
use pplay_base::places;
#[cfg(debug_assertions)]
use pplay_base::{exec, net};
use std::borrow::Cow;
use std::sync::OnceLock;

/// What Wikidata knows of the best-known films and series, for questions such as "longest film" or "most Oscars". It comes with PPlay, so
/// nothing is asked of anyone. `scripts/facts` makes the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fact {
    pub id: Cow<'static, str>,
    pub r#type: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub year: Option<i64>,
    pub minutes: Option<i64>,
    /// In two letters, "KR".
    pub countries: Vec<Cow<'static, str>>,
    pub genres: Vec<Cow<'static, str>>,
    /// Who directed a film or created a series, and who plays in it, as Wikidata's numbers.
    pub makers: Vec<i32>,
    pub cast: Vec<i32>,
    pub oscars: i64,
    pub is_best_picture: bool,
    pub emmys: i64,
    pub metacritic: Option<i64>,
    pub tomatoes: Option<i64>,
    /// What it took in cinemas, in dollars.
    pub money: Option<f64>,
    pub seasons: Option<i64>,
    /// In how many languages Wikipedia writes about it.
    pub fame: i64,
}

impl Fact {
    pub fn poster(&self) -> Poster {
        Poster {
            id: self.id.to_string(),
            r#type: self.r#type.to_string(),
            name: self.name.to_string(),
            poster: usual("poster", &self.id),
            shape: PosterShape::Poster,
            release: self.year.map(|year| year.to_string()),
            genres: self.genres.iter().map(|genre| genre.to_string()).collect(),
            background: usual("background", &self.id),
            has_oscar: (self.oscars > 0).then_some(true),
            ..Poster::default()
        }
    }
}

pub struct FactTable;

impl FactTable {
    pub const GENRES: [&'static str; 20] = ["Action", "Adventure", "Animation", "Biography", "Comedy", "Crime", "Documentary", "Drama", "Family", "Fantasy", "History", "Horror",
                                            "Music", "Mystery", "Romance", "Sci-Fi", "Sport", "Thriller", "War", "Western"];

    /// Read at the first question. That takes a moment, so it is never asked for on the window's thread.
    pub fn shipped() -> &'static [Fact] {
        static SHIPPED: OnceLock<Vec<Fact>> = OnceLock::new();
        SHIPPED.get_or_init(|| {
            #[cfg(debug_assertions)]
            if Demo::is_on() { return demo().unwrap_or_default() }
            places::resource("Facts.tsv").map(FactTable::read).unwrap_or_default()
        })
    }

    /// The names stay where they are in the file, which is kept for as long as the app runs.
    pub fn read(file: Cow<'static, [u8]>) -> Vec<Fact> {
        let file: &'static [u8] = match file { Cow::Borrowed(file) => file, Cow::Owned(file) => file.leak() };
        file.split(|byte| *byte == b'\n').filter_map(|line| FactTable::fact(std::str::from_utf8(line).ok()?)).collect()
    }

    fn fact(line: &'static str) -> Option<Fact> {
        let mut parts = [""; 16];
        let mut count = 0;
        for part in line.split('\t').take(16) {
            parts[count] = part;
            count += 1;
        }
        let r#type = match parts[1] { "M" => HomePlan::FILMS, "S" => HomePlan::SERIES, _ => return None };
        if count < 16 || !Wikidata::is_title(parts[0]) || parts[2].is_empty() { return None }
        let people = |part: &str| -> Vec<i32> { part.split(',').filter_map(|number| number.trim_start_matches('Q').parse().ok()).collect() };
        let oscars = parts[9].trim_matches(|letter: char| !letter.is_ascii_digit());
        Some(Fact {
            id: parts[0].into(),
            r#type: r#type.into(),
            name: parts[2].into(),
            year: parts[3].parse().ok(),
            minutes: parts[4].parse().ok(),
            countries: parts[5].split(',').filter(|code| !code.is_empty()).map(Cow::Borrowed).collect(),
            genres: parts[6].bytes().filter_map(|letter| FactTable::GENRES.get(usize::from(letter).checked_sub(97)?)).map(|genre| Cow::Borrowed(*genre)).collect(),
            makers: people(parts[7]),
            cast: people(parts[8]),
            oscars: oscars.parse().unwrap_or(0),
            is_best_picture: parts[9].contains('*'),
            emmys: parts[10].parse().unwrap_or(0),
            metacritic: parts[11].parse().ok(),
            tomatoes: parts[12].parse().ok(),
            money: parts[13].parse().ok().map(|millions: f64| millions * 1_000_000.0),
            seasons: parts[14].parse().ok(),
            fame: parts[15].parse().unwrap_or(0),
        })
    }

    /// The two letters of a country that a description can name.
    pub fn code(country: &str) -> Option<&'static str> { CODES.iter().find(|(name, _)| *name == country).map(|(_, code)| *code) }

    pub fn codes(countries: &[impl AsRef<str>]) -> Vec<&'static str> { countries.iter().filter_map(|country| FactTable::code(country.as_ref())).collect() }

    pub fn countries() -> impl Iterator<Item = &'static str> { CODES.iter().map(|(name, _)| *name) }
}

/// The demo has titles of its own.
#[cfg(debug_assertions)]
fn demo() -> Option<Vec<Fact>> {
    let place = Demo::server()?.join("facts.tsv").ok()?;
    let answer = exec::run_until(net::fetch(net::Ask::get(place))).ok().filter(net::Answer::is_ok)?;
    Some(FactTable::read(Cow::Owned(answer.body.to_vec())))
}

const CODES: [(&str, &str); 34] = [
    ("United Kingdom", "GB"), ("France", "FR"), ("Japan", "JP"), ("South Korea", "KR"), ("Spain", "ES"), ("Germany", "DE"), ("Italy", "IT"), ("Canada", "CA"),
    ("Australia", "AU"), ("India", "IN"), ("Denmark", "DK"), ("Sweden", "SE"), ("Norway", "NO"), ("Finland", "FI"), ("Iceland", "IS"), ("China", "CN"),
    ("Hong Kong", "HK"), ("Taiwan", "TW"), ("Ireland", "IE"), ("Mexico", "MX"), ("Netherlands", "NL"), ("Turkey", "TR"), ("Brazil", "BR"), ("Poland", "PL"),
    ("United States", "US"), ("Belgium", "BE"), ("Austria", "AT"), ("Switzerland", "CH"), ("Argentina", "AR"), ("Thailand", "TH"), ("Iran", "IR"), ("Russia", "RU"),
    ("Israel", "IL"), ("New Zealand", "NZ"),
];
