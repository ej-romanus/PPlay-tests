//! How well known titles are, and by which other names.

use super::SearchName;
use pplay_base::places;
use rustc_hash::FxHashMap;
use std::sync::{Arc, LazyLock};

/// SearchNames.tsv was written by hand: a line has a title's number at IMDb, how many know it (0 for few, 3 for everybody, or nothing), and names
/// that people type for it, with "|" between them. A fourth part has its names in other languages, which `scripts/taste/names.py` writes.
#[derive(Default)]
pub struct SearchNames {
    pub known: FxHashMap<String, i64>,
    /// Ready to be compared.
    pub others: FxHashMap<String, Arc<[SearchName]>>,
}

impl SearchNames {
    pub fn shared() -> &'static SearchNames {
        static SHARED: LazyLock<SearchNames> = LazyLock::new(|| SearchNames::read(&places::resource("SearchNames.tsv").unwrap_or_default()));
        &SHARED
    }

    pub fn read(file: &[u8]) -> SearchNames {
        let mut names = SearchNames::default();
        for line in String::from_utf8_lossy(file).split('\n') {
            let mut parts = line.split('\t');
            let (Some(id), Some(known)) = (parts.next(), parts.next()) else { continue };
            if let Ok(known) = known.parse() { names.known.insert(id.to_owned(), known); }
            let others: Arc<[SearchName]> = parts.flat_map(|part| part.split('|')).filter(|name| !name.is_empty()).map(SearchName::new).collect();
            if !others.is_empty() { names.others.insert(id.to_owned(), others); }
        }
        names
    }
}
