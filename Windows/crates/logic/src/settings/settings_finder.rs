//! Every setting by its name, for finding one without knowing which page it is on.

use crate::search::SearchName;
use crate::shell::SettingsStep;
use pplay_base::{AppLanguage, tr};
use rustc_hash::FxHashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsEntry {
    /// As its own page has it, or clearer where that says too little by itself.
    pub name: String,
    pub step: SettingsStep,
    /// What else someone may call it, in English. `Localizable.xcstrings` has it as a sentence with the sense "search", in which every
    /// other language has everyday words of its own and not a translation.
    pub others: &'static str,
}

impl SettingsEntry {
    pub fn id(&self) -> String { format!("{}\n{:?}", self.name, self.step) }
    fn new(name: String, step: SettingsStep, others: &'static str) -> SettingsEntry { SettingsEntry { name, step, others } }
}

pub struct SettingsFinder;

impl SettingsFinder {
    pub fn page(step: &SettingsStep) -> (String, &'static str) {
        match step {
            SettingsStep::Account => (tr!("Account"), "user"),
            SettingsStep::Letterboxd | SettingsStep::LetterboxdFilms => ("Letterboxd".to_owned(), "eye"),
            SettingsStep::Addons | SettingsStep::Shop | SettingsStep::Addon(_) => (tr!("Add-ons"), "puzzle"),
            SettingsStep::Appearance => (tr!("Appearance"), "palette"),
            SettingsStep::HomeRows => (tr!("Home"), "home"),
            SettingsStep::Playback => (tr!("Playback"), "film"),
            SettingsStep::Buttons => (tr!("Player buttons"), "grip"),
            SettingsStep::Languages => (tr!("Languages"), "globe"),
            SettingsStep::Picture | SettingsStep::Shaders => (tr!("Picture"), "picture"),
            SettingsStep::Sound => (tr!("Sound"), "sound"),
            SettingsStep::Subtitles | SettingsStep::AnimeSubtitles | SettingsStep::Letters | SettingsStep::AnimeLetters => (tr!("Subtitles"), "subs"),
            SettingsStep::Ratings => (tr!("Ratings"), "stats"),
            SettingsStep::Downloads => (tr!("Downloads"), "drop"),
            SettingsStep::Widgets => (tr!("Widgets and Spotlight"), "rows"),
            SettingsStep::Notices => (tr!("Notifications"), "bell"),
            SettingsStep::Link => (tr!("Open a link or file"), "link"),
            SettingsStep::Share => (tr!("Share PPlay"), "send"),
            SettingsStep::Copy => (tr!("Copy your settings"), "doc"),
            SettingsStep::Tips => (tr!("Tips"), "bolt"),
            SettingsStep::Version | SettingsStep::HdrFrames | SettingsStep::Acknowledgements | SettingsStep::Licence(_) => (tr!("This version"), "info"),
        }
    }

