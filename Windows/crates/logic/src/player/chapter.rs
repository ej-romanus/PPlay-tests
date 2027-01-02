//! The parts of a film that its file marks.

use std::sync::LazyLock;

use crate::player::pattern::Pattern;

#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    /// Empty for one that only has a number.
    pub title: String,
    pub start: f64,
    pub end: f64,
}

impl Chapter {
    pub fn new(title: impl Into<String>, start: f64, end: f64) -> Chapter { Chapter { title: title.into(), start, end } }

    pub fn length(&self) -> f64 { self.end - self.start }

    /// - `marks`: names and starts, in order.
    /// - `length`: of the film, or 0 while that isn't known. The last chapter then has no length either.
    pub fn all(marks: &[(impl AsRef<str>, f64)], length: f64) -> Vec<Chapter> {
        let marks: Vec<(&str, f64)> = marks
            .iter()
            .map(|(title, start)| (title.as_ref(), *start))
            .filter(|(_, start)| start.is_finite() && *start >= 0.0 && (length <= 0.0 || !length.is_finite() || *start < length))
            .collect();
        marks.iter().enumerate().map(|(at, (title, start))| {
            let end = marks.get(at + 1).map_or(if length.is_finite() { start.max(length) } else { *start }, |next| next.1);
            Chapter { title: name(title), start: *start, end }
        }).collect()
    }

    /// The one that is on screen then.
    pub fn at(chapters: &[Chapter], time: f64) -> Option<&Chapter> { chapters.iter().rfind(|chapter| chapter.start <= time) }
}

/// "Chapter 04" and "00:12:31.100" say no more than the mark itself does.
fn name(title: &str) -> String {
    static NUMBER: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^\W*(?:chapter|chapitre|kapitel|cap[ií]tulo|capitolo|глава|part|章)?[\W\d]*$"));
    let title = title.trim();
    if NUMBER.is_in(title) { String::new() } else { title.to_owned() }
}
