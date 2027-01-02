//! The notices of the open-source software in the app, from the texts that are built into it.

use crate::shell::Licence;
use pplay_base::order::standard_compare;
use pplay_base::places;

/// Lists of many libraries have a line of these between them.
const LINE: &str = "\n================================================================\n";

/// Reads every bundled licence and credit text, split into individual entries in standard order.
pub fn read_licences() -> Vec<Licence> {
    let mut parts: Vec<(String, String)> = Vec::new();
    for file in places::resources().filter(is_licence) {
        let Some(bytes) = places::resource(file) else { continue };
        let Ok(text) = std::str::from_utf8(&bytes) else { continue };
        let split: Vec<&str> = text.split(LINE).collect();
        if split.len() > 1 {
            for part in split.into_iter().skip(1) {
                let name = part.lines().next().unwrap_or_default().to_owned();
                parts.push((name, part.to_owned()));
            }
        } else {
            let name = file.rsplit('/').next().unwrap_or(file);
            let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
            parts.push((stem.to_owned(), text.to_owned()));
        }
    }
    parts.sort_by(|one, other| standard_compare(&one.0, &other.0));
    parts.into_iter().enumerate().map(|(id, (name, text))| Licence { id: id as i64, name, text }).collect()
}

fn is_licence(name: &&str) -> bool {
    name.starts_with("Licences/") || [" font.txt", " icons.txt", " ratings.txt", " network.txt"].iter().any(|end| name.ends_with(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_licences_are_read_and_sorted() {
        let licences = read_licences();
        assert!(licences.len() > 50, "expected core/library licences, found {}", licences.len());
        assert!(licences.iter().any(|licence| licence.name.contains("font")), "missing font credits");
        assert!(licences.iter().any(|licence| licence.name.starts_with("adler2")), "missing core crate licences");
        for pair in licences.windows(2) {
            assert_ne!(standard_compare(&pair[0].name, &pair[1].name), std::cmp::Ordering::Greater, "{} before {}", pair[0].name, pair[1].name);
        }
    }
}
