//! Finds films, series and people: at once among those that PPlay knows by itself, and then in the add-ons.

use crate::lists::{FoundLists, LinkedList};
use crate::prelude::*;
use crate::shell::PlaysLinks;
use crate::search::{SearchField, SearchIdeas, SearchResults};
use pplay_logic::search::{SearchPage as Search, Typed};

/// Finds films, series and people: at once among those that PPlay knows by itself, and then in the add-ons. Before anything is typed it offers something to
/// look around in.
pub struct SearchPage { pub is_on_screen: bool }

impl View for SearchPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, places, measures, is_on_screen) = (Core::shared(), Places::shared(), cx.measures(), self.is_on_screen);
        let (page, choices) = (cx.keep(Search::new), cx.state(|| 0_u64));
        // Beside the page's name where there is room, so that the results begin higher up. It goes by the window alone: a field that moves while someone types
        // loses the keyboard.
        let is_in_head = measures.has_top_bar() && !cx.text_size().is_accessibility();
        let submitted = page.clone();
        let field = SearchField {
            height: if is_in_head { 48.0 } else { 52.0 }, chosen: choices.get(),
            ..SearchField::new((&page.text).into(), (&page.is_focused).into(), move || submitted.submit(Places::shared(), || play(&submitted)))
        }.el();
        let margins = |what: El| what.pad_x(measures.margin());
        let ideas = || SearchIdeas { is_on_screen, page: page.clone() }.el();
        let content = match page.typed() {
            Typed::Words(words) if page.is_enough(&words) => {
                let (opened, typed) = (page.clone(), words.clone());
                FoundLists { titles: SearchResults { page: page.clone(), words: words.clone() }.el(), words, on_open: Rc::new(move || opened.recents.add(&typed)) }.el()
            }
            Typed::Nothing | Typed::Words(_) => ideas(),
            Typed::List(list) => LinkedList { list }.el(),
            Typed::Addon(link) => { let page = page.clone(); addon_link_found(move || page.look_at(link.clone(), places)) }
            Typed::Link { is_magnet } => { let page = page.clone(); link_found(is_magnet, move || play(&page)) }
            Typed::BadLink(why) => margins(message(Icon::Link, tr!("This link can’t be opened"), why)),
        };
        let (beside, below) = if is_in_head { (Some(field.max_width(620.0)), None) } else { (None, Some(margins(field))) };
        let wish = page.wish(is_on_screen, core);
        let (looks, prepares, called, taken, wished) = (page.clone(), page.clone(), page.clone(), page, wish.clone());
        NamedPage { limit: Some(measures.grid()), has_wide_aside: is_in_head, aside: beside, ..NamedPage::new(tr!("Search"), els![below, content]) }.el()
            .task_id(wish, move || { let (page, wish) = (looks.clone(), wished.clone()); async move { page.look(wish, core).await } })
            .task_id(is_on_screen, move || { let page = prepares.clone(); async move { if is_on_screen { page.prepare(core).await } } })
            // All of it is chosen, so that other words take its place.
            .task_id(places.search_calls(), move || { let page = called.clone(); async move { if page.called(places).await { choices.update(|choices| *choices += 1) } } })
            .on_change_initial(places.search_text.get(), move |_, _| taken.take_text(places))
    }
}

/// The link in the field.
fn play(page: &Search) { if Stage::shared().play_link(&page.text.peek()) { page.leave() } }

/// The link of an add-on stands in the field.
#[track_caller]
fn addon_link_found(look: impl Fn() + 'static) -> El {
    found(message(Icon::Puzzle, tr!("This is an add-on"), tr!("PPlay looks at it first, and adds it when you say so.")), look, text(tr!("Look at it")))
}

/// A link stands in the field.
#[track_caller]
fn link_found(is_magnet: bool, play: impl Fn() + 'static) -> El {
    let (title, words) = if is_magnet { (tr!("This is a magnet link"), tr!("This comes from other people’s devices, and yours can send parts of it on. They can see your internet address meanwhile.")) } else { (tr!("This is a link"), tr!("PPlay can play the video it leads to.")) };
    found(message(Icon::Link, title, words), play, caption(tr!("Play"), Icon::Play, 21.0))
}

/// What stands in the field, with what can be done about it.
#[track_caller]
pub(crate) fn found(what: El, act: impl Fn() + 'static, label: El) -> El {
    vstack(12.0, els![what, ThemeButton::new(ButtonLook::Main).fills().button(act, label)]).align(H::Leading).in_margins()
}
