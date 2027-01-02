//! Which tracks a film begins with, and what is kept of a choice.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use pplay_base::exec::{millis, run_until};
use pplay_base::{AppLanguage, Settings, tr};

use super::*;
use crate::core::Url;
use crate::player::controls::KeptPanel;
use crate::player::look::HDRLift;
use crate::player::{PictureLook, PlaybackSettings, PlayerTrack, SubtitleKind};

fn track(language: &str, title: &str) -> TrackLabel { TrackLabel::new(language, title) }
fn usual(language: &str, title: &str) -> TrackLabel { TrackLabel::marked(language, title, TrackMarks { is_usual: true, ..TrackMarks::default() }) }
fn forced(language: &str, title: &str) -> TrackLabel { TrackLabel::marked(language, title, TrackMarks { is_forced: true, ..TrackMarks::default() }) }
fn added(language: &str, title: &str, addon: &str) -> TrackLabel {
    TrackLabel::marked(language, title, TrackMarks { is_added: true, addon: Some(addon.to_owned()), ..TrackMarks::default() })
}
fn sound(language: &str, title: &str, channels: i64, is_usual: bool) -> TrackLabel {
    TrackLabel::marked(language, title, TrackMarks { channels, is_usual, ..TrackMarks::default() })
}
/// Plain tracks of these languages.
fn plain(languages: &[&str]) -> Vec<TrackLabel> { languages.iter().map(|language| track(language, "")).collect() }

// Languages.

#[test]
fn every_spelling_is_one_code() {
    for (written, code) in [("eng", "en"), ("en-GB", "en"), ("English", "en"), ("ger", "de"), ("deu", "de"), ("fre", "fr"), ("dut", "nl"), ("pt-BR", "pt"),
        ("pob", "pt"), ("jpn", "ja"), ("chi", "zh"), ("zh-Hans", "zh"), ("nob", "no"), ("Spanish (Latin America)", "es"),
        ("Français", "fr"), ("Português (Brasil)", "pt"), ("中文", "zh"), ("한국어", "ko"), ("Tiếng Việt", "vi"), ("ไทย", "th"), ("Ελληνικά", "el"),
        ("und", ""), ("", ""), ("xqz", "")] {
        assert_eq!(Spoken::code(written), code, "{written}");
    }
}

#[test]
fn a_title_can_tell_the_language() {
    for (title, code) in [("English (SDH)", "en"), ("Full JPN", "ja"), ("Italiano", "it"), ("Deutsch (Voll)", "de"), ("中文(繁體)", "zh"), ("한국어 자막", "ko"),
        ("Phụ đề Tiếng Việt", "vi"), ("Bahasa Indonesia", "id")] {
        assert_eq!(track("und", title).language, code, "{title}");
    }
    let variant = |language, title| track(language, title).variant;
    assert_eq!([variant("pt-BR", ""), variant("zh-Hant", ""), variant("yue", "")].map(Option::unwrap), ["br", "hant", "yue"]);
    assert_eq!(track("yue", "").language, "zh");
    assert_eq!([variant("und", "Português (Brasil)"), variant("und", "中文(繁體)")].map(Option::unwrap), ["br", "hant"]);
    for title in ["Commentary with the cast", "Stereo", "Main", "Forced", "BluRay Remux", "SDH",
        "5.1 AC3"] {
        assert_eq!(track("", title).language, "", "{title}")
    }
}

#[test]
fn there_is_a_choice_of_languages() {
    let choices = Spoken::choices();
    assert!(choices.len() > 40);
    assert_eq!(choices.iter().collect::<HashSet<_>>().len(), choices.len());
    assert_eq!(choices[0], Spoken::own());
    assert!(choices.iter().all(|code| Spoken::name(code).is_some()));
}

// What a track is for.

#[test]
fn titles_tell_what_a_track_is_for() {
    for (title, kind) in [("", TrackKind::Dialogue), ("SDH", TrackKind::Deaf), ("Signs & Songs", TrackKind::Signs),
        ("Full Dialogue, Signs & Songs", TrackKind::Dialogue),
        ("Director's commentary", TrackKind::Commentary), ("Audio Description", TrackKind::Described)] {
        assert_eq!(track("eng", title).kind, kind, "{title}");
    }
    assert_eq!(forced("eng", "").kind, TrackKind::Signs);
    assert_eq!(forced("eng", "Full subtitles").kind, TrackKind::Dialogue);
}

