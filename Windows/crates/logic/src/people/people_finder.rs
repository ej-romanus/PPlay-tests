//! Finds actors, directors and creators by their names, among those that PPlay ships with and those of the titles this device has asked
//! about. What is typed goes to nobody.

use super::{Faces, Person, Wikidata};
use crate::search::{NameFit, SearchName};
use pplay_base::places;
use rustc_hash::FxHashSet;
use std::borrow::Cow;
use std::sync::LazyLock;

/// Made away from the window's thread: PPlay ships with thousands of them.
#[derive(Clone, Default)]
pub struct PeopleFinder { people: Vec<(Cow<'static, Person>, SearchName)> }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoundPeople {
    /// The best known first.
    pub people: Vec<Person>,
    /// One of them is meant for certain: with the whole name, or with the first and the last one begun.
    pub is_sure: bool,
}

impl PeopleFinder {
    pub const MOST: usize = 8;

    /// - `known`: the ones on this device, the best known first.
    pub fn new(known: Vec<Person>) -> PeopleFinder { PeopleFinder::of(PeopleFinder::shipped().iter().map(Cow::Borrowed).chain(known.into_iter().map(Cow::Owned))) }

    pub fn of(people: impl IntoIterator<Item = Cow<'static, Person>>) -> PeopleFinder {
        let (mut had, mut all) = (FxHashSet::default(), Vec::new());
        for person in people {
            if !had.insert(person.id.clone()) { continue }
            let name = SearchName::new(&person.name);
            all.push((person, name));
        }
        PeopleFinder { people: all }
    }

    /// People.tsv, which `scripts/taste/names.py` writes. Without it, those on the device are all there are.
    pub fn shipped() -> &'static [Person] {
        static SHIPPED: LazyLock<Vec<Person>> = LazyLock::new(|| places::resource("People.tsv").map(|file| PeopleFinder::read(&file)).unwrap_or_default());
        &SHIPPED
    }

    /// A line for each, the best known first: their number at Wikidata, their name, the file of their picture and who they are.
    pub fn read(file: &[u8]) -> Vec<Person> {
        String::from_utf8_lossy(file).split('\n').filter_map(|line| {
            let mut parts = line.split('\t');
            let (Some(number), Some(name), Some(picture), Some(about), None) = (parts.next(), parts.next(), parts.next(), parts.next(), parts.next()) else { return None };
            let id = Wikidata::number(Some(number)).filter(|_| !name.is_empty())?;
            let picture = if picture.is_empty() { None } else { Faces::small(&format!("http://commons.wikimedia.org/wiki/Special:FilePath/{}", written(picture))) };
            Some(Person { id, name: name.to_owned(), picture, about: (!about.is_empty()).then(|| about.to_owned()) })
        }).collect()
    }

    pub fn find(&self, text: &str) -> FoundPeople {
        let typed = SearchName::new(text);
        let long = typed.letter_count();
        if !(long > 2 || long > 1 && typed.is_enough() && !typed.plain().is_ascii()) { return FoundPeople::default() }
        let (mut whole, mut some, mut near): (Vec<&Person>, Vec<&Person>, Vec<&Person>) = Default::default();
        for (person, name) in &self.people {
            if let Some(found) = name.matching(&typed, false) {
                // Four letters begin a first name as easily as a title: "heat" isn't a Heather.
                let is_whole = found.fit == Some(NameFit::Whole);
                if found.is_short || !(is_whole || typed.count() > 1 || long > 4 || name.has_word(&typed)) { continue }
                if is_whole { whole.push(person) } else { some.push(person) }
            } else if typed.count() > 1 && whole.is_empty() && some.is_empty() && near.len() < PeopleFinder::MOST && typed.count() == name.count()
                && name.matching(&typed, true).is_some() {
                near.push(person)
            }
        }
        let is_sure = !whole.is_empty() || typed.count() > 1;
        whole.append(&mut some);
        if whole.is_empty() { return FoundPeople { people: near.into_iter().cloned().collect(), is_sure: false } }
        FoundPeople { people: whole.into_iter().take(PeopleFinder::MOST).cloned().collect(), is_sure }
    }
}

/// As a part of an address: every letter with a meaning of its own there is encoded.
fn written(name: &str) -> String { name.replace('%', "%25").replace('?', "%3F").replace('#', "%23") }
