//! Fonts that the viewer added for subtitles. They lie in the folder that both players read.

use super::SubtitleLook;
use pplay_base::{places, tr};
use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

pub struct OwnFonts;

#[derive(Debug)]
pub enum FontProblem {
    NotFont,
    /// The disk didn't want it.
    File(io::Error),
}

impl fmt::Display for FontProblem {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        match self {
            FontProblem::NotFont => to.write_str(&tr!("That file isn’t a font. Fonts end in .ttf, .otf or .ttc.")),
            FontProblem::File(error) => error.fmt(to),
        }
    }
}
impl std::error::Error for FontProblem {}
impl From<io::Error> for FontProblem { fn from(error: io::Error) -> FontProblem { FontProblem::File(error) } }

/// All of these read files, so call them on another thread.
impl OwnFonts {
    pub const ENDINGS: [&'static str; 3] = ["ttf", "otf", "ttc"];

    pub fn folder() -> PathBuf { places::kept().join("mpv").join("fonts") }

    /// All font files of the viewer. Whoever shows text in them has to read them, too.
    pub fn files() -> Vec<PathBuf> {
        let Ok(list) = fs::read_dir(OwnFonts::folder()) else { return Vec::new() };
        let mut files: Vec<PathBuf> = list.flatten().map(|entry| entry.path()).filter(|path| is_named_so(path)).collect();
        files.sort();
        files
    }

    /// Their families, by name.
    pub fn families() -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for file in OwnFonts::files() {
            let mut own = fs::read(&file).map(|data| families_in(&data)).unwrap_or_default();
            // One whose names can't be read goes by its file's.
            if own.is_empty() { own.extend(file.file_stem().map(|name| name.to_string_lossy().into_owned())) }
            for family in own {
                if !all.contains(&family) && !SubtitleLook::FONTS.contains(&family.as_str()) { all.push(family) }
            }
        }
        all.sort_by_cached_key(|family| family.to_lowercase());
        all
    }

    /// The family it belongs to.
    pub fn add(file: &Path) -> Result<String, FontProblem> {
        let (true, Some(name)) = (is_named_so(file), file.file_name()) else { return Err(FontProblem::NotFont) };
        let data = fs::read(file)?;
        let Some(family) = families_in(&data).into_iter().next() else { return Err(FontProblem::NotFont) };
        fs::create_dir_all(OwnFonts::folder())?;
        let copy = OwnFonts::folder().join(name);
        if copy != file { places::write_whole(&copy, &data)? }
        Ok(family)
    }

    /// All files of that family.
    pub fn delete(family: &str) {
        for file in OwnFonts::files() {
            if OwnFonts::family(&file).as_deref() == Some(family) { let _ = fs::remove_file(file); }
        }
    }

    pub fn family(file: &Path) -> Option<String> { families_in(&fs::read(file).ok()?).into_iter().next() }
}

fn is_named_so(file: &Path) -> bool {
    file.extension().and_then(|ending| ending.to_str()).is_some_and(|ending| OwnFonts::ENDINGS.iter().any(|one| ending.eq_ignore_ascii_case(one)))
}

/// The families of all fonts in a file, as its table of names has them. Empty for what isn't a font.
fn families_in(data: &[u8]) -> Vec<String> {
    let starts: Vec<usize> = match data.get(..4) {
        Some(b"ttcf") => (0..(long(data, 8).unwrap_or(0) as usize).min(256)).filter_map(|at| Some(long(data, 12 + at * 4)? as usize)).collect(),
        Some([0, 1, 0, 0] | b"OTTO" | b"true") => vec![0],
        _ => return Vec::new(),
    };
    let mut all: Vec<String> = Vec::new();
    for family in starts.into_iter().filter_map(|start| family_at(data, start)) { if !all.contains(&family) { all.push(family) } }
    all
}

/// Of the font that begins there. It is name 1, and not the typographic family 16, because libass finds fonts by that one.
fn family_at(data: &[u8], start: usize) -> Option<String> {
    let count = short(data, start.checked_add(4)?)? as usize;
    let table = (0..count).map(|at| start + 12 + at * 16).find(|at| data.get(*at..at + 4) == Some(b"name"))?;
    let names = long(data, table + 8)? as usize;
    let (count, texts) = (short(data, names.checked_add(2)?)? as usize, names + short(data, names + 4)? as usize);
    let mut best: Option<(u8, String)> = None;
    for at in (0..count).map(|at| names + 6 + at * 12) {
        let (Some(platform), Some(language), Some(1)) = (short(data, at), short(data, at + 4), short(data, at + 6)) else { continue };
        let (Some(length), Some(from)) = (short(data, at + 8), short(data, at + 10)) else { continue };
        let Some(text) = data.get(texts + from as usize..texts + from as usize + length as usize) else { continue };
        // The English one for Windows, or else any other for Windows, or else the Mac's.
        let (rank, name) = match platform {
            0 | 3 => {
                let units: Vec<u16> = text.chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect();
                (if platform == 3 && language == 0x409 { 0 } else if platform == 3 { 1 } else { 2 }, String::from_utf16_lossy(&units))
            }
            1 => (3, text.iter().filter(|byte| byte.is_ascii()).map(|byte| *byte as char).collect()),
            _ => continue,
        };
        if !name.is_empty() && best.as_ref().is_none_or(|(least, _)| rank < *least) { best = Some((rank, name)) }
    }
    best.map(|(_, name)| name)
}

fn short(data: &[u8], at: usize) -> Option<u16> { Some(u16::from_be_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?)) }
fn long(data: &[u8], at: usize) -> Option<u32> { Some(u32::from_be_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?)) }