    pub fn all() -> Vec<SettingsEntry> {
        let mut entries = Vec::new();
        for step in [
            SettingsStep::Account, SettingsStep::Letterboxd, SettingsStep::Addons, SettingsStep::Appearance, SettingsStep::HomeRows,
            SettingsStep::Playback, SettingsStep::Buttons, SettingsStep::Languages, SettingsStep::Picture, SettingsStep::Sound,
            SettingsStep::Subtitles, SettingsStep::Ratings, SettingsStep::Downloads, SettingsStep::Notices, SettingsStep::Link,
            SettingsStep::Copy, SettingsStep::Share, SettingsStep::Tips, SettingsStep::Version,
        ] {
            entries.push(SettingsEntry::new(SettingsFinder::page(&step).0, step, ""));
        }
        entries.extend([
            // Account
            SettingsEntry::new(tr!("Sign out"), SettingsStep::Account, "log out leave"),
            SettingsEntry::new(tr!("Sync with your account"), SettingsStep::Account, "update refresh"),
            SettingsEntry::new(tr!("Bring in all your films"), SettingsStep::Letterboxd, "import diary"),
            SettingsEntry::new(tr!("Find an add-on"), SettingsStep::Shop, "addons catalogue install torrentio"),
            // Look
            SettingsEntry::new(tr!("Theme"), SettingsStep::Appearance, "cinema blackout daylight drive-in ticket dark light mode colours design"),
            SettingsEntry::new(tr!("Accent colour"), SettingsStep::Appearance, "color tint pink"),
            SettingsEntry::new(tr!("Posters"), SettingsStep::Appearance, "size larger smaller"),
            SettingsEntry::new(tr!("Preview titles"), SettingsStep::Appearance, "pointer hover mouse trackpad card"),
            SettingsEntry::new(tr!("What leads Home"), SettingsStep::HomeRows, "at the top hero something new watching"),
            SettingsEntry::new(tr!("Waiting in your library"), SettingsStep::HomeRows, "row home"),
            SettingsEntry::new(tr!("Coming this week"), SettingsStep::HomeRows, "row home new episodes calendar upcoming"),
            SettingsEntry::new(tr!("PPlay’s own rows"), SettingsStep::HomeRows, "recommendations discover home"),
            SettingsEntry::new(tr!("Not interested"), SettingsStep::HomeRows, "hidden titles dislike suggest again block"),
            SettingsEntry::new(tr!("Order of the rows"), SettingsStep::HomeRows, "move hide sort lists home"),
            // Playing
            SettingsEntry::new(tr!("Skip buttons"), SettingsStep::Playback, "seconds forward back 10 30"),
            SettingsEntry::new(tr!("Intros"), SettingsStep::Playback, "opening skip"),
            SettingsEntry::new(tr!("Recaps"), SettingsStep::Playback, "skip previously"),
            SettingsEntry::new(tr!("Credits"), SettingsStep::Playback, "skip outro ending"),
            SettingsEntry::new(tr!("Rewind when you continue"), SettingsStep::Playback, "rewind resume go back"),
            SettingsEntry::new(tr!("Play the next one by itself"), SettingsStep::Playback, "autoplay next episode automatic binge"),
            SettingsEntry::new(tr!("Ask if you’re still there"), SettingsStep::Playback, "still watching sleep"),
            SettingsEntry::new(tr!("Hide spoilers"), SettingsStep::Playback, "blur episodes"),
            SettingsEntry::new(tr!("Preferred source"), SettingsStep::Playback, "play starts with quality compatibility source best 4k"),
            SettingsEntry::new(tr!("On mobile data"), SettingsStep::Playback, "cellular limit gb"),
            SettingsEntry::new(tr!("Leave a source that stalls"), SettingsStep::Playback, "buffering slow"),
            SettingsEntry::new(tr!("Pictures on the timeline"), SettingsStep::Playback, "thumbnails preview scrubbing"),
            // Languages
            SettingsEntry::new(tr!("Language of PPlay"), SettingsStep::Languages, "english translation app deutsch español français italiano português"),
            SettingsEntry::new(tr!("Audio language"), SettingsStep::Languages, "play films in dub sound"),
            SettingsEntry::new(tr!("Original language instead of a dub"), SettingsStep::Languages, "audio dubbed"),
            SettingsEntry::new(tr!("Japanese for anime"), SettingsStep::Languages, "audio sub dub"),
            SettingsEntry::new(tr!("Show subtitles"), SettingsStep::Languages, "show them captions always never on off"),
            SettingsEntry::new(tr!("Language of the subtitles"), SettingsStep::Languages, "captions translation"),
            SettingsEntry::new(tr!("For the hard of hearing"), SettingsStep::Languages, "subtitles captions sdh cc deaf"),
            SettingsEntry::new(tr!("Find missing ones by itself"), SettingsStep::Languages, "subtitles opensubtitles automatic"),
            SettingsEntry::new(tr!("Subtitles after skipping back"), SettingsStep::Languages, "what did they say"),
            SettingsEntry::new(tr!("Subtitles while the sound is off"), SettingsStep::Languages, "mute muted"),
            // Picture
            SettingsEntry::new(tr!("Usual picture"), SettingsStep::Picture, "films start with preset sharper cleaner anime4k shaders upscaling"),
            SettingsEntry::new(tr!("My shaders"), SettingsStep::Shaders, "anime4k glsl upscaling"),
            SettingsEntry::new(tr!("Smoother motion"), SettingsStep::Picture, "interpolation frames fps judder"),
            SettingsEntry::new(tr!("Upscale anime"), SettingsStep::Picture, "upscaling enlarge sharper lines cartoon bold bolder soft softer"),
            SettingsEntry::new(tr!("Size of the picture"), SettingsStep::Picture, "4k uhd 2160p 1080p sharp hdr10 dolby vision downscale upscale enlarge"),
            SettingsEntry::new(tr!("Black bars"), SettingsStep::Picture, "letterbox crop zoom"),
            SettingsEntry::new(tr!("Contrast"), SettingsStep::Picture, "room you watch in dark light gamma bt.1886 2.4 black washed out"),
            SettingsEntry::new(tr!("Film grain"), SettingsStep::Picture, "noise texture smooth compression"),
            SettingsEntry::new(tr!("Ordinary films in HDR"), SettingsStep::Picture, "strength sdr to hdr brighter"),
            SettingsEntry::new(tr!("Fine-tune the presets"), SettingsStep::Picture, "sharpness grain contrast"),
            SettingsEntry::new(tr!("Shaders on Dolby Vision"), SettingsStep::Picture, "anime4k"),
            SettingsEntry::new(tr!("Dolby Vision from 4K Blu-rays"), SettingsStep::Picture, "profile 7 extra layer fel remux"),
            // Sound
            SettingsEntry::new(tr!("Louder"), SettingsStep::Sound, "boost volume"),
            SettingsEntry::new(tr!("Audio delay"), SettingsStep::Sound, "sound sync lips bluetooth headphones"),
            SettingsEntry::new(tr!("Spatial audio for stereo"), SettingsStep::Sound, "surround headphones airpods atmos"),
            SettingsEntry::new(tr!("Natural voices at other speeds"), SettingsStep::Sound, "pitch"),
            // Subtitles
            SettingsEntry::new(tr!("Size of the subtitles"), SettingsStep::Subtitles, "larger smaller captions"),
            SettingsEntry::new(tr!("Height of the subtitles"), SettingsStep::Subtitles, "position place up down captions"),
            SettingsEntry::new(tr!("Letters and colours"), SettingsStep::Letters, "font outline shadow background captions subtitles style"),
            SettingsEntry::new(tr!("Subtitles for anime"), SettingsStep::AnimeSubtitles, "style font"),
            SettingsEntry::new(tr!("Fit their timing to the film"), SettingsStep::Subtitles, "sync delay subtitles"),
            SettingsEntry::new(tr!("Hide sounds and names"), SettingsStep::Subtitles, "sdh cc brackets speakers noises music subtitles"),
            SettingsEntry::new(tr!("Brightness over HDR"), SettingsStep::Subtitles, "dim white subtitles"),
            SettingsEntry::new(tr!("Styled subtitles"), SettingsStep::Subtitles, "ass styled signs subtitles"),
            // Rest
            SettingsEntry::new(tr!("Only on Wi-Fi"), SettingsStep::Downloads, "downloads mobile data cellular"),
            SettingsEntry::new(tr!("Keep the next episodes ready"), SettingsStep::Downloads, "smart downloads automatic"),
            SettingsEntry::new(tr!("Take smaller files"), SettingsStep::Downloads, "size of downloads quality storage 1080p"),
            SettingsEntry::new(tr!("Always leave free"), SettingsStep::Downloads, "storage space gb full"),
            SettingsEntry::new(tr!("Remove all downloads"), SettingsStep::Downloads, "delete storage space"),
            SettingsEntry::new(tr!("Invite a friend"), SettingsStep::Share, "send tell recommend add-ons link"),
            SettingsEntry::new(tr!("New episodes"), SettingsStep::Notices, "notifications alerts reminders"),
            SettingsEntry::new(tr!("Finished downloads"), SettingsStep::Notices, "notifications alerts"),
            SettingsEntry::new(tr!("Metacritic, Rotten Tomatoes and IMDb"), SettingsStep::Ratings, "scores mdblist key"),
            SettingsEntry::new(tr!("Gestures and shortcuts"), SettingsStep::Tips, "help touch keyboard how to manual"),
            SettingsEntry::new(tr!("Crashes"), SettingsStep::Version, "reports freeze bug"),
            SettingsEntry::new(tr!("Acknowledgements"), SettingsStep::Acknowledgements, "licences open source credits"),
        ]);
        let mut seen = FxHashSet::default();
        entries.retain(|entry| seen.insert(entry.id()));
        entries
    }

