//! The rows and notes that `SearchResults` puts together.

use crate::home::{blank_strip, home_section};
use crate::library::KeptPoster;
use crate::lists::HAS_LISTS_ABOVE;
use crate::people::face;
use crate::prelude::*;
use crate::search::Opened;
use crate::title::HasTitleMenu;
use pplay_logic::search::{SearchGroup, SearchLack, Wished};

pub struct YourTitles { pub titles: Vec<KeptTitle>, pub on_open: Opened }

impl View for YourTitles {
    fn body(&self, cx: &mut Cx) -> El {
        let size = cx.measures().poster();
        home_section(tr!("From your library"), strip(for_each(self.titles.iter(), |title| title.id.clone(), |title| {
            let (open, name) = (self.on_open.clone(), title.name.clone());
            KeptPoster { on_open: Some(Rc::new(move || open(&name))), ..KeptPoster::new(title.clone(), size) }.el()
        }))).el()
    }
}

/// The films and series that fit the words best, larger and with their years, because many share a name.
pub struct TopResults { pub posters: Vec<Poster>, pub on_open: Opened }

impl View for TopResults {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size) = (cx.theme(), cx.measures().top_poster());
        let cards = for_each(self.posters.iter(), |poster| poster.key(), |poster| {
            let (title, facts, open, name) = (TitleRef::from(poster), poster.kind_and_years(), self.on_open.clone(), poster.name.clone());
            let spoken = format!("{}, {facts}", poster.name);
            let label = vstack(6.0, els![
                PosterView::new(Some(title.clone())).size(size),
                text(facts).lettering(14.0, SemiBold).fg(theme.muted).line_limit(1).width_at(size.w, H::Leading),
            ]).align(H::Leading);
            let pictured = title.clone();
            title_card(title, move || TitlePicture::new(pictured.clone(), size).el(), label).preview(Some(poster.clone())).on_open(move || open(&name)).el()
                .says(Says { label: Some(spoken.into()), role: Some(Role::Button), is_whole: true, ..Says::default() }).title_menu(poster)
        });
        // With another first one it begins at its left end again.
        home_section(tr!("Top results"), strip(cards).id(self.posters.first().map(Poster::key))).el()
    }
}

/// Films or series, whichever add-on has them. Without any it is still waiting for them.
pub struct SearchGroupRow { pub group: SearchGroup, pub on_open: Opened }

impl View for SearchGroupRow {
    fn body(&self, cx: &mut Cx) -> El {
        let (size, items) = (cx.measures().poster(), &self.group.items);
        let (is_waiting, name) = (items.is_empty(), self.group.name());
        let content = hands_over(!is_waiting, || {
            strip(for_each(items.iter(), |poster| poster.key(), |poster| {
                let (open, name) = (self.on_open.clone(), poster.name.clone());
                poster_card(poster, size).on_open(move || open(&name)).title_menu(poster)
            })).id(items.first().map(Poster::key))
        }, || blank_strip(size, false));
        let label = if is_waiting { tr!("Searching") } else { name.clone() };
        home_section(name, content).el().says(Says { label: Some(label.into()), is_whole: is_waiting, ..Says::default() })
    }
}

/// Actors and those who made something, with their faces. A tap leads to all they did.
pub struct PeopleRow { pub people: Vec<Person>, pub on_open: Opened }

impl View for PeopleRow {
    fn body(&self, cx: &mut Cx) -> El {
        let size = if cx.measures().kind() == MeasuresKind::Phone { 78.0 } else { 96.0 };
        home_section(tr!("People"), strip(for_each(self.people.iter().cloned(), |person| person.id.clone(), |person| {
            let (open, name, picture) = (self.on_open.clone(), Rc::<str>::from(person.name.as_str()), person.picture.clone());
            PlainPress::LIFT.button(move || { open(&person.name); Places::shared().open_person(person.clone()) }, face(&name, picture, size))
                .says(Says { label: Some(name), hint: Some(tr!("Shows what else they did").into()), is_whole: true, ..Says::default() })
        }))).el()
    }
}

pub struct SearchLackNote {
    pub lack: SearchLack,
    pub words: String,
    /// Something that the device has stands above it.
    pub is_below_others: bool,
    pub is_still_asking: bool,
    /// One of several add-ons didn't answer.
    pub has_failed: bool,
    pub try_again: Act,
}

impl View for SearchLackNote {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_offline) = (cx.theme(), Core::shared().is_offline.get());
        let is_below_others = self.is_below_others || *cx.env(&HAS_LISTS_ABOVE);
        let words = self.lack.words(&self.words, is_below_others, self.is_still_asking, self.has_failed, is_offline);
        let (show, button) = match self.lack {
            SearchLack::NothingFound => (Icon::Search, ThemeButton::new(ButtonLook::Quiet).height(48.0)),
            SearchLack::Failed => (if is_offline { Icon::Cloud } else { Icon::Refresh }, ThemeButton::new(ButtonLook::Main).height(50.0)),
        };
        let again = self.try_again.clone();
        let buttons = els![words.can_try_again.then(|| button.fills().button(move || again(), text(tr!("Try again"))))];
        vstack(14.0, els![
            notice(show, words.title, words.text, buttons),
            words.note.map(|note| text(note).lettering(14.0, Regular).fg(theme.muted).text_align(H::Center)),
        ]).fill_width(H::Center).pad_x(24.0).pad_top(if is_below_others { 20.0 } else { 60.0 })
    }
}

/// The same below what the device knows by itself, in a few quiet words.
pub struct MissingNote { pub try_again: Act }

impl View for MissingNote {
    fn body(&self, _: &mut Cx) -> El {
        let again = self.try_again.clone();
        vstack(12.0, els![
            remark(SearchLack::why(Core::shared().is_offline.get())),
            ThemeButton::new(ButtonLook::Quiet).height(44.0).button(move || again(), text(tr!("Try again"))).in_margins(),
        ]).align(H::Leading)
    }
}

/// The add-ons were asked for another name than the one that was typed.
pub struct CorrectedNote { pub name: String, pub typed: String, pub keep: Act }

impl View for CorrectedNote {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, keep) = (cx.theme(), self.keep.clone());
        vstack(9.0, els![
            text(tr!("Showing results for “%@”", self.name)).lettering(15.0, SemiBold).fg(theme.muted).says(Says { role: Some(Role::Heading), ..Says::default() }),
            chip(tr!("Search for “%@” instead", self.typed), false, move || keep()),
        ]).align(H::Leading).fill_width(H::Leading).in_margins()
    }
}

/// In the place of what fits a description, while the lists are looked through.
pub struct DescribedBlanks { pub wish: Rc<Wished> }

impl View for DescribedBlanks {
    fn body(&self, cx: &mut Cx) -> El {
        let (measures, wish) = (cx.measures(), &self.wish);
        let names = match &wish.like { Some(like) => vec![tr!("Like %@", pplay_base::words::capitalized(like))], None => wish.ideas.iter().map(|idea| idea.name.to_string()).collect() };
        vstack(measures.row_gap(), for_each(names, |name| name.clone(), |name| home_section(name, blank_strip(measures.poster(), false)).el())).align(H::Leading)
    }
}
