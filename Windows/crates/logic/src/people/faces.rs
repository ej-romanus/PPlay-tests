//! Who plays in a title and who made it, from Wikidata. What it says stays on this device for some weeks.

use super::{Person, Wikidata};
use crate::anime::{Fetch, KeptAnswers, Now, PublicList};
use crate::core::{Url, address};
use pplay_base::dates::Date;
use pplay_base::order::folded;
use pplay_base::{blocking, places};
use rustc_hash::FxHashMap;
use std::path::Path;
use std::rc::Rc;

pub struct Faces {
    /// By their names, written plainly.
    known: KeptAnswers<FxHashMap<String, Person>>,
}

pplay_base::shared!(Faces);

impl Faces {
    const DAY: f64 = 24.0 * 60.0 * 60.0;

    fn new() -> Faces { Faces::with(places::cache(), PublicList::live(), Rc::new(Date::now)) }

    pub fn with(folder: impl AsRef<Path>, fetch: Fetch, now: Now) -> Faces {
        // Those of a new title come after some days.
        Faces {
            known: KeptAnswers::new(folder.as_ref().join("People.json"), 400, fetch, now, Faces::read, None, |all| {
                if all.is_empty() { 5.0 * Faces::DAY } else { 45.0 * Faces::DAY }
            }),
        }
    }

    /// Those it knows among these names. A list of its own has none for a title that IMDb doesn't number.
    pub async fn people(&self, names: &[String], title: &str) -> FxHashMap<String, Person> {
        if names.is_empty() { return FxHashMap::default() }
        let Some(address) = Faces::address(title) else { return FxHashMap::default() };
        let Some(all) = self.known.value(title, address).await else { return FxHashMap::default() };
        names.iter().filter_map(|name| Some((name.clone(), all.get(&Faces::plain(name))?.clone()))).collect()
    }

    /// Everyone of the titles that were asked about, those in the most of them first.
    pub async fn everyone(&self) -> Vec<Person> {
        let all = self.known.all().await;
        blocking(move || Faces::by_count(all)).await
    }

    fn by_count(all: Vec<FxHashMap<String, Person>>) -> Vec<Person> {
        let mut places: FxHashMap<String, usize> = FxHashMap::default();
        let mut people: Vec<(usize, Person)> = Vec::new();
        for person in all.into_iter().flat_map(FxHashMap::into_values) {
            match places.get(&person.id) {
                Some(place) => people[*place].0 += 1,
                None => {
                    places.insert(person.id.clone(), people.len());
                    people.push((1, person));
                }
            }
        }
        // Equal ones would stand in another order each time.
        people.sort_by(|one, other| other.0.cmp(&one.0).then_with(|| one.1.id.cmp(&other.1.id)));
        people.into_iter().map(|(_, person)| person).collect()
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) { self.known.flush().await }

    /// P345 is the number on IMDb, P161 who plays, P725 who lends their voice, P57 who directed, P170 who created, P18 a picture.
    /// `None` for a title without a number of IMDb's.
    pub fn address(title: &str) -> Option<Url> {
        if !Wikidata::is_title(title) { return None }
        Wikidata::address(&format!(
            "SELECT ?person ?name ?picture ?about WHERE {{ ?title wdt:P345 \"{title}\"; (wdt:P161|wdt:P725|wdt:P57|wdt:P170) ?person. \
             ?person rdfs:label ?name. FILTER(LANG(?name) IN (\"en\",\"mul\")) OPTIONAL {{ ?person wdt:P18 ?picture }} \
             OPTIONAL {{ ?person schema:description ?about. FILTER(LANG(?about) = \"en\") }} }} LIMIT 600"))
    }

    pub fn read(answer: &[u8]) -> Option<FxHashMap<String, Person>> {
        let mut found: FxHashMap<String, Person> = FxHashMap::default();
        for mut row in Wikidata::rows(answer)? {
            let (Some(id), Some(name)) = (Wikidata::number(row.get("person").map(String::as_str)), row.remove("name")) else { continue };
            let (key, picture) = (Faces::plain(&name), row.get("picture").and_then(|picture| Faces::small(picture)));
            // Someone with several pictures comes once for each of them.
            match found.get_mut(&key) {
                None => { found.insert(key, Person { id, name, picture, about: row.remove("about") }); }
                Some(person) => if person.id == id && person.picture.is_none() { person.picture = picture },
            }
        }
        Some(found)
    }

    /// The originals can be of any size. This one is made there already, because it is one of the usual widths.
    pub fn small(picture: &str) -> Option<Url> {
        let mut parts = address(picture).filter(|address| address.host_str() == Some("commons.wikimedia.org"))?;
        parts.set_scheme("https").ok()?;
        parts.set_query(Some("width=250"));
        Some(parts)
    }

    /// Lists disagree about accents, capitals and dots.
    pub fn plain(name: &str) -> String { let mut name = folded(name); name.retain(char::is_alphanumeric); name }

    /// "KR" for Keanu Reeves.
    pub fn initials(name: &str) -> String {
        let mut words = name.split(' ').filter(|word| !word.is_empty());
        let (first, last) = (words.next(), words.next_back());
        [first, last].into_iter().flatten().filter_map(|word| word.chars().next()).flat_map(char::to_uppercase).collect()
    }
}
