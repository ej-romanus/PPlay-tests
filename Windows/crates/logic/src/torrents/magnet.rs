//! Links to films that people share with each other.

use crate::core::Url;
use crate::player::LinkParser;
use pplay_base::tr;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MagnetProblem { Invalid, TooNew }

impl std::fmt::Display for MagnetProblem {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        to.write_str(&match self {
            MagnetProblem::Invalid => tr!("This magnet link isn’t valid. Check that all of it was copied."),
            MagnetProblem::TooNew => tr!("PPlay can’t open this newer kind of magnet link. Look for one that has “btih” in it."),
        })
    }
}

impl std::error::Error for MagnetProblem {}

/// A link to a film that people share with each other, known by the fingerprint of its files.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Magnet {
    /// 40 hexadecimal digits, in small letters.
    hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub trackers: Vec<String>,
    /// Which of its files to play, counted from 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<i64>,
}

impl Magnet {
    pub fn hash(&self) -> &str { &self.hash }

    /// The same for every link to the same files.
    pub fn url(&self) -> Url { Url::parse(&format!("magnet:?xt=urn:btih:{}", self.hash)).expect("a fingerprint has only letters and digits") }

    /// For `Saved`.
    pub fn example() -> Magnet { Magnet { hash: "0".repeat(40), title: None, trackers: Vec::new(), file: None } }

    pub fn is_link(text: &str) -> bool {
        let text = text.trim();
        text.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("magnet:")) || text.len() == 40 && hexadecimal(text).is_some()
    }

    /// Takes a magnet link, or only the fingerprint from one.
    pub fn read(text: &str) -> Result<Magnet, MagnetProblem> {
        let text = text.trim();
        if !Magnet::is_link(text) { return Err(MagnetProblem::Invalid) }
        if let Some(hash) = hexadecimal(text) { return Ok(Magnet { hash, title: None, trackers: Vec::new(), file: None }) }
        // Many links are only partly encoded, and encoding the rest would take those twice.
        let parts: Vec<(&str, &str)> = text
            .split_once('?')
            .map_or("", |(_, query)| query)
            .split('&')
            .filter_map(|part| part.split_once('='))
            .filter(|part| !part.0.is_empty() && !part.1.is_empty())
            .collect();
        // Names can be numbered, as in "tr.1".
        let values = |name: &str| -> Vec<String> {
            parts
                .iter()
                .filter(|part| part.0.split('.').next().is_some_and(|one| one.eq_ignore_ascii_case(name)))
                .map(|part| LinkParser::decoded(&part.1.replace('+', " ")))
                .collect()
        };
        let starts = |topic: &str, kind: &str| topic.get(..kind.len()).is_some_and(|start| start.eq_ignore_ascii_case(kind));
        let topics = values("xt");
        let Some(hash) = topics.iter().filter(|topic| starts(topic, "urn:btih:")).find_map(|topic| hexadecimal(&topic[9..])) else {
            return Err(if topics.iter().any(|topic| starts(topic, "urn:btmh:")) { MagnetProblem::TooNew } else { MagnetProblem::Invalid });
        };
        let file = values("so").first().and_then(|files| files[..files.bytes().take_while(u8::is_ascii_digit).count()].parse().ok());
        Ok(Magnet { hash, title: values("dn").into_iter().next(), trackers: values("tr"), file })
    }

    /// Keeps what an earlier link to the same files knew.
    pub fn add(&mut self, earlier: &Magnet) {
        self.file = self.file.or(earlier.file);
        for tracker in &earlier.trackers { if !self.trackers.contains(tracker) { self.trackers.push(tracker.clone()) } }
    }
}

/// From 40 hexadecimal digits, or from the 32 letters and digits that older links have.
fn hexadecimal(text: &str) -> Option<String> {
    let text = text.to_lowercase();
    if text.len() == 40 { return text.bytes().all(|byte| byte.is_ascii_hexdigit()).then_some(text) }
    if text.len() != 32 { return None }
    let (mut digits, mut value, mut bits) = (String::with_capacity(40), 0u32, 0);
    for letter in text.bytes() {
        let place = match letter { b'a'..=b'z' => letter - b'a', b'2'..=b'7' => letter - b'2' + 26, _ => return None };
        value = value << 5 | place as u32;
        bits += 5;
        while bits >= 4 {
            bits -= 4;
            digits.push(char::from_digit(value >> bits, 16)?);
            value &= (1 << bits) - 1;
        }
    }
    Some(digits)
}
