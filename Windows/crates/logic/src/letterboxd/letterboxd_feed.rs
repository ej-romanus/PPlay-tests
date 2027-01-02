//! Reads the feed of a member's diary, which Letterboxd offers to everyone. It has the newest entries, and lists between them.

use super::LetterboxdEntry;
use pplay_base::{Calendar, Date};
use roxmltree::{Document, Node};

pub struct LetterboxdFeed;

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

impl LetterboxdFeed {
    /// `None` for what isn't such a feed.
    pub fn read(data: &[u8]) -> Option<Vec<LetterboxdEntry>> {
        let text = String::from_utf8_lossy(data);
        let page = Document::parse(text.trim_start_matches('\u{feff}')).ok()?;
        if !page.descendants().any(|part| part.has_tag_name("rss")) { return None }
        Some(page.descendants().filter(|part| part.has_tag_name("item")).filter_map(entry).collect())
    }

    pub fn rating(text: Option<&str>) -> Option<f64> { text?.parse().ok().filter(|rating| (0.5..=5.0).contains(rating)) }

    /// The text itself, when it is a day.
    pub fn is_day(text: &str) -> bool {
        text.len() == 10 && text.bytes().enumerate().all(|(at, byte)| if at == 4 || at == 7 { byte == b'-' } else { byte.is_ascii_digit() })
    }

    /// As it is in Greenwich.
    pub fn day(date: Date) -> String { date.iso_day() }
}

/// A list has no film.
fn entry(item: Node) -> Option<LetterboxdEntry> {
    let text = |is_theirs: bool, name: &str| {
        item.children().filter(|part| part.tag_name().name() == name && part.tag_name().namespace().is_some() == is_theirs).last().map(|part| part.text().unwrap_or_default().trim())
    };
    let name = text(true, "filmTitle").filter(|name| !name.is_empty())?;
    let watched = text(true, "watchedDate").filter(|day| LetterboxdFeed::is_day(day));
    let written = text(false, "pubDate").and_then(written).or_else(|| watched.map(str::to_owned))?;
    Some(LetterboxdEntry {
        name: name.to_owned(), year: text(true, "filmYear").and_then(|year| year.parse().ok()), rating: LetterboxdFeed::rating(text(true, "memberRating")), day: written,
        watched_on: watched.map(str::to_owned), is_liked: text(true, "memberLike") == Some("Yes"), is_review: text(false, "guid").is_some_and(|guid| guid.contains("-review-")),
    })
}

/// "Thu, 24 Dec 2026 06:44:44 +1300" becomes "2026-12-23".
fn written(text: &str) -> Option<String> {
    let mut parts = text.split_once(',')?.1.split_whitespace();
    let day: i64 = parts.next()?.parse().ok()?;
    let month = parts.next()?;
    let month = MONTHS.iter().position(|name| *name == month)? as i64 + 1;
    let year: i64 = parts.next()?.parse().ok()?;
    let mut time = parts.next()?.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    let place = parts.next()?;
    let ahead = if place == "GMT" { 0 } else {
        let (sign, digits) = (match place.chars().next()? { '+' => 1, '-' => -1, _ => return None }, place.get(1..)?);
        let number: i32 = digits.parse().ok().filter(|_| digits.len() == 4)?;
        sign * (number / 100 * 3600 + number % 100 * 60)
    };
    Calendar::with_offset(ahead, 1).date(year, month, day, hour, minute, second).map(LetterboxdFeed::day)
}
