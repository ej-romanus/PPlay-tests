//! What was in a source's file when it played.

use crate::core::Source;
use crate::player::{InfoRow, SoundFormat, TrackSound};
use pplay_base::{Date, Settings, tr};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::BTreeMap;

/// What was in a source's file when it played. Names promise things and leave things out, and the player knows.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OpenedFile {
    pub width: i64,
    pub height: i64,
    /// As the player says it, such as "Dolby Vision 8", "HDR10" and "SDR".
    pub range: String,
    /// "HEVC". Empty when it isn't known.
    pub codec: String,
    /// The best there is in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<SoundFormat>,
}

#[derive(Serialize, Deserialize)]
struct Kept { file: OpenedFile, at: Date }

#[derive(Deserialize)]
struct Age { at: Date }

/// The files that are kept, ready to look many sources up in. Only those that are asked for are read.
#[derive(Default)]
pub struct OpenedFiles { all: BTreeMap<String, Box<RawValue>> }

impl OpenedFiles {
    pub fn get(&self, source: &Source) -> Option<OpenedFile> { self.named(&OpenedFile::key_of(source)) }

    pub fn named(&self, key: &str) -> Option<OpenedFile> {
        self.all.get(key).and_then(|kept| serde_json::from_str::<Kept>(kept.get()).ok()).map(|kept| kept.file)
    }

    pub fn len(&self) -> usize { self.all.len() }
    pub fn is_empty(&self) -> bool { self.all.is_empty() }
}

const PLACE: &str = "OpenedFiles";

impl OpenedFile {
    /// `None` before the player knows.
    pub fn found(rows: &[InfoRow], sounds: &[TrackSound]) -> Option<OpenedFile> {
        let value = |name: String| rows.iter().find(|row| row.name == name).map_or("", |row| &row.value);
        let video: Vec<&str> = value(tr!("Video")).split(' ').filter(|part| !part.is_empty()).collect();
        let numbers: Vec<i64> = video.last()?.split('×').filter_map(|part| part.parse().ok()).collect();
        let [width, height] = numbers[..] else { return None };
        if width <= 0 || height <= 0 { return None }
        let mut best: Option<SoundFormat> = None;
        for format in sounds.iter().filter(|sound| !sound.is_separate).map(TrackSound::format) {
            let Some(codec) = format.codec else { continue };
            let is_better = best.is_none_or(|so| so.codec.is_none_or(|before| codec < before || codec == before && format.speakers > so.speakers));
            if is_better { best = Some(format) }
        }
        // Nothing is stored again for the player here, so what it says is what the file holds.
        let codec = if video.len() < 2 { "" } else { video[0] };
        Some(OpenedFile { width, height, range: value(tr!("Range")).to_owned(), codec: codec.to_owned(), sound: best })
    }

    /// So many are kept.
    pub const MOST: usize = 400;

    pub fn known() -> OpenedFiles { OpenedFiles { all: Settings::json(PLACE).unwrap_or_default() } }

    pub fn keep(&self, key: &str) { self.keep_at(key, Date::now()) }

    pub fn keep_at(&self, key: &str, now: Date) {
        let mut all = OpenedFile::known().all;
        let Ok(kept) = serde_json::value::to_raw_value(&Kept { file: self.clone(), at: now }) else { return };
        all.insert(key.to_owned(), kept);
        if all.len() > OpenedFile::MOST {
            let mut ages: Vec<(Date, String)> = all.iter()
                .map(|(key, kept)| (serde_json::from_str::<Age>(kept.get()).map_or(Date::DISTANT_PAST, |age| age.at), key.clone())).collect();
            ages.sort_by(|one, other| one.0.since_1970().total_cmp(&other.0.since_1970()));
            for (_, old) in &ages[..all.len() - OpenedFile::MOST] { all.remove(old); }
        }
        Settings::set_json(PLACE, &all);
    }

    pub fn key_of(source: &Source) -> String { OpenedFile::key(source.file.as_deref(), source.size, &source.id) }

    /// The same for the same file, whatever else an add-on says about it that day. A short name without a size could be any
    /// film's, so there it is the source's own id.
    pub fn key(file: Option<&str>, size: Option<i64>, source: &str) -> String {
        let size = size.unwrap_or(0);
        let Some(file) = file.filter(|file| size > 0 || file.chars().count() >= 16) else { return source.to_owned() };
        // Only a number of it is kept, because nobody needs a list of names there.
        let mut number = format!("{}/{size}", file.to_lowercase())
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |number, byte| (number ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
        let mut digits = Vec::with_capacity(13);
        loop {
            digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(number % 36) as usize]);
            number /= 36;
            if number == 0 { break }
        }
        digits.iter().rev().map(|digit| char::from(*digit)).collect()
    }
}
