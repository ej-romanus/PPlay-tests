//! The main page of Settings, with search across every setting.

use pplay_logic::downloads::{DownloadWords, Downloads};
use pplay_logic::letterboxd::Letterboxd;
use pplay_logic::settings::{SettingsEntry, SettingsFinder};
use pplay_logic::updates::Notices;

use crate::home::home_section;
use crate::prelude::*;
use crate::search::SearchField;
use crate::settings::version_number;
use crate::shell::follow;

/// The main page of Settings, with search across every setting.
pub struct SettingsPage {}

impl View for SettingsPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (words, is_focused) = (cx.state(String::new), cx.state(|| false));
        let query = words.get();
        let field = SearchField {
            prompt: tr!("Find a setting").into(),
            label: tr!("Find a setting").into(),
            ..SearchField::new(words.bind(), is_focused.bind(), move || is_focused.set(false))
        }.el().in_margins();
        let body = if query.chars().all(char::is_whitespace) { everything() } else { found(&query) };
        NamedPage { go_back: Some(Rc::new(|| Places::shared().go_back())), ..NamedPage::new(tr!("Settings"), els![field, body]) }.el()
            .background(empty().on_shortcut(Shortcut::ctrl('f'), move || is_focused.set(true)).accessibility_hidden(true))
    }
}

fn found(text: &str) -> El {
    let entries = SettingsFinder::find(text);
    if entries.is_empty() {
        return notice(Icon::Search, tr!("No such setting"), tr!("Try another word for it, such as “intro” or “captions”."), els![]).pad_x(24.0).pad_top(30.0)
    }
    card(ruled(entries.into_iter().map(|entry: SettingsEntry| {
        let (page_name, page_icon) = SettingsFinder::page(&entry.step);
        let value = if page_name == entry.name { String::new() } else { page_name };
        let step = entry.step;
        row_line(entry.name).icon(icon_of(page_icon)).value(value).button(move || follow(step.clone()))
    })))
}

fn everything() -> El {
    let core = Core::shared();
    let account = core.account.get();
    let gives_sources = core.gives_sources();
    let addon_count = core.addons.with(|addons| addons.len());
    let letterboxd = Letterboxd::shared().profile().map_or_else(|| tr!("Sign in"), |profile| profile.name);
    let theme_title = Look::shared().theme(None).title;
    let notices_value = if pplay_logic::updates::NoticeSubject::ALL.into_iter().any(|one| Notices::shared().wants(one)) { tr!("On") } else { tr!("Off") };

    vstack(28.0, els![
        home_section(tr!("You"), card(ruled([
            line(tr!("Account"), Icon::User, if account.state == AccountState::SignedIn { tr!("Signed in") } else { tr!("Sign in") }, "", SettingsStep::Account),
            line("Letterboxd".to_owned(), Icon::Eye, letterboxd, "", SettingsStep::Letterboxd),
            line(tr!("Add-ons"), Icon::Puzzle, if gives_sources { addon_count.to_string() } else { String::new() },
                 if gives_sources { tr!("Where films and series come from") } else { tr!("Add one to play films and series") }, SettingsStep::Addons),
        ]))).el(),
        home_section(tr!("Watching"), card(ruled([
            line(tr!("Playback"), Icon::Film, "", tr!("Skipping, next episode, quality"), SettingsStep::Playback),
            line(tr!("Languages"), Icon::Globe, "", tr!("What you hear and read"), SettingsStep::Languages),
            line(tr!("Subtitles"), Icon::Subs, "", tr!("Size, place, letters and timing"), SettingsStep::Subtitles),
            line(tr!("Picture"), Icon::Picture, "", tr!("Sharper films, HDR, black bars"), SettingsStep::Picture),
            line(tr!("Sound"), Icon::Sound, "", tr!("Louder, in time, spatial audio"), SettingsStep::Sound),
            line(tr!("Player buttons"), Icon::Grip, "", tr!("Which ones, and in what order"), SettingsStep::Buttons),
        ]))).el(),
        home_section(tr!("How PPlay looks"), card(ruled([
            line(tr!("Appearance"), Icon::Palette, theme_title, tr!("Theme, posters"), SettingsStep::Appearance),
            line(tr!("Home"), Icon::Home, "", tr!("Its rows, and what leads them"), SettingsStep::HomeRows),
            line(tr!("Ratings"), Icon::Stats, "", tr!("Scores from more sites"), SettingsStep::Ratings),
        ]))).el(),
        home_section(tr!("This device"), card(ruled([
            downloads_line(),
            line(tr!("Notifications"), Icon::Bell, notices_value, tr!("New episodes and finished downloads"), SettingsStep::Notices),
            line(tr!("Open a link or file"), Icon::Link, "", tr!("A web address, a magnet link or a film of yours"), SettingsStep::Link),
            line(tr!("Copy your settings"), Icon::Doc, "", tr!("To another device"), SettingsStep::Copy),
        ]))).el(),
        home_section(tr!("Help"), card(ruled([
            line(tr!("Tips"), Icon::Bolt, "", tr!("What touches and searches can do"), SettingsStep::Tips),
            line(tr!("Share PPlay"), Icon::Send, "", tr!("With your add-ons, for a friend"), SettingsStep::Share),
            line(tr!("This version"), Icon::Info, version_number(), "", SettingsStep::Version),
        ]))).el(),
    ]).align(H::Leading)
}

fn line(name: String, show: Icon, value: impl Into<Rc<str>>, note: impl Into<Rc<str>>, step: SettingsStep) -> El {
    row_line(name).icon(show).value(value).note(note).button(move || follow(step.clone()))
}

/// Apart from the rest, because the space used changes all the time while something loads.
fn downloads_line() -> El {
    part(|_| {
        let used = Downloads::shared().used();
        line(tr!("Downloads"), Icon::Drop, if used > 0 { DownloadWords::size(used) } else { String::new() }, "", SettingsStep::Downloads)
    })
}
