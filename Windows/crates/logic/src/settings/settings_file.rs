//! The viewer's settings as a file, to have the same ones on another device or to keep them safe.

use crate::downloads::Downloads;
use crate::home::{HomeOrder, HomeShelf};
use crate::look::Look;
use crate::player::PlaybackSettings;
use crate::player::look::{PictureSettings, SoundSettings, SubtitleSettings};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use pplay_base::settings::Value;
use pplay_base::{Settings, places, tr};
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

/// The file isn't a settings file from PPlay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable;

impl fmt::Display for Unreadable {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result { to.write_str(&tr!("This isn’t a file with settings from PPlay.")) }
}

impl std::error::Error for Unreadable {}

const MARK: &str = "PPlay settings";

/// Reads and writes Apple XML property lists so settings files move cleanly between Windows, Mac, iPad and iPhone.
pub struct SettingsFile;

impl SettingsFile {
    /// Only these leave the device. Links, searches and what was watched stay out of it, and so does what fits one device only.
    pub const NAMES: &'static [&'static str] = &[
        "Theme", "Accent", "PosterSize", "HoverPreviews", "Player", "TimelineShowsLength", "PlayerButtons", HomeOrder::KEY, "SourceAim", "DataLimit", "LibraryOrder",
        "DownloadsOnlyWiFi", "DownloadsAhead", "DownloadsSpare", "DownloadsSmaller", "Spotlight",
        PlaybackSettings::SKIP_STEP, PlaybackSettings::GOES_BACK, PlaybackSettings::OPENINGS, PlaybackSettings::RECAPS, PlaybackSettings::CREDITS,
        PlaybackSettings::PLAYS_NEXT, PlaybackSettings::ASKS_AFTER, PlaybackSettings::HIDES_SPOILERS, PlaybackSettings::SOUND,
        PlaybackSettings::JAPANESE_ANIME, PlaybackSettings::PREFERS_ORIGINAL, PlaybackSettings::SUBTITLES, PlaybackSettings::SHOWS_SUBTITLES,
        PlaybackSettings::FINDS_SUBTITLES, PlaybackSettings::WANTS_SOUNDS, PlaybackSettings::PICTURES, PlaybackSettings::SUBTITLES_AFTER_SKIP,
        PlaybackSettings::SUBTITLE_SECONDS, PlaybackSettings::SUBTITLES_WHILE_MUTED, PlaybackSettings::CHANGES_SOURCE,
        PlaybackSettings::SWIPES_FOR_LEVELS, PlaybackSettings::HOLDS_FOR_SPEED, PlaybackSettings::OPENS_SIDEWAYS,
        PictureSettings::PRESET.key, PictureSettings::MOTION.key, PictureSettings::STEPS, PictureSettings::DOLBY, PictureSettings::EASES_OFF.key,
        PictureSettings::SECOND_LAYER.key, PictureSettings::LIFT, PictureSettings::GLOW, PictureSettings::BARS.key, PictureSettings::ROOM.key,
        PictureSettings::SHARP_HDR.key, PictureSettings::GRAIN.key, PictureSettings::ANIME.key, PictureSettings::ANIME_LINES.key, PictureSettings::HDR.key,
        SoundSettings::VOICES.key, SubtitleSettings::KEY, SubtitleSettings::FITS, SubtitleSettings::HIDES_SOUNDS,
        SubtitleSettings::ANIME, SubtitleSettings::ANIME_DIFFERS,
    ];

    pub fn write() -> Option<Vec<u8>> {
        let mut settings = BTreeMap::new();
        for &name in SettingsFile::NAMES {
            if let Some(value) = Settings::get(name) { settings.insert(name.to_owned(), value); }
        }
        let mut root = BTreeMap::new();
        root.insert(MARK.to_owned(), Value::Int(1));
        root.insert("settings".to_owned(), Value::Map(settings));
        Some(write_plist(&Value::Map(root)).into_bytes())
    }

    /// What the file says nothing about goes back to how it is without a setting, so that both devices are the same after it.
    pub fn read(file: &[u8]) -> Result<(), Unreadable> {
        let text = std::str::from_utf8(file).map_err(|_| Unreadable)?;
        let Value::Map(root) = parse_plist(text)? else { return Err(Unreadable) };
        if !root.contains_key(MARK) { return Err(Unreadable) }
        let Some(Value::Map(settings)) = root.get("settings") else { return Err(Unreadable) };
        for &name in SettingsFile::NAMES {
            match settings.get(name) {
                Some(value) => Settings::set(name, value.clone()),
                None => Settings::remove(name),
            }
        }
        Ok(())
    }

    /// Writes `PPlay settings.plist` into a folder, for saving or sharing.
    pub fn export(folder: &Path) -> Option<PathBuf> {
        let file = folder.join("PPlay settings.plist");
        let data = SettingsFile::write()?;
        places::write_whole(&file, &data).ok()?;
        Some(file)
    }

    /// Takes over a file that the viewer picked. What reads its settings only once hears of them here.
    pub fn take(file: &Path) -> Result<(), String> {
        let data = std::fs::read(file).map_err(|problem| problem.to_string())?;
        SettingsFile::read(&data).map_err(|problem| problem.to_string())?;
        Look::shared().read_again();
        Downloads::shared().read_again();
        HomeShelf::shared().arrange(HomeOrder::saved());
        Ok(())
    }
}

