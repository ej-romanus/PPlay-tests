use crate::languages::folded;
use unicode_normalization::char::is_combining_mark;

pub struct FilmName;

impl FilmName {
    /// Only letters and numbers, without accents and capitals. A name that has neither stays as it is.
    pub fn plain(name: &str) -> String {
        // Hundreds of titles are compared at a time, and most names have nothing but plain letters.
        let mut small = String::with_capacity(name.len());
        for letter in name.bytes() {
            match letter {
                b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => small.push(letter.to_ascii_lowercase() as char),
                b'&' => small.push_str("and"),
                0x80.. => return FilmName::folded(name),
                _ => {}
            }
        }
        if small.is_empty() { name.to_owned() } else { small }
    }

    fn folded(name: &str) -> String {
        let name_with_and = name.replace('&', "and");
        let plain: String = folded(&name_with_and).chars().filter(|letter| letter.is_alphanumeric() || is_combining_mark(*letter)).collect();
        if plain.is_empty() { name.to_owned() } else { plain }
    }
}

pub struct FilmYears;

impl FilmYears {
    /// "2024–2026" is from 2024.
    pub fn year(release: Option<&str>) -> Option<i64> { let year = release?; year.get(..4).unwrap_or(year).parse().ok() }

    /// A film can come out a year later in another country. An unknown year fits every other.
    pub fn fit(year: Option<i64>, other: Option<i64>) -> bool { year.zip(other).is_none_or(|(year, other)| (year - other).abs() <= 1) }
}
