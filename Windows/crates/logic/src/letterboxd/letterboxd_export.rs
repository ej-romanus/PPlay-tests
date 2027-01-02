//! Reads the file that Letterboxd makes for a member with "Export your data": tables of everything watched, rated and reviewed.

use super::{LetterboxdDiary, LetterboxdFeed, LetterboxdFilm};
use pplay_base::{Date, zip};
use rustc_hash::FxHashMap;

pub struct LetterboxdExport;

const WANTED: [&str; 5] = ["watched.csv", "ratings.csv", "diary.csv", "reviews.csv", "likes/films.csv"];
/// A row by the names in the first one.
type Row = FxHashMap<String, String>;

impl LetterboxdExport {
    /// `None` for a file that isn't one.
    pub fn read(file: &[u8], date: Date) -> Option<LetterboxdDiary> {
        let mut tables: FxHashMap<&'static str, Vec<u8>> = FxHashMap::default();
        for (path, data) in zip::files(file, |path| LetterboxdExport::table(path).is_some())? {
            if let Some(table) = LetterboxdExport::table(&path) { tables.entry(table).or_insert(data); }
        }
        LetterboxdExport::read_tables(&tables, date)
    }

    /// What the viewer deleted there is in the file too, in folders of its own.
    pub fn table(path: &str) -> Option<&'static str> {
        let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        if parts.contains(&"deleted") || parts.contains(&"orphaned") { return None }
        let end = parts[parts.len().saturating_sub(2)..].join("/");
        let wanted = |name: &str| WANTED.into_iter().find(|wanted| *wanted == name);
        if let Some(end) = wanted(&end) { return Some(end) }
        let (last, folders) = parts.split_last()?;
        if folders.last().is_some_and(|folder| ["lists", "likes"].contains(folder)) { return None }
        wanted(last)
    }

    fn read_tables(tables: &FxHashMap<&'static str, Vec<u8>>, date: Date) -> Option<LetterboxdDiary> {
        if !["watched.csv", "ratings.csv", "diary.csv"].iter().any(|name| tables.contains_key(name)) { return None }
        let mut films: FxHashMap<String, LetterboxdFilm> = FxHashMap::default();
        let rows = |name: &str| tables.get(name).map(|data| Table::read(data)).unwrap_or_default();
        let mut change = |row: &Row, is_new: bool, change: &dyn Fn(&mut LetterboxdFilm)| {
            let Some(name) = row.get("Name").filter(|name| !name.is_empty()) else { return };
            let year = row.get("Year").and_then(|year| year.parse().ok());
            let id = LetterboxdFilm::id_of(name, year);
            let film = if is_new { Some(films.entry(id).or_insert_with(|| LetterboxdFilm::new(name, year))) } else { films.get_mut(&id) };
            if let Some(film) = film { change(film) }
        };
        let day = |row: &Row, name: &str| row.get(name).filter(|day| LetterboxdFeed::is_day(day)).cloned();
        let rating = |row: &Row| LetterboxdFeed::rating(row.get("Rating").map(String::as_str));

        for row in rows("watched.csv") { change(&row, true, &|_| {}) }
        for row in rows("diary.csv") {
            change(&row, true, &|film| {
                if let Some(day) = day(&row, "Watched Date") && day.as_str() > film.watched_on.as_deref().unwrap_or_default() { film.watched_on = Some(day) }
                let written = day(&row, "Date").unwrap_or_default();
                if let Some(rating) = rating(&row) && written.as_str() >= film.rated_on.as_deref().unwrap_or_default() {
                    (film.rating, film.rated_on) = (Some(rating), Some(written));
                }
            });
        }
        // This table is right where the diary says something else: the rating can be changed later.
        for row in rows("ratings.csv") {
            let Some(rating) = rating(&row) else { continue };
            change(&row, true, &|film| {
                let day = day(&row, "Date").unwrap_or_default();
                (film.rating, film.rated_on, film.is_rating_sure) = (Some(rating), Some(film.rated_on.take().unwrap_or_default().max(day)), Some(true));
            });
        }
        for row in rows("reviews.csv") { change(&row, false, &|film| film.is_reviewed = true) }
        for row in rows("likes/films.csv") { change(&row, false, &|film| film.is_liked = true) }
        let mut films: Vec<(String, LetterboxdFilm)> = films.into_iter().collect();
        films.sort_unstable_by(|one, other| one.0.cmp(&other.0));
        Some(LetterboxdDiary::new(films.into_iter().map(|(_, film)| film).collect(), Some(date)))
    }
}

/// A table with commas between its fields. One with a comma, a quote or a new line in it stands in quotes.
pub struct Table;

impl Table {
    /// Each row by the names in the first one.
    pub fn read(data: &[u8]) -> Vec<Row> {
        let mut rows = Table::lines(data).into_iter();
        let Some(names) = rows.next() else { return Vec::new() };
        rows.filter(|row| row.len() > 1 || row.first().is_some_and(|field| !field.is_empty())).map(|row| {
            let mut named = Row::default();
            for (name, field) in names.iter().zip(row) { named.entry(name.clone()).or_insert(field); }
            named
        }).collect()
    }

    fn lines(data: &[u8]) -> Vec<Vec<String>> {
        let (mut rows, mut row, mut field, mut is_quoted) = (Vec::new(), Vec::new(), Vec::new(), false);
        let mut bytes = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data).iter().copied().peekable();
        fn close(field: &mut Vec<u8>, row: &mut Vec<String>) {
            row.push(String::from_utf8_lossy(field).into_owned());
            field.clear();
        }
        while let Some(byte) = bytes.next() {
            match byte {
                b'"' if is_quoted => if bytes.next_if_eq(&b'"').is_some() { field.push(byte) } else { is_quoted = false },
                _ if is_quoted => field.push(byte),
                b'"' => is_quoted = true,
                b',' => close(&mut field, &mut row),
                b'\n' => {
                    close(&mut field, &mut row);
                    rows.push(std::mem::take(&mut row));
                }
                b'\r' => {}
                _ => field.push(byte),
            }
        }
        if !field.is_empty() || !row.is_empty() {
            close(&mut field, &mut row);
            rows.push(row);
        }
        rows
    }
}