fn write_plist(value: &Value) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n");
    write_value(&mut out, value, 0);
    out.push_str("</plist>\n");
    out
}

fn write_value(out: &mut String, value: &Value, depth: usize) {
    let indent = "  ".repeat(depth);
    match value {
        Value::Bool(true) => { let _ = writeln!(out, "{indent}<true/>"); }
        Value::Bool(false) => { let _ = writeln!(out, "{indent}<false/>"); }
        Value::Int(number) => { let _ = writeln!(out, "{indent}<integer>{number}</integer>"); }
        Value::Float(number) => { let _ = writeln!(out, "{indent}<real>{number}</real>"); }
        Value::Text(text) => { let _ = writeln!(out, "{indent}<string>{}</string>", escaped(text)); }
        Value::Data(bytes) => { let _ = writeln!(out, "{indent}<data>{}</data>", BASE64_STANDARD.encode(bytes)); }
        Value::List(list) => {
            if list.is_empty() { let _ = writeln!(out, "{indent}<array/>"); return }
            let _ = writeln!(out, "{indent}<array>");
            for item in list { write_value(out, item, depth + 1); }
            let _ = writeln!(out, "{indent}</array>");
        }
        Value::Map(map) => {
            if map.is_empty() { let _ = writeln!(out, "{indent}<dict/>"); return }
            let _ = writeln!(out, "{indent}<dict>");
            for (key, item) in map {
                let _ = writeln!(out, "{indent}  <key>{}</key>", escaped(key));
                write_value(out, item, depth + 1);
            }
            let _ = writeln!(out, "{indent}</dict>");
        }
    }
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn parse_plist(text: &str) -> Result<Value, Unreadable> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(text, options).map_err(|_| Unreadable)?;
    let root = doc.root_element();
    if root.tag_name().name() != "plist" { return Err(Unreadable) }
    let first = root.children().find(|node| node.is_element()).ok_or(Unreadable)?;
    read_node(first)
}

