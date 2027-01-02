//! What stands above the rows of Home, and what is there instead of them.

use crate::prelude::*;
use crate::settings::UpdateCard;
use crate::shell::{ElsewhereCard, short_card};
use pplay_logic::home::{EndlessRows, GesturesCard, HomeCard, HomeLack as Lack, ShelfState, StartCard as StartWords};

/// What the viewer should know first, above the rows.
pub struct HomeCards { pub state: ShelfState, pub can_play: bool, pub open_downloads: Act }

impl HomeCards {
    /// Each in a place of its own, so that the rows are as far from it as from each other.
    pub fn all(&self) -> Vec<El> {
        for_each(HomeCard::all(self.state, self.can_play, Core::shared()), |card| *card as usize, |card| {
            let [title, text, act] = match card { HomeCard::Update => return UpdateCard.el(), HomeCard::Elsewhere => return ElsewhereCard.el(), _ => card.words().unwrap_or_default() };
            match card {
                HomeCard::AddonsFailed => short_card(Icon::Refresh, title, text).act(act, "", || Core::shared().refresh()),
                HomeCard::Offline => { let open = self.open_downloads.clone(); short_card(Icon::Cloud, title, text).act(act, tr!("Shows what plays without a connection"), move || open()) }
                _ => short_card(Icon::Bolt, title, text).act(act, "", || { GesturesCard::end(); Places::shared().open(SettingsStep::Tips) }).close(GesturesCard::end),
            }.el()
        })
    }
}

/// For the first launch, when nothing can play yet.
#[derive(PartialEq)]
pub struct StartCard { pub has_account: bool }

impl View for StartCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, is_large, has_account) = (cx.theme(), cx.measures(), cx.text_size().is_accessibility(), self.has_account);
        let words = vstack(5.0, els![
            text(tr!("Get something to watch")).lettering(measures.row_head(), Bold).says(Says { role: Some(Role::Heading), ..Says::default() }),
            text(StartWords::text(has_account)).lettering(15.0, Regular).line_spacing(2.25).fg(theme.muted),
        ]).align(H::Leading).fixed(false, true);
        let other = ThemeButton::new(ButtonLook::Tinted).height(50.0);
        let buttons = els![
            ThemeButton::new(ButtonLook::Main).height(50.0).fills().padding(12.0).button(|| Places::shared().find_addons(), text(tr!("Find an add-on"))),
            if is_large { other.fills() } else { other }.button(move || { let places = Places::shared(); if has_account { places.add_addon(None) } else { places.open(SettingsStep::Account) } }, text(StartWords::other(has_account)).min_width(90.0)),
        ];
        vstack(14.0, els![words, if is_large { vstack(10.0, buttons) } else { hstack(10.0, buttons) }]).align(H::Leading)
            .padding(20.0).flex(Flexible { max_w: Some(560.0), align: Align::LEADING, ..flexible() }).back(theme.surface, Shape::rounded(theme.still_corner)).pad_x(measures.margin())
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// Why there is nothing on Home, and what helps.
pub struct HomeLack {
    pub state: ShelfState,
    pub can_play: bool,
    /// The kind that was chosen alone, when there is nothing of it.
    pub missing: Option<HomeKind>,
    /// The rows that Home makes by itself, if it does.
    pub endless: Option<&'static EndlessRows>,
    pub open_addons: Act,
    pub open_downloads: Act,
}

impl View for HomeLack {
    fn body(&self, _: &mut Cx) -> El {
        let Some(lack) = Lack::of(self.state, self.can_play, self.missing, self.endless) else { return empty() };
        let button = |look: ButtonLook, words: String, act: Act| ThemeButton::new(look).fills().button(move || act(), text(words));
        let add = || button(ButtonLook::Main, tr!("Add an add-on"), self.open_addons.clone());
        let again = || button(ButtonLook::Main, tr!("Try again"), Rc::new(|| pplay_logic::home::HomeShelf::shared().refresh()));
        let (show, buttons) = match lack {
            Lack::Missing(HomeKind::Films) => (Icon::Film, els![add()]),
            Lack::Missing(HomeKind::Series) => (Icon::Tv, els![add()]),
            Lack::Offline => (Icon::Cloud, els![again(), button(ButtonLook::Quiet, tr!("Downloads"), self.open_downloads.clone())]),
            Lack::Failed => (Icon::Refresh, els![again()]),
            Lack::Empty => (Icon::Puzzle, els![add()]),
        };
        let (title, words) = lack.words();
        notice(show, title, words, buttons).pad_x(20.0).pad_top(20.0)
    }
}
