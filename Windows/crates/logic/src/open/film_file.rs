//! A film that is a file of the viewer's.

use crate::core::Url;
use crate::player::{LinkParser, PlayerItem, PlayerSubtitle};
use crate::torrents::TorrentFile;
use std::path::Path;

/// A film that is a file of the viewer's: opened from a folder, dropped onto the window, or picked in PPlay.
pub struct FilmFile;

impl FilmFile {
    pub const SUBTITLES: [&'static str; 6] = ["srt", "ass", "ssa", "vtt", "sub", "sup"];

    pub fn endings() -> Vec<&'static str> {
        let mut endings = TorrentFile::VIDEOS.to_vec();
        endings.sort_unstable();
        endings
    }

    pub fn is_subtitles(file: &Path) -> bool {
        file.extension().and_then(|ending| ending.to_str()).is_some_and(|ending| FilmFile::SUBTITLES.iter().any(|one| ending.eq_ignore_ascii_case(one)))
    }

    /// With the subtitles that lie beside it under the same name, such as "Film.srt" and "Film.de.srt". It reads the folder, so not on the window's
    /// thread. `None` for what isn't the whole way to a file.
    pub fn item(file: &Path, start: f64) -> Option<PlayerItem> {
        let url = Url::from_file_path(file).ok()?;
        let mut item = PlayerItem { start, ..PlayerItem::new(url.clone(), LinkParser::title(&url)) };
        let name = file.file_stem()?.to_string_lossy().into_owned();
        let there = file.parent().and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten().map(|entry| entry.path());
        let mut beside: Vec<_> = there.filter(|each| FilmFile::is_subtitles(each)).collect();
        beside.sort();
        item.subtitles = beside.iter().filter_map(|each| {
            let own = each.file_stem()?.to_string_lossy();
            let rest = own.strip_prefix(name.as_str())?;
            if !rest.is_empty() && !rest.starts_with('.') { return None }
            // "de" of "Film.de", and nothing of "Film.forced".
            let language = rest.split('.').find(|part| !part.is_empty()).filter(|part| (2..=3).contains(&part.chars().count())).unwrap_or_default();
            let title = each.file_name()?.to_string_lossy().into_owned();
            Some(PlayerSubtitle { url: Url::from_file_path(each).ok()?, title, language: language.to_lowercase(), addon: None })
        }).collect();
        Some(item)
    }
}
