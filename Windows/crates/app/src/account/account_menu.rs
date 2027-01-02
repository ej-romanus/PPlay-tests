//! The viewer in the corner of the window.

use crate::downloads::{DownloadMark, downloads_item};
use crate::prelude::*;
use crate::shell::PlaceWords;

/// The viewer's picture from Letterboxd, or a person in outline as long as there is none.
/// - `disc`: behind the letter or the outline.
#[track_caller]
pub fn portrait(size: f64, disc: Tone, ink: Tone) -> El {
    icon(Icon::User, (size * 0.56).round()).text_up_to(TextSize::LARGE).fg(ink).frame(size, size).background(color(disc)).clip_shape(Shape::Circle).accessibility_hidden(true)
}

/// The viewer in the corner, with what belongs to them and not to a film: the account, the downloads, the add-ons and the settings. It is there
/// whether or not anyone is signed in.
pub struct AccountMenu { pub size: f64, pub disc: Tone, pub ink: Tone }

impl View for AccountMenu {
    fn body(&self, _: &mut Cx) -> El {
        let (size, disc, ink) = (self.size, self.disc, self.ink);
        menu(items, move |cx, is_open| {
            let is_current = matches!(Places::shared().current(), Place::Addons | Place::Settings);
            let face = portrait(size, disc, ink).overlay(if is_current { Shape::Circle.border(ink, 2.0) } else { empty() })
                .overlay(DownloadMark { size: size + 6.0, ground: Some(cx.theme().bar) }).min_height(44.0);
            PlainPress::PRESS.face(cx, face, is_open).help(tr!("Account and settings"))
                .says(Says { label: Some(tr!("Account and settings").into()), role: Some(Role::Button), is_selected: is_current.then_some(true), is_whole: true, ..Says::default() })
        })
    }
}

fn items() -> Vec<MenuItem> {
    let (core, places) = (Core::shared(), Places::shared());
    let item = |name: String, show: Icon, act: fn(&'static Places)| MenuItem::new(name, move || act(places)).icon(icon(show, 18.0));
    vec![
        item(Place::Settings.name(), Place::Settings.icon(), |places| places.choose(Place::Settings)),
        item(if core.account.peek().state == AccountState::SignedIn { tr!("Account") } else { tr!("Sign in") }, Icon::User, |places| places.open(SettingsStep::Account)),
        item(Place::Addons.name(), Place::Addons.icon(), |places| places.open(SettingsStep::Addons)),
        downloads_item(|| places.open(SettingsStep::Downloads)),
        item(tr!("Queue"), Icon::Rows, |places| places.open_queue()),
        item(tr!("What you’ve watched"), Icon::Stats, |places| places.open_past()),
        item(tr!("Letterboxd"), Icon::Eye, |places| places.open(SettingsStep::Letterboxd)),
    ]
}