#[test]
fn titles_are_read_in_other_languages() {
    use TrackKind::{Commentary, Deaf, Described, Dialogue, Signs};
    for (language, title, kind) in [("eng", "Director's Cut 5.1", Dialogue), ("eng", "Director’s Edition", Dialogue), ("eng", "Director and cast", Commentary),
        ("ger", "Kommentar", Commentary), ("fre", "Commentaire du réalisateur", Commentary), ("eng", "Isolated Score", Commentary),
        ("eng", "Music and Effects", Commentary), ("eng", "DVS", Described), ("ger", "Hörfilm", Described),
        ("eng", "Non-forced", Dialogue), ("fre", "Forcés", Signs), ("fre", "Forcé", Signs), ("fre", "Force\u{301}s", Signs), ("fre", "Forces", Signs),
        ("eng", "Forces", Dialogue), ("spa", "Forzados", Signs), ("ger", "Erzwungen", Signs), ("eng", "Foreign Parts Only", Signs),
        ("eng", "HI", Deaf), ("hin", "HI", Dialogue), ("eng", "Hi there", Dialogue), ("fre", "Malentendants", Deaf), ("ger", "Hörgeschädigte", Deaf),
        ("eng", "Closed Captions", Deaf), ("eng", "S&S", Signs), ("eng", "S & S", Signs), ("eng", "Full + S&S", Dialogue)] {
        assert_eq!(track(language, title).kind, kind, "{language} {title}");
    }
}

#[test]
fn the_files_own_marks_count_where_the_title_says_nothing() {
    use TrackKind::{Commentary, Deaf, Described, Signs};
    let kind = |marked, title: &str, is_forced| TrackLabel::marked("eng", title, TrackMarks { marked, is_forced, ..TrackMarks::default() }).kind;
    assert_eq!([kind(Commentary, "", false), kind(Described, "", false), kind(Deaf, "", false), kind(Deaf, "Signs", false)],
        [Commentary, Described, Deaf, Signs]);
    assert_eq!([kind(Deaf, "", true), kind(Commentary, "", true)], [Signs, Commentary]);
}

#[test]
fn a_choice_fits_another_file() {
    let chosen = track("eng", "SDH");
    assert!(chosen.fit(&track("en", "SDH")) > chosen.fit(&track("en", "")));
    assert!(chosen.fit(&track("en", "")) > 0);
    assert_eq!(chosen.fit(&track("en", "Signs")), 0);
    assert_eq!(chosen.fit(&track("fr", "SDH")), 0);
    assert!(track("", "Fansub").fit(&track("", "fansub")) > 0);
    assert_eq!(track("", "").fit(&track("", "")), 0);
}

#[test]
fn some_languages_are_of_more_than_one_kind() {
    for (language, title, variant) in [("pt-BR", "", Some("br")), ("por", "Brazilian Portuguese", Some("br")), ("pob", "", Some("br")),
        ("por", "Portuguese (Portugal)", Some("pt")),
        ("por", "", None), ("spa", "Español (Latinoamérica)", Some("419")), ("es-419", "", Some("419")), ("spa", "Español (España)", Some("es")),
        ("chi", "Traditional", Some("hant")), ("zh-Hans", "", Some("hans")), ("chi", "Cantonese", Some("yue")), ("fre", "VFQ", Some("ca")),
        ("eng", "Brazil", None)] {
        assert_eq!(track(language, title).variant.as_deref(), variant, "{language} {title}");
    }
    assert_eq!(track("por", "Brazil").best(&[track("por", "Portugal"), track("pt-BR", "")]), Some(1));
    assert_eq!(track("por", "Brazil").best(&[track("por", "Portugal")]), Some(0), "better than none");
}

#[test]
fn tracks_that_look_the_same_are_found_by_their_place() {
    let two = [track("eng", "Commentary"), track("eng", ""), track("eng", "")];
    let last = two[2].chosen(2, &two);
    assert!(last.best(&two) == Some(2) && two[1].chosen(1, &two).best(&two) == Some(1));
    assert_eq!(last.best(&plain(&["fre", "eng", "fre", "eng"])), Some(3));
    assert_eq!(last.best(&plain(&["eng"])), Some(0));
    let silent = plain(&["", ""]);
    assert_eq!(silent[1].chosen(1, &silent).best(&silent), Some(1), "the file says nothing about them");
    assert_eq!(silent[1].chosen(1, &silent).best(&plain(&["eng", "jpn"])), None);
}

#[test]
fn a_choice_is_found_by_what_else_is_known() {
    let sound = |channels| sound("eng", "", channels, false);
    assert_eq!(sound(2).best(&[sound(8), sound(6), sound(2)]), Some(2));
    assert_eq!(sound(6).best(&[sound(2), sound(8)]), Some(1));
    assert_eq!(track("eng", "Full subtitles [Moon]").best(&[track("eng", "Dialogue [Sun]"), track("eng", "Full subs [Moon]")]), Some(1));
    let (one, other) = (added("eng", "", "A"), added("eng", "", "B"));
    assert_eq!(other.best(&[track("eng", ""), one, other.clone()]), Some(2));
    assert_eq!(track("eng", "SDH").best(&[track("eng", ""), added("eng", "SDH", "A")]), Some(0), "the film's own fit its timing");
}

// What the viewer wants.

