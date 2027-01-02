//! The few words over the film that say what it is.

use pplay_base::tr;

use crate::look::FormatBadge;
use crate::player::{Height, SoundFormat, TrackSound};

/// The few words over the film that say what it is, such as "4K", "Dolby Vision" and "Atmos". They come from what the player
/// says about itself, so they are about what plays and not about what an add-on promised.
pub struct FilmLabels;

impl FilmLabels {
    /// - `rows`: names and values of what the player says about itself.
    /// - `track`: the sound track that is on, which can know more than its player says.
    pub fn all<'a>(rows: impl Iterator<Item = (&'a str, &'a str)> + Clone, track: Option<&TrackSound>) -> Vec<FormatBadge> {
        let value = |name: String| rows.clone().find(|row| row.0 == name).map_or("", |row| row.1);
        let picture = [FilmLabels::size(value(tr!("Video"))), light(value(tr!("Range")))].into_iter().flatten().map(FormatBadge::new);
        picture.chain(sound(value(tr!("Sound")), track)).map(FormatBadge::without_line).collect()
    }

    /// From "HEVC 3840×1600". Films are cut to all kinds of heights, so the width counts too.
    pub fn size(video: &str) -> Option<&'static str> {
        let (one, other) = video.split(' ').rfind(|word| !word.is_empty())?.split_once('×')?;
        let (one, other) = (one.parse::<i64>().ok()?, other.parse::<i64>().ok()?);
        if one <= 0 || other <= 0 { return None }
        // One that stands upright is as good as the same one on its side.
        let (width, height) = (one.max(other), one.min(other));
        Some(match () {
            () if width >= 7000 || height >= 4000 => "8K",
            () if width >= 3200 || height >= 1800 => "4K",
            () if width >= 2400 || height >= 1300 => "1440p",
            () if width >= 1700 || height >= 960 => "1080p",
            () if width >= 1100 || height >= 680 => "720p",
            () => "SD",
        })
    }
}

fn light(range: &str) -> Option<&'static str> {
    if range.starts_with("Dolby Vision") { return Some("Dolby Vision") }
    if range.starts_with("HDR10+") { return Some("HDR10+") }
    range.starts_with('H').then_some("HDR")
}

/// From "Dolby Atmos", "DTS:X" and "TRUEHD 7.1". Stereo isn't worth a word.
fn sound(sound: &str, track: Option<&TrackSound>) -> Option<FormatBadge> {
    let first = sound.split(' ').find(|word| !word.is_empty()).filter(|_| sound != tr!("None"))?;
    let of = |height| Some(FormatBadge::short(&SoundFormat { height: Some(height), ..SoundFormat::default() }));
    if sound.contains("Atmos") { return of(Height::Atmos) }
    if sound == "DTS:X" { return of(Height::DtsX) }
    let mut format = match track.filter(|track| !track.codec.is_empty()) {
        Some(track) => track.format(),
        None => TrackSound { codec: first.to_owned(), ..TrackSound::default() }.format(),
    };
    // It would have said so.
    format.height = None;
    if format.speakers == 0 {
        format.speakers = match sound.split(' ').rfind(|word| !word.is_empty()) { Some("5.1") => 6, Some("6.1") => 7, Some("7.1") => 8, _ => 0 };
    }
    (6..=8).contains(&format.speakers).then(|| FormatBadge::short(&format))
}
