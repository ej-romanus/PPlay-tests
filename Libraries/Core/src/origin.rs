//! Where titles were made. Add-ons say it with a title's details, but stremio-core has no place for
//! it, so it is read from their answers on the way in.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Deserialize;

/// More than anyone opens in one go. After that it starts over.
const MOST: usize = 2000;

#[derive(Default)]
pub(crate) struct Origins(Mutex<HashMap<String, Vec<String>>>);

#[derive(Deserialize)]
struct Answer {
    meta: Option<Meta>,
}

#[derive(Deserialize)]
struct Meta {
    id: String,
    country: Option<Country>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Country {
    Text(String),
    List(Vec<String>),
    Other(serde::de::IgnoredAny),
}

impl Origins {
    /// Remembers what an answer says. Anything else in it is the core's business.
    pub(crate) fn learn(&self, answer: &[u8]) {
        let Ok(Answer { meta: Some(Meta { id, country: Some(country) }) }) =
            serde_json::from_slice(answer)
        else {
            return;
        };
        let names = match country {
            Country::Text(text) => text.split(',').map(str::to_owned).collect(),
            Country::List(list) => list,
            Country::Other(_) => vec![],
        };
        let names = names.iter().map(|name| name.trim()).filter(|name| !name.is_empty());
        let names: Vec<_> = names.map(str::to_owned).collect();
        if names.is_empty() {
            return;
        }
        let mut known = self.0.lock().unwrap_or_else(|held| held.into_inner());
        if known.len() >= MOST {
            known.clear();
        }
        known.insert(id, names);
    }

    /// The countries, the main one first. Empty if no add-on said it.
    pub(crate) fn of(&self, title: &str) -> Vec<String> {
        let known = self.0.lock().unwrap_or_else(|held| held.into_inner());
        known.get(title).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(answer: &str) -> Vec<String> {
        let origins = Origins::default();
        origins.learn(answer.as_bytes());
        origins.of("tt1")
    }

    #[test]
    fn countries_come_as_text_or_as_a_list() {
        let both = ["South Korea", "United States"];
        assert_eq!(after(r#"{"meta":{"id":"tt1","country":"South Korea, United States"}}"#), both);
        let list = r#"{"meta":{"id":"tt1","country":["South Korea"," United States",""]}}"#;
        assert_eq!(after(list), both);
        for nothing in [
            r#"{"meta":{"id":"tt1","country":null}}"#,
            r#"{"meta":{"id":"tt1","country":7}}"#,
            r#"{"meta":{"id":"tt2","country":"Japan"}}"#,
            r#"{"meta":null}"#,
            r#"{"metas":[]}"#,
            "<html>",
        ] {
            assert!(after(nothing).is_empty(), "{nothing}");
        }
    }
}