fn english() -> TrackWish { TrackWish { sound: Some("en".to_owned()), ..TrackWish::default() } }
fn from(origins: &[&'static str]) -> TrackWish { TrackWish { origins: origins.to_vec(), ..english() } }
fn made(countries: &[&str]) -> TrackWish { TrackWish { origins: Origin::languages(countries), ..english() } }

#[test]
fn films_start_in_the_viewers_language() {
    let none = TrackWish::default();
    assert_eq!(english().sound_among(&[usual("rus", ""), track("eng", "Commentary"), track("eng", ""), track("eng", "Stereo")]), Some(2));
    assert_eq!(english().sound_among(&[track("eng", ""), usual("eng", "")]), Some(1));
    assert_eq!(english().sound_among(&[track("kor", ""), usual("fre", "")]), Some(1));
    assert_eq!(none.sound_among(&[track("eng", ""), usual("rus", "")]), Some(1), "the film's own");
    assert_eq!(none.sound_among(&[track("eng", "Commentary"), track("eng", "")]), Some(1));
    assert_eq!(english().sound_among(&[]), None);
}

#[test]
fn anime_starts_in_japanese() {
    let tracks = [usual("eng", ""), track("jpn", "")];
    let mut wish = TrackWish { is_anime: Some(true), ..english() };
    assert_eq!(wish.sound_among(&tracks), Some(1));
    assert_eq!(wish.sound_among(&plain(&["fre", "eng"])), Some(1), "not every file has it");
    wish.wants_japanese_anime = false;
    assert_eq!(wish.sound_among(&tracks), Some(0));
    (wish.wants_japanese_anime, wish.is_anime) = (true, Some(false));
    assert_eq!(wish.sound_among(&tracks), Some(0));
}

#[test]
fn the_tracks_tell_while_nobody_knows_what_is_anime() {
    let (japanese, dubbed) = ([usual("jpn", ""), track("eng", "")], [usual("eng", ""), track("jpn", "")]);
    let mut wish = english();
    assert_eq!((wish.sound_among(&japanese), wish.sound_among(&dubbed)), (Some(0), Some(0)));
    wish.is_drawn = Some(true);
    assert_eq!(wish.sound_among(&dubbed), Some(1));
    assert_eq!(wish.sound_among(&plain(&["eng", "jpn", "fre", "ger", "spa"])), Some(0), "a film dubbed for the whole world");
    wish.is_drawn = Some(false);
    assert_eq!(wish.sound_among(&japanese), Some(0), "a film from Japan");
    wish.prefers_original = false;
    assert_eq!(wish.sound_among(&japanese), Some(1));
}

#[test]
fn turning_subtitles_off_leaves_the_sound_alone() {
    let (german, korean) = ([usual("ger", ""), track("eng", "")], [usual("eng", ""), track("kor", "")]);
    let mut wish = TrackWish { sound: Some("de".to_owned()), ..from(&["en"]) };
    assert_eq!(wish.sound_among(&german), Some(1));
    wish.kept.hides_subtitles = true;
    assert_eq!(wish.sound_among(&german), Some(1));
    wish = from(&["ko"]);
    wish.kept.hides_subtitles = true;
    assert_eq!(wish.sound_among(&korean), Some(1));
    wish.kept.sound = Some(track("eng", ""));
    assert_eq!(wish.sound_among(&korean), Some(0), "chosen by hand");
    wish.kept.sound = None;
    wish.shows = SubtitleChoice::Never;
    assert_eq!(wish.sound_among(&korean), Some(0), "they want dubs");
}

#[test]
fn stereo_does_not_go_before_surround() {
    let (plain, usual) = (|channels| sound("eng", "", channels, false), |channels| sound("eng", "", channels, true));
    assert_eq!(english().sound_among(&[plain(2), plain(8)]), Some(1));
    assert_eq!(english().sound_among(&[usual(2), usual(8)]), Some(1), "a mark that all have says nothing");
    assert_eq!(english().sound_among(&[usual(2), plain(8)]), Some(0));
    assert_eq!(english().sound_among(&[plain(6), plain(8)]), Some(0));
    assert_eq!(english().sound_among(&[plain(8), sound("eng", "Commentary", 2, false)]), Some(0));
    assert_eq!(TrackWish::default().sound_among(&[plain(2), plain(6)]), Some(1));
}

#[test]
fn the_viewers_kind_of_a_language_goes_first() {
    for (language, identifier, is_sound, variant) in [("pt", "pt-BR", false, Some("br")), ("pt", "pt-PT", false, Some("pt")), ("pt", "pt", false, None),
        ("en", "pt-BR", false, None),
        ("es", "es-UY", false, Some("419")), ("es", "es-419", false, Some("419")), ("es", "es-ES", false, Some("es")), ("es", "fr-FR", false, None),
        ("fr", "fr-CA", false, Some("ca")), ("fr", "fr-BE", false, Some("fr")), ("zh", "zh-Hans-CN", false, Some("hans")), ("zh", "zh-TW", false, Some("hant")),
        ("zh", "zh-Hant", false, Some("hant")), ("zh", "zh-Hans-HK", false, Some("hans")), ("zh", "zh-Hans", true, Some("cmn")),
        ("zh", "zh-Hant-HK", true, Some("yue"))] {
        assert_eq!(Spoken::own_variant_among(language, is_sound, &["en-US", identifier]), variant, "{language} {identifier}");
    }

    let wish = |language: &str, sound_variant, subtitle_variant| {
        TrackWish { sound: Some(language.to_owned()), subtitles: language.to_owned(), sound_variant, subtitle_variant, ..TrackWish::default() }
    };
    let portuguese = [usual("por", "Portugal"), track("por", "Brasil")];
    assert_eq!(wish("pt", Some("br"), None).sound_among(&portuguese), Some(1));
    assert_eq!(wish("pt", None, None).sound_among(&portuguese), Some(0));
    assert_eq!(wish("pt", None, Some("br")).subtitles_among(&[track("por", "Portugal"), track("pt-BR", "")], "en"), Some(1));
    assert_eq!(wish("zh", None, Some("hans")).subtitles_among(&[track("chi", "Traditional"), track("chi", "Simplified")], "en"), Some(1));
    assert_eq!(wish("es", Some("419"), None).sound_among(&[track("spa", "Castellano"), track("spa", "Latino")]), Some(1));
    let french = wish("fr", Some("fr"), None);
    assert_eq!(french.sound_among(&[usual("fre", "VFQ"), track("fre", "VFF")]), Some(1));
    assert_eq!(french.sound_among(&[usual("fre", "VFQ"), track("fre", "")]), Some(1), "it may be theirs");
    assert_eq!(french.sound_among(&[track("eng", ""), track("fre", "VFQ")]), Some(1), "better than none");
    let found = [track("por", "Portugal"), added("pt-BR", "", "Subs")];
    assert_eq!(wish("pt", None, Some("br")).subtitles_among(&found, "en"), Some(0), "the film's own fit its timing");
}

#[test]
fn whoever_needs_the_sounds_in_words_gets_them() {
    Settings::alone();
    let both = [track("eng", ""), track("eng", "SDH")];
    assert_eq!(english().subtitles_among(&both, "en"), Some(0));
    let wish = TrackWish { wants_sounds: true, ..english() };
    assert_eq!((wish.subtitles_among(&both, "en"), wish.subtitles_among(&both[..1], "en")), (Some(1), Some(0)));
    let device = PlaybackSettings::device_wants_sounds();
    assert_eq!(PlaybackSettings::wants_sounds(), device);
    Settings::set(PlaybackSettings::WANTS_SOUNDS, !device);
    assert_eq!(PlaybackSettings::wants_sounds(), !device, "what they set here wins");
}

#[test]
fn a_file_can_say_what_its_original_is() {
    let sound = |language: &str, is_original| TrackLabel::marked(language, "",
        TrackMarks { is_usual: language == "eng", is_original, ..TrackMarks::default() });
    assert_eq!(english().sound_among(&[sound("eng", false), sound("ger", true)]), Some(1));
    assert_eq!(from(&["de"]).sound_among(&[sound("ger", false), sound("eng", true)]), Some(1));
    assert_eq!(from(&["ko"]).sound_among(&[sound("eng", true), sound("ger", true), sound("kor", false)]), Some(2), "two marks say nothing");
}

/// Hardly any series is shot in English where nobody speaks it, but many files start with the dub.
#[test]
fn a_series_plays_in_the_language_of_its_country() {
    let tracks = [usual("eng", ""), track("ger", ""), track("fre", "")];
    let wish = |origins: &[&'static str], is_series, is_drawn| TrackWish { is_series, is_drawn, ..from(origins) }.sound_among(&tracks);
    assert_eq!((wish(&["de"], true, None), wish(&["de"], false, None)), (Some(1), Some(0)));
    assert_eq!((wish(&["fr"], true, Some(true)), wish(&["de", "en"], true, None)), (Some(0), Some(0)));
    assert_eq!(wish(&["da"], true, None), Some(0), "the original isn't there");
}

#[test]
fn a_film_plays_in_the_language_it_was_made_in() {
    let dubbed = [usual("eng", ""), track("kor", "")];
    assert_eq!(made(&["South Korea"]).sound_among(&dubbed), Some(1));
    assert_eq!(made(&["United States", "South Korea"]).sound_among(&dubbed), Some(0));
    assert_eq!(made(&["Taiwan", "United States"]).sound_among(&[track("eng", ""), usual("chi", "")]), Some(1), "the file tells which of them");
    assert_eq!(made(&["France"]).sound_among(&[usual("fre", ""), track("eng", "")]), Some(0));
    assert_eq!(made(&["France"]).sound_among(&[usual("eng", ""), track("fre", "")]), Some(0), "many are shot in English");
    assert_eq!(made(&["Denmark"]).sound_among(&[usual("rus", ""), track("eng", "")]), Some(1), "the original isn't there");
    assert_eq!(english().sound_among(&[usual("kor", ""), track("eng", "")]), Some(0), "hardly ever a dub, also when nobody says where it is from");
    let german = TrackWish { sound: Some("de".to_owned()), ..made(&["USA"]) };
    assert_eq!(german.sound_among(&[usual("ger", ""), track("eng", "")]), Some(1));
}

#[test]
fn a_dub_stays_for_those_who_want_it() {
    let tracks = [usual("eng", ""), track("kor", "")];
    let mut wish = TrackWish { shows: SubtitleChoice::Never, ..made(&["South Korea"]) };
    assert_eq!(wish.sound_among(&tracks), Some(0), "without subtitles they wouldn't understand it");
    wish.shows = SubtitleChoice::Foreign;
    assert_eq!(wish.sound_among(&tracks), Some(1));
    wish.kept.sound = Some(track("eng", ""));
    assert_eq!(wish.sound_among(&tracks), Some(0), "chosen by hand");
    wish.kept.sound = None;
    wish.prefers_original = false;
    assert_eq!(wish.sound_among(&tracks), Some(0));
    let anime = TrackWish { is_anime: Some(true), wants_japanese_anime: false, ..made(&["Japan"]) };
    assert_eq!(anime.sound_among(&[usual("jpn", ""), track("eng", "")]), Some(1), "that has a setting of its own");
}

#[test]
fn countries_tell_the_language() {
    assert_eq!(Origin::languages(&["South Korea", " France "]), ["ko", "fr"]);
    assert_eq!(Origin::languages(&["KR", "gb", "USA", "UK"]), ["ko", "en"]);
    assert_eq!(Origin::languages(&["Belgium", "France"]), ["fr", "nl"]);
    assert!(Origin::languages(&["Atlantis", "", "ZZ"]).is_empty());
    // Every one of them is written the way tracks are.
    assert!(Origin::languages(&["Norway", "Hong Kong SAR China"]).iter().all(|code| Spoken::code(code) == *code));
}

#[test]
fn subtitles_are_in_the_viewers_language() {
    let tracks = [usual("fre", ""), forced("eng", ""), track("eng", "SDH"), track("eng", "")];
    let wish = english();
    assert_eq!(wish.subtitles_among(&tracks, "ja"), Some(3));
    assert_eq!(wish.subtitles_among(&tracks, "en"), Some(3));
    assert_eq!(wish.subtitles_among(&tracks[..3], "ja"), Some(2));
    assert_eq!(wish.subtitles_among(&tracks[..2], "ja"), Some(1));
    assert_eq!(wish.subtitles_among(&tracks[..1], "ja"), None);
    assert_eq!(wish.subtitles_among(&plain(&["fre", ""]), "ja"), Some(1), "most likely theirs");
}

#[test]
fn subtitles_can_be_for_other_languages_only() {
    let wish = TrackWish { shows: SubtitleChoice::Foreign, ..english() };
    let tracks = [track("eng", ""), track("eng", "Signs & Songs")];
    assert_eq!(wish.subtitles_among(&tracks, "ja"), Some(0));
    assert_eq!(wish.subtitles_among(&tracks, "en"), Some(1));
    assert_eq!(wish.subtitles_among(&tracks[..1], "en"), None);
}

#[test]
fn off_leaves_only_what_the_film_forces() {
    let wish = TrackWish { shows: SubtitleChoice::Never, ..english() };
    let tracks = [track("eng", ""), forced("eng", "")];
    assert_eq!(wish.subtitles_among(&tracks, "en"), Some(1));
    assert_eq!(wish.subtitles_among(&tracks, "ja"), None, "also for anime");
    assert_eq!(wish.subtitles_among(&[track("eng", ""), track("eng", "Signs")], "en"), None);
    assert_eq!(wish.help_among(&plain(&["fre", "eng"]), "ja"), Some(1), "they can still be needed for a moment");
}

#[test]
fn addons_fill_in_for_what_is_missing() {
    let found = [track("eng", ""), track("fre", ""), added("fre", "", "Subs"), added("eng", "", "Subs")];
    assert_eq!(english().subtitles_among(&found[1..], "ja"), Some(2));
    assert_eq!(english().subtitles_among(&found, "ja"), Some(0));
    assert_eq!(TrackWish { finds_missing: false, ..english() }.subtitles_among(&found[1..], "ja"), None);
}

#[test]
fn a_choice_by_hand_wins() {
    let mut wish = TrackWish { is_anime: Some(true), ..english() };
    wish.kept.sound = Some(track("eng", ""));
    assert_eq!(wish.sound_among(&[usual("jpn", ""), track("eng", "")]), Some(1));
    assert_eq!(wish.sound_among(&[usual("jpn", ""), track("fre", "")]), Some(0));
    wish.kept.subtitles = Some(track("fre", ""));
    assert_eq!(wish.subtitles_among(&plain(&["eng", "fre"]), "en"), Some(1));
    wish.shows = SubtitleChoice::Never;
    assert_eq!(wish.subtitles_among(&[track("eng", ""), added("fre", "", "Subs")], "en"), Some(1));
    assert_eq!(wish.subtitles_among(&plain(&["eng"]), "en"), Some(0), "they want to read, so the usual language is next");
    wish.kept.hides_subtitles = true;
    assert_eq!(wish.subtitles_among(&plain(&["eng", "fre"]), "ja"), None);
}

// What is kept.

fn wishes(title: &str) -> Rc<TrackWishes> { TrackWishes::new(Some(title), false) }
fn kept_sound(wishes: &TrackWishes) -> Option<String> { wishes.now().kept.sound.map(|sound| sound.language) }
fn look() -> PictureLook { PictureLook { preset: Some(crate::player::look::PicturePreset::Cinema), reduces_noise: true, ..PictureLook::default() } }

#[test]
fn the_next_season_starts_with_the_same_choices() {
    Settings::alone();
    let first = wishes("kitsu:1");
    first.learn(Some(true), Some(true));
    first.keep_sound(track("eng", ""));
    assert!(first.handed("kitsu:2").now() == first.now());
    first.keep_sound(track("jpn", ""));
    let second = first.handed("kitsu:2");
    assert_eq!(kept_sound(&second).as_deref(), Some("ja"), "it hasn't begun, so the newest counts");
    second.keep_what_was_handed();
    assert_eq!(kept_sound(&wishes("kitsu:2")).as_deref(), Some("ja"));
    first.keep_sound(track("eng", ""));
    assert_eq!(kept_sound(&first.handed("kitsu:2")).as_deref(), Some("ja"), "what is kept there already stays");
    let third = first.handed("kitsu:3");
    third.forget(|kept| *kept = KeptTracks::default());
    assert!(third.now().kept == KeptTracks::default(), "what is forgotten doesn't come back");
}

/// Sites for anime count each season as a series, and others have one number for all.
#[test]
fn every_season_shares_the_choices() {
    Settings::alone();
    let opens = |title| { let wishes = wishes(title); wishes.learn_imdb("tt7"); wishes };
    opens("kitsu:1").keep_sound(track("eng", ""));
    opens("kitsu:1").keep_subtitles(None);
    assert!(opens("kitsu:2").now().kept == opens("kitsu:1").now().kept && opens("tt7").now().kept.hides_subtitles);
    assert_eq!(kept_sound(&opens("kitsu:2")).as_deref(), Some("en"));
    opens("tt7").keep_sound(track("jpn", ""));
    assert!(kept_sound(&opens("kitsu:1")).as_deref() == Some("ja") && opens("kitsu:1").now().kept.hides_subtitles, "the last choice counts");
    assert!(wishes("kitsu:9").now().kept == KeptTracks::default());
}

#[test]
fn one_thing_can_be_forgotten() {
    Settings::alone();
    let wishes = wishes("tt1");
    wishes.keep_sound(track("jpn", ""));
    wishes.keep_picture(look());
    wishes.forget(|kept| kept.sound = None);
    assert!(wishes.now().kept == KeptTracks { picture: Some(look()), ..KeptTracks::default() });
    AppLanguage::set("en");
    let picture = |look: PictureLook| KeptPanel::picture(&look);
    assert_eq!(picture(look()), "Cinema, Less noise");
    assert_eq!(picture(PictureLook { lift: Some(HDRLift::Natural), ..PictureLook::default() }), "In HDR, natural");
    assert_eq!(picture(PictureLook { lift: Some(HDRLift::Off), ..PictureLook::default() }), "Not in HDR");
    assert_eq!(picture(PictureLook { upscales: Some(false), ..PictureLook::default() }), "Cartoon not upscaled");
    assert_eq!(KeptPanel::track(&track("jpn", "")), TrackName::text("", "ja", "", 1));
    let delay = |seconds: f64| KeptPanel::delay(&KeptDelay { seconds, subtitles: track("eng", "") });
    assert_eq!([delay(-0.5), delay(1.0)], ["0.5 s earlier", "1.0 s later"]);
}

#[test]
fn choices_stay_with_their_title() {
    Settings::alone();
    Settings::set(PlaybackSettings::SOUND, "fr".to_owned());
    Settings::set(PlaybackSettings::SHOWS_SUBTITLES, "never".to_owned());
    let (one, calls) = (wishes("tt1"), Rc::new(Cell::new(0)));
    let count = calls.clone();
    one.set_on_keep(move || count.set(count.get() + 1));
    assert_eq!(one.now().sound.as_deref(), Some("fr"));
    assert_eq!(one.now().shows, SubtitleChoice::Never);
    one.keep_sound(track("jpn", ""));
    one.keep_subtitles(Some(track("eng", "SDH")));
    assert_eq!(calls.get(), 2);
    assert!(wishes("tt1").now().kept == KeptTracks { sound: Some(track("jpn", "")), subtitles: Some(track("eng", "SDH")), ..KeptTracks::default() });
    assert!(wishes("tt2").now().kept == KeptTracks::default());
    one.keep_subtitles(None);
    assert!(one.now().kept.hides_subtitles);
    // A link has no title to keep it for.
    TrackWishes::new(None, false).keep_sound(track("eng", ""));
    assert_eq!(kept_sound(&one).as_deref(), Some("ja"));
    one.learn(None, Some(true));
    one.learn(Some(true), None);
    assert_eq!((one.now().is_anime, one.now().is_drawn), (Some(true), Some(true)));
}

#[test]
fn the_oldest_make_room() {
    Settings::alone();
    for number in 0..=300 { KeptTracks::keep(&KeptTracks { sound: Some(track("eng", "")), ..KeptTracks::default() }, &number.to_string()) }
    let language = |title| KeptTracks::of(title).sound.map(|sound| sound.language);
    assert_eq!([language("0"), language("1"), language("300")], [None, Some("en".to_owned()), Some("en".to_owned())]);
}

/// As the Mac app keeps them.
#[test]
fn choices_are_kept_as_in_the_other_app() {
    let label = track("pt-BR", "");
    let kept = serde_json::to_value(KeptTracks { sound: Some(label.clone()), ..KeptTracks::default() }).unwrap();
    assert_eq!(kept["sound"]["language"], "pt");
    assert_eq!(kept["sound"]["variant"], "br");
    assert!(serde_json::from_value::<KeptTracks>(kept).unwrap().sound == Some(label));
}

// Lists.

fn listed(id: i64, language: &str, title: &str) -> PlayerTrack {
    PlayerTrack { id, name: TrackName::text(title, language, "", id), label: track(language, title), ..PlayerTrack::default() }
}

#[test]
fn tracks_of_one_language_are_told_apart() {
    let told = ToldTrack::all(&[
        listed(1, "eng", ""), PlayerTrack { label: forced("eng", ""), ..listed(2, "eng", "") }, listed(3, "eng", "SDH"),
        PlayerTrack { kind: SubtitleKind::Pictures, ..listed(4, "eng", "") }, listed(5, "fre", ""), listed(6, "ger", ""), listed(7, "ger", ""),
    ]);
    assert_eq!((1..=4).map(|id| told[&id].words()).collect::<HashSet<_>>().len(), 4);
    assert_eq!((told[&2].note.as_str(), told[&4].note.as_str()), (tr!("Only signs and other languages").as_str(), tr!("As pictures").as_str()));
    assert_eq!(told[&3].note, "", "its title says so already");
    assert!(told[&5].note.is_empty() && !told[&5].name.contains('1'));
    assert_ne!(told[&6].name, told[&7].name);
}

#[test]
fn a_long_list_begins_with_the_viewers_languages() {
    let codes = ["ara", "bul", "cze", "dan", "ger", "eng", "fin", "fre", "eng", "spa"];
    let tracks: Vec<PlayerTrack> = (1..).zip(codes).map(|(id, code)| listed(id, code, "")).collect();
    let late = listed(11, "por", "");
    let mut all: Vec<&PlayerTrack> = tracks.iter().collect();
    let order = TrackOrder::shown(&all, &["de", "", "en", "de"]);
    assert!(order[..3] == [5, 6, 9] && order.iter().collect::<HashSet<_>>().len() == codes.len());
    assert_eq!(TrackOrder::shown(&all[..5], &["de"]), [1, 2, 3, 4, 5], "a short one stays as it is");
    all.push(&late);
    let sorted: Vec<i64> = TrackOrder::sorted(&all, &order).iter().map(|track| track.id).collect();
    assert!(sorted[..10] == order[..] && sorted[10] == 11, "what comes later moves nothing");
}

fn lines(groups: &[FoundGroup]) -> Vec<&FoundLine> { groups.iter().flat_map(|group| &group.lines).collect() }
fn addons(groups: &[FoundGroup]) -> Vec<&str> { groups.iter().map(|group| group.addon.as_str()).collect() }

#[test]
fn they_are_grouped_by_language_and_addon() {
    AppLanguage::set("en-GB");
    let found = |id, language: &str, addon: Option<&str>, name: &str| PlayerTrack {
        id, name: name.to_owned(), label: addon.map_or_else(|| track(language, ""), |addon| added(language, "", addon)), ..PlayerTrack::default()
    };
    let all = [found(1, "eng", None, "English"), found(2, "fre", Some("A"), "French"), found(3, "eng", Some("A"), "English"),
        found(4, "eng", Some("B"), "English"),
        found(5, "eng", Some("A"), "English"), found(6, "eng", Some("A"), "English, SDH"), found(7, "", Some("B"), "Track 7")];
    let list = FoundList::new(&all, &[], |_| None, false, "en");
    assert_eq!(list.count(), 6);
    assert_eq!(list.languages.iter().map(|one| (one.id.as_str(), one.count)).collect::<Vec<_>>(), [("en", 4), ("fr", 1), ("", 1)]);
    let english = list.groups(Some("en"));
    assert_eq!(addons(&english), ["A", "B"]);
    assert_eq!(english[0].lines.iter().map(|line| line.name.as_str()).collect::<Vec<_>>(), ["English, 1", "English, 2", "English, SDH"]);
    assert_eq!(english[0].lines.iter().map(|line| line.id.clone()).collect::<Vec<_>>(), [3, 5, 6].map(FoundID::Track));
    assert_eq!(lines(&list.groups(None)).len(), 6);
}

/// An add-on often has the same files, but only says their language.
#[test]
fn files_are_listed_once_with_their_names() {
    let address = |path: &str| Url::parse(&format!("https://{path}")).unwrap();
    let found: Vec<FoundSubtitle> = [("subs.example/0", "A.2014-X", SubtitleMatch::Same), ("subs.example/1", "A.2014-Y", SubtitleMatch::Unknown)]
        .map(|(path, name, fits)| FoundSubtitle { subtitle: OnlineSubtitle { url: address(path), language: "eng".to_owned(), name: name.to_owned(),
            group: None }, fits })
        .into();
    let track = |id, addon: Option<&str>| {
        let marks = TrackMarks { is_added: true, addon: addon.map(str::to_owned), ..TrackMarks::default() };
        PlayerTrack { id, name: "English".to_owned(), selected: id == 2, label: TrackLabel::marked("en", "", marks), ..PlayerTrack::default() }
    };
    let place = |track: &PlayerTrack| match track.id { 2 => Some(found[1].id().clone()), 3 => Some(address("other.example/1")), _ => None };
    let tracks = [track(1, None), track(2, Some("Subs")), track(3, Some("More"))];
    let list = FoundList::new(&tracks, &found, place, false, "en");
    assert_eq!(list.count(), 3);
    let groups = list.groups(Some("en"));
    assert_eq!(addons(&groups), ["OpenSubtitles", "Subs", "More"]);
    let told: Vec<(FoundID, &str, bool)> = lines(&groups).into_iter().map(|line| (line.id.clone(), line.name.as_str(), line.is_on)).collect();
    assert_eq!(told, [(FoundID::Online(found[0].id().clone()), "A 2014-X", false), (FoundID::Track(2), "A 2014-Y", true),
        (FoundID::Track(3), "English", false)]);
    assert_eq!(FoundList::new(&tracks, &found, place, true, "en").count(), 2);
}

// Subtitles for a moment.

/// A film with one track of subtitles that the viewer can read.
#[derive(Default)]
struct Film { shown: Cell<bool>, is_lent: Cell<bool> }

impl Film { fn choose(&self) { self.shown.set(true); self.is_lent.set(false) } }

impl LendsSubtitles for Film {
    fn lend_subtitles(&self) -> bool {
        if !self.shown.replace(true) { self.is_lent.set(true) }
        self.is_lent.get()
    }
    fn take_subtitles_back(&self) { if self.is_lent.replace(false) { self.shown.set(false) } }
}

fn help(length: Option<Duration>) -> (Rc<Film>, Rc<SubtitleHelp>) {
    Settings::alone();
    let film = Rc::<Film>::default();
    let weak: Rc<dyn LendsSubtitles> = film.clone();
    (film, SubtitleHelp::with(Rc::downgrade(&weak), length))
}

#[test]
fn skipping_back_leaves_subtitles_off() {
    let (film, help) = help(None);
    help.skipped(-10.0);
    assert!(!film.shown.get() && !help.is_short.get());
}

#[test]
fn skipping_back_shows_subtitles_for_a_while_if_asked_to() {
    let (film, help) = help(Some(Duration::from_millis(100)));
    Settings::set(PlaybackSettings::SUBTITLES_AFTER_SKIP, true);
    run_until(async move {
        help.skipped(10.0);
        assert!(!film.shown.get());
        help.skipped(-10.0);
        assert!(film.shown.get() && help.is_short.get());
        for _ in 0..500 { if help.is_short.get() { millis(20).await } }
        assert!(!film.shown.get() && !help.is_short.get());
    });
}

#[test]
fn the_viewer_sets_how_long_they_stay() {
    let (film, help) = help(None);
    assert_eq!(PlaybackSettings::subtitle_seconds(), 10);
    Settings::set(PlaybackSettings::SUBTITLE_SECONDS, 7i64);
    assert_eq!(PlaybackSettings::subtitle_seconds(), 10, "it isn't among the choices");
    Settings::set(PlaybackSettings::SUBTITLES_AFTER_SKIP, true);
    Settings::set(PlaybackSettings::SUBTITLE_SECONDS, 30i64);
    help.skipped(-10.0);
    assert!(film.shown.get() && help.is_short.get() && help.seconds.get() == 30);
    help.stop();
}

#[test]
fn without_sound_there_are_subtitles() {
    let (film, help) = help(None);
    help.sound_is(true);
    assert!(film.shown.get());
    help.skipped(-10.0);
    assert!(!help.is_short.get(), "they stay anyway");
    help.sound_is(false);
    assert!(!film.shown.get());
    help.sound_is(true);
    film.choose();
    help.sound_is(false);
    assert!(film.shown.get(), "the viewer chose them in the meantime");
}
