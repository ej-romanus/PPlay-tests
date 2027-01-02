//! What films start with. In the player everything can still be chosen, and that stays with the film or series.

use pplay_base::AppLanguage;
use pplay_logic::player::PlaybackSettings;
use pplay_logic::player::tracks::{Spoken, SubtitleChoice};

use crate::home::home_section;
use crate::prelude::*;

/// What films start with. In the player everything can still be chosen, and that stays with the film or series.
pub struct LanguagesPage { pub go_back: Option<Act> }

impl View for LanguagesPage {
    fn body(&self, _: &mut Cx) -> El {
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Languages"), els![
            own_lines(),
            sound_lines(),
            subtitle_lines(),
            help_lines(),
        ]) }.el()
    }
}

fn own_lines() -> El {
    vstack(13.0, els![
        home_section(tr!("PPlay itself"), card(els![
            row_line(tr!("Language of PPlay")).value(AppLanguage::name()).button(|| open_link("ms-settings:regionlanguage"))
                .accessibility_hint(tr!("Opens the settings of your device")),
        ])).el(),
        remark(tr!("Titles and stories stay in the language your add-ons have them in.")),
    ]).align(H::Leading)
}

fn sound_lines() -> El {
    let sound = KeptSetting::new(PlaybackSettings::SOUND, Spoken::own());
    let japanese_anime = KeptSetting::new(PlaybackSettings::JAPANESE_ANIME, true);
    let prefers_original = KeptSetting::new(PlaybackSettings::PREFERS_ORIGINAL, true);
    let shows = KeptSetting::new(PlaybackSettings::SHOWS_SUBTITLES, SubtitleChoice::Always);
    part(move |_| {
        let now_sound = sound.get();
        let shows_now = shows.get();
        let mut choices = vec![PlaybackSettings::FILMS_OWN.to_owned()];
        choices.extend(Spoken::choices());
        let mut rows = vec![choice_line(tr!("Audio language"), None, choices, sound.bind(), |code| {
            if code == PlaybackSettings::FILMS_OWN { tr!("What the film starts with") } else { Spoken::name(code).unwrap_or_else(|| code.clone()) }
        })];
        if now_sound != PlaybackSettings::FILMS_OWN {
            let note = if shows_now == SubtitleChoice::Never { tr!("Only while subtitles are on.") } else { tr!("A Korean film plays in Korean, for example.") };
            rows.push(switch_line(prefers_original.bind(), line_words(tr!("Original language instead of a dub"), note)).disabled(shows_now == SubtitleChoice::Never));
        }
        rows.push(switch_line(japanese_anime.bind(), text(tr!("Japanese for anime"))));
        vstack(13.0, els![
            home_section(tr!("Audio"), card(ruled(rows))).el(),
            remark(tr!("What you pick in the player is kept for that film or series.")),
        ]).align(H::Leading)
    })
}

fn subtitle_lines() -> El {
    let language = KeptSetting::new(PlaybackSettings::SUBTITLES, Spoken::own());
    let shows = KeptSetting::new(PlaybackSettings::SHOWS_SUBTITLES, SubtitleChoice::Always);
    let finds = KeptSetting::new(PlaybackSettings::FINDS_SUBTITLES, true);
    part(move |_| {
        let shows_now = shows.get();
        let wants_sounds = Bind::new(PlaybackSettings::wants_sounds, |on| Settings::set(PlaybackSettings::WANTS_SOUNDS, on));
        vstack(13.0, els![
            home_section(tr!("Subtitles"), card(ruled([
                choice_line(tr!("Show subtitles"), None, SubtitleChoice::ALL.to_vec(), shows.bind(), |choice| choice.name()),
                choice_line(tr!("Language"), None, Spoken::choices(), language.bind(), |code| Spoken::name(code).unwrap_or_else(|| code.clone())),
                switch_line(wants_sounds, line_words(tr!("For the hard of hearing"), tr!("With sounds and who is speaking, where a film has them."))),
                switch_line(finds.bind(), line_words(tr!("Find missing ones by itself"), tr!("Asks OpenSubtitles and your subtitle add-ons when a film has none."))),
            ]))).el(),
            (shows_now == SubtitleChoice::Never).then(|| remark(tr!("Lines in another language still get subtitles, if the film marks them."))),
        ]).align(H::Leading)
    })
}

fn help_lines() -> El {
    let after_skip = KeptSetting::new(PlaybackSettings::SUBTITLES_AFTER_SKIP, false);
    let seconds = KeptSetting::new(PlaybackSettings::SUBTITLE_SECONDS, PlaybackSettings::USUAL_SUBTITLE_TIME);
    let while_muted = KeptSetting::new(PlaybackSettings::SUBTITLES_WHILE_MUTED, true);
    part(move |_| {
        let is_on = after_skip.get();
        home_section(tr!("Subtitles when you need them"), card(ruled([
            switch_line(after_skip.bind(), line_words(tr!("After skipping back"), tr!("For a moment, even when subtitles are off."))),
            choice_line(tr!("How long they stay"), None, PlaybackSettings::SUBTITLE_TIMES.to_vec(), seconds.bind(), |n| tr!("%lld seconds", count = *n)).disabled(!is_on),
            switch_line(while_muted.bind(), text(tr!("While the sound is off"))),
        ]))).el()
    })
}
