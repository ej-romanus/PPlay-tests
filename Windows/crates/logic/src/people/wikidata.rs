//! Questions to Wikidata, an open list that anyone may ask. It gets a title's number on IMDb or a number of its own, never more.

use crate::core::Url;
use rustc_hash::FxHashMap;
use serde::Deserialize;

pub struct Wikidata;

impl Wikidata {
    pub fn address(question: &str) -> Option<Url> {
        Url::parse_with_params("https://query.wikidata.org/sparql", [("format", "json"), ("query", question)]).ok()
    }

    /// What it found, each with its values by their names. `None` for what isn't an answer.
    pub fn rows(answer: &[u8]) -> Option<Vec<FxHashMap<String, String>>> {
        #[derive(Deserialize)]
        struct Answer { results: Results }
        #[derive(Deserialize)]
        struct Results { bindings: Vec<FxHashMap<String, Word>> }
        #[derive(Deserialize)]
        struct Word { value: String }
        let answer: Answer = serde_json::from_slice(answer).ok()?;
        Some(answer.results.bindings.into_iter().map(|row| row.into_iter().map(|(name, word)| (name, word.value)).collect()).collect())
    }

    /// IMDb's number of a title, "tt0111161". Nothing else is put into a question.
    pub fn is_title(id: &str) -> bool { id.strip_prefix("tt").is_some_and(is_number) }

    /// Its own number, "Q43416", also at the end of an address.
    pub fn number(text: Option<&str>) -> Option<String> {
        let last = text?.split('/').rfind(|part| !part.is_empty())?;
        last.strip_prefix('Q').is_some_and(is_number).then(|| last.to_owned())
    }

    /// The day of "1999-03-31T00:00:00Z". Years before Christ and other oddities have none.
    pub fn day(text: Option<&str>) -> Option<String> {
        let day = text?.get(..10)?;
        day.bytes().enumerate().all(|(at, byte)| if at == 4 || at == 7 { byte == b'-' } else { byte.is_ascii_digit() }).then(|| day.to_owned())
    }
}

/// So many digits as IMDb and Wikidata have at most.
fn is_number(text: &str) -> bool { (1..=12).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit()) }