    pub fn find(text: &str) -> Vec<SettingsEntry> {
        let index = SettingsIndex::new(SettingsFinder::all(), |others| {
            if AppLanguage::is_english() || others.is_empty() { return None }
            AppLanguage::find(&format!("{others}#search")).map(str::to_owned)
        });
        index.find(text)
    }
}

/// All of them, ready to be compared with what the viewer types.
pub struct SettingsIndex {
    known: Vec<(SettingsEntry, SearchName, SearchName)>,
}

impl SettingsIndex {
    /// - `own`: the everyday words of the viewer's language for the English ones.
    pub fn new(entries: Vec<SettingsEntry>, own: impl Fn(&str) -> Option<String>) -> SettingsIndex {
        let known = entries.into_iter().map(|entry| {
            let name = SearchName::new(&entry.name);
            let local = own(entry.others).unwrap_or_default();
            let page_name = SettingsFinder::page(&entry.step).0;
            let all = SearchName::new(&format!("{} {local} {} {page_name}", entry.name, entry.others));
            (entry, name, all)
        }).collect();
        SettingsIndex { known }
    }

    /// Those whose own name fits come before those that are called something like it.
    pub fn find(&self, text: &str) -> Vec<SettingsEntry> {
        let typed = SearchName::new(text);
        if typed.plain().is_empty() { return Vec::new() }
        // Chinese and Japanese have no gaps between words, and Korean joins small words to them.
        let is_inside = typed.plain().chars().any(|c| matches!(c as u32, 0x3040..=0x9FFF | 0xAC00..=0xD7AF));
        let mut ranked: Vec<(i32, usize, &SettingsEntry)> = self.known.iter().enumerate().filter_map(|(place, (entry, name, all))| {
            if let Some(fit) = name.fit(&typed) { return Some((-1 - fit as i32, place, entry)) }
            if is_inside && name.plain().contains(typed.plain()) { return Some((-1, place, entry)) }
            // Every word is in one of the two, or in the name of the page.
            (all.fit(&typed).is_some() || is_inside && all.plain().contains(typed.plain())).then_some((0, place, entry))
        }).collect();
        ranked.sort_by_key(|(rank, place, _)| (*rank, *place));
        ranked.into_iter().map(|(_, _, entry)| entry.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<String> { SettingsFinder::find(text).into_iter().map(|entry| entry.name).collect() }

    #[test]
    fn everything_is_there_once() {
        AppLanguage::set("en");
        let all = SettingsFinder::all();
        let ids: FxHashSet<_> = all.iter().map(SettingsEntry::id).collect();
        assert_eq!(ids.len(), all.len());
        for entry in &all { assert_eq!(SettingsFinder::find(&entry.name).first().map(|found| found.name.as_str()), Some(entry.name.as_str()), "{}", entry.name) }
    }

    #[test]
    fn a_setting_is_found_by_what_someone_calls_it() {
        AppLanguage::set("en");
        assert_eq!(names("theme").first().map(String::as_str), Some("Theme"));
        assert_eq!(names("sound").first().map(String::as_str), Some("Sound"));
        assert_eq!(names("intro"), ["Intros"]);
        assert_eq!(names("autoplay"), ["Play the next one by itself"]);
        assert!(names("anime4k").contains(&"My shaders".to_owned()));
        assert!(names("captions").contains(&"Letters and colours".to_owned()));
        assert_eq!(names("log out"), ["Sign out"]);
        assert_eq!(names("subtitles size").first().map(String::as_str), Some("Size of the subtitles"));
        assert!(names("  ").is_empty() && names("xylophone").is_empty());
        // The names they had before.
        assert_eq!(names("play starts with"), ["Preferred source"]);
        assert_eq!(names("films start with"), ["Usual picture"]);
    }

    #[test]
    fn every_language_has_its_own_words() {
        let cases: &[(&str, &[(&str, SettingsStep)])] = &[
            ("es", &[("oscuro", SettingsStep::Appearance), ("miniaturas", SettingsStep::Playback), ("doblaje", SettingsStep::Languages)]),
            ("pt-BR", &[("escuro", SettingsStep::Appearance), ("legenda", SettingsStep::Subtitles), ("dublagem", SettingsStep::Languages)]),
            ("fr", &[("sombre", SettingsStep::Appearance), ("doublage", SettingsStep::Languages), ("vignettes", SettingsStep::Playback)]),
            ("de", &[("dunkel", SettingsStep::Appearance), ("Untertitel aus", SettingsStep::Languages), ("lauter", SettingsStep::Sound)]),
            ("it", &[("scuro", SettingsStep::Appearance), ("sigla", SettingsStep::Playback), ("doppiaggio", SettingsStep::Languages)]),
            ("ru", &[("тёмная", SettingsStep::Appearance), ("заставка", SettingsStep::Playback), ("громче", SettingsStep::Sound)]),
            ("tr", &[("karanlık", SettingsStep::Appearance), ("jenerik", SettingsStep::Playback), ("dublaj", SettingsStep::Languages)]),
            ("ja", &[("暗い", SettingsStep::Appearance), ("吹き替え", SettingsStep::Languages), ("オープニング", SettingsStep::Playback)]),
            ("ko", &[("어두운", SettingsStep::Appearance), ("더빙", SettingsStep::Languages), ("오프닝", SettingsStep::Playback)]),
            ("zh-Hans", &[("深色", SettingsStep::Appearance), ("配音", SettingsStep::Languages), ("片头", SettingsStep::Playback)]),
        ];
        for (language, typed) in cases {
            AppLanguage::set(language);
            let found = SettingsFinder::all();
            let index = SettingsIndex::new(found, |others| (!others.is_empty()).then(|| AppLanguage::find(&format!("{others}#search")).unwrap_or_default().to_owned()));
            for (text, step) in *typed {
                assert_eq!(index.find(text).first().map(|entry| &entry.step), Some(step), "{text} in {language}");
            }
            let note = tr!("Try another word for it, such as “intro” or “captions”.");
            assert!(typed.iter().any(|(text, _)| note.contains(text)), "{language}: {note}");
        }
        AppLanguage::set("en");
    }
}
