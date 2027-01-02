//! What the player does by itself, and what its buttons do.

use pplay_logic::player::{PlaybackSettings, SkipChoice};
use pplay_logic::title::{DataLimit, SourceAim};

use crate::home::home_section;
use crate::prelude::*;

/// What the player does by itself, and what its buttons do.
pub struct PlaybackPage { pub go_back: Option<Act> }

impl View for PlaybackPage {
    fn body(&self, _: &mut Cx) -> El {
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Playback"), els![
            skipping_lines(),
            episode_lines(),
            player_lines(),
        ]) }.el()
    }
}

fn skipping_lines() -> El {
    let step = KeptSetting::new(PlaybackSettings::SKIP_STEP, PlaybackSettings::USUAL_SKIP_STEP);
    let openings = KeptSetting::new(PlaybackSettings::OPENINGS, SkipChoice::Button);
    let recaps = KeptSetting::new(PlaybackSettings::RECAPS, SkipChoice::Button);
    let credits = KeptSetting::new(PlaybackSettings::CREDITS, SkipChoice::Button);
    let goes_back = KeptSetting::new(PlaybackSettings::GOES_BACK, PlaybackSettings::USUAL_STEP_BACK);
    let skip_choice = |label: String, setting: KeptSetting<SkipChoice>| {
        choice_line(label, None, SkipChoice::ALL.to_vec(), setting.bind(), |choice| choice.name())
    };
    vstack(13.0, els![
        home_section(tr!("Skipping"), card(ruled([
            choice_line(tr!("Skip buttons"), None, PlaybackSettings::SKIP_STEPS.to_vec(), step.bind(), |n| tr!("%lld seconds", count = *n)),
            skip_choice(tr!("Intros"), openings),
            skip_choice(tr!("Recaps"), recaps),
            skip_choice(tr!("Credits"), credits),
            choice_line(tr!("Rewind when you continue"), None, PlaybackSettings::STEPS_BACK.to_vec(), goes_back.bind(),
                        |n| if *n == 0 { tr!("Nothing") } else { tr!("%lld seconds", count = *n) }),
        ]))).el(),
        remark(tr!("Films say in their chapters where these parts are. For the rest PPlay asks public lists, which only get the film’s number and length.")),
    ]).align(H::Leading)
}

fn episode_lines() -> El {
    let plays_next = KeptSetting::new(PlaybackSettings::PLAYS_NEXT, true);
    let asks_after = KeptSetting::new(PlaybackSettings::ASKS_AFTER, PlaybackSettings::USUAL_ASKING);
    let hides_spoilers = KeptSetting::new(PlaybackSettings::HIDES_SPOILERS, false);
    part(move |_| {
        let auto = plays_next.get();
        home_section(tr!("Episodes"), card(ruled([
            switch_line(plays_next.bind(), text(tr!("Play the next one by itself"))),
            choice_line(tr!("Ask if you’re still there"), None, PlaybackSettings::ASKINGS.to_vec(), asks_after.bind(),
                        |n| if *n == 0 { tr!("Never") } else { tr!("After %lld episodes", count = *n) }).disabled(!auto),
            switch_line(hides_spoilers.bind(), line_words(tr!("Hide spoilers"), tr!("Covers the picture and name of episodes you haven’t watched."))),
        ]))).el()
    })
}

fn player_lines() -> El {
    let shows_pictures = KeptSetting::new(PlaybackSettings::PICTURES, true);
    let changes_source = KeptSetting::new(PlaybackSettings::CHANGES_SOURCE, false);
    home_section(tr!("Player"), card(ruled([
        choice_line(tr!("Preferred source"), None, SourceAim::ALL.to_vec(), SourceAim::SETTING.bind(), |aim| aim.name()),
        choice_line(tr!("On mobile data"), None, DataLimit::ALL.to_vec(), DataLimit::SETTING.bind(), |limit| limit.name()),
        switch_line(changes_source.bind(), line_words(tr!("Leave a source that stalls"), tr!("Continues with another one by itself. Otherwise there is a button."))),
        switch_line(shows_pictures.bind(), line_words(tr!("Pictures on the timeline"), tr!("Opens the film a second time while you drag. Not for sources that people share."))),
    ]))).el()
}