fn read_node(node: roxmltree::Node) -> Result<Value, Unreadable> {
    let text = || node.text().unwrap_or_default();
    match node.tag_name().name() {
        "true" => Ok(Value::Bool(true)),
        "false" => Ok(Value::Bool(false)),
        "integer" => text().trim().parse::<i64>().map(Value::Int).map_err(|_| Unreadable),
        "real" => text().trim().parse::<f64>().map(Value::Float).map_err(|_| Unreadable),
        "string" => Ok(Value::Text(node.children().filter_map(|child| child.text()).collect())),
        "data" => {
            let compact: String = text().chars().filter(|c| !c.is_whitespace()).collect();
            BASE64_STANDARD.decode(compact).map(Value::Data).map_err(|_| Unreadable)
        }
        "array" => node.children().filter(|child| child.is_element()).map(read_node).collect::<Result<Vec<_>, _>>().map(Value::List),
        "dict" => {
            let mut elements = node.children().filter(|child| child.is_element());
            let mut map = BTreeMap::new();
            while let Some(key) = elements.next() {
                if key.tag_name().name() != "key" { return Err(Unreadable) }
                let value = elements.next().ok_or(Unreadable)?;
                let name: String = key.children().filter_map(|child| child.text()).collect();
                map.insert(name, read_node(value)?);
            }
            Ok(Value::Map(map))
        }
        _ => Err(Unreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::look::AnimeLines;

    #[test]
    fn settings_go_to_another_device() {
        Settings::alone();
        Settings::set("Theme", "ticket");
        Settings::set(PlaybackSettings::SKIP_STEP, 15);
        Settings::set("DownloadsOnlyWiFi", false);
        Settings::set(PictureSettings::ANIME.key, true);
        Settings::set(PictureSettings::ANIME_LINES.key, AnimeLines::Bolder.raw() as i64);
        HomeOrder { ids: vec!["b".into(), "a".into()], hidden: std::iter::once("c".into()).collect(), ..HomeOrder::default() }.save();
        // What nobody else has to know.
        Settings::set("RecentSearches", vec!["a film".to_owned()]);

        let file = SettingsFile::write().expect("plist");
        let text = std::str::from_utf8(&file).unwrap();
        assert!(!text.contains("a film"));

        Settings::alone();
        Settings::set(PlaybackSettings::HIDES_SPOILERS, true);
        Settings::set("RecentSearches", vec!["another film".to_owned()]);
        SettingsFile::read(&file).expect("read plist");

        assert_eq!(Settings::text("Theme").as_deref(), Some("ticket"));
        assert_eq!(Settings::int(PlaybackSettings::SKIP_STEP), Some(15));
        assert_eq!(Settings::bool("DownloadsOnlyWiFi"), Some(false));
        assert_eq!(Settings::bool(PictureSettings::ANIME.key), Some(true));
        assert_eq!(Settings::int(PictureSettings::ANIME_LINES.key), Some(1));
        assert_eq!(HomeOrder::saved(), HomeOrder { ids: vec!["b".into(), "a".into()], hidden: std::iter::once("c".into()).collect(), ..HomeOrder::default() });
        assert_eq!(Settings::bool(PlaybackSettings::HIDES_SPOILERS), None, "the first device didn't have it on");
        assert_eq!(Settings::texts("RecentSearches"), Some(vec!["another film".to_owned()]));
    }

    #[test]
    fn another_file_changes_nothing() {
        Settings::alone();
        Settings::set("Theme", "ticket");
        let plain = b"<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Theme</key><string>x</string></dict></plist>";
        for file in [&b""[..], b"text", &plain[..]] {
            assert_eq!(SettingsFile::read(file), Err(Unreadable));
        }
        assert_eq!(Settings::text("Theme").as_deref(), Some("ticket"));
    }

    #[test]
    fn reads_apple_plist_xml_with_entities_and_data() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>PPlay settings</key>
  <integer>1</integer>
  <key>settings</key>
  <dict>
    <key>Theme</key>
    <string>daylight</string>
    <key>DownloadsSpare</key>
    <integer>10737418240</integer>
    <key>HoverPreviews</key>
    <false/>
    <key>HomeRows</key>
    <data>
      eyJpZHMiOlsiYSJdLCJoaWRkZW4iOltdLCJsZWFkc1dpdGhOZXciOnRydWUsInNob3dzTGlicmFyeSI6dHJ1ZSwic2hvd3NDb21pbmciOnRydWUsInNob3dzTWFkZSI6dHJ1ZX0=
    </data>
  </dict>
</dict>
</plist>"#;
        Settings::alone();
        SettingsFile::read(xml.as_bytes()).expect("apple xml plist");
        assert_eq!(Settings::text("Theme").as_deref(), Some("daylight"));
        assert_eq!(Settings::int("DownloadsSpare"), Some(10 << 30));
        assert_eq!(Settings::bool("HoverPreviews"), Some(false));
        assert!(HomeOrder::saved().leads_with_new);
    }
}
