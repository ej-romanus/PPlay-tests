//! What the search page shows before anything is typed.

use crate::home::home_section;
use crate::lists::ListIdeas;
use crate::prelude::*;
use crate::search::{DescribeStrip, GenreGrid, chip_row};
use crate::title::HasTitleMenu;
use pplay_logic::search::{SearchIdeas as Ideas, SearchPage};

/// What the search page shows before anything is typed: recent searches, what one can describe, genres, and the first list of Discover.
pub struct SearchIdeas {
    pub is_on_screen: bool,
    /// Its recent searches, and the list, which stays when the core opens another one, and while something is typed.
    pub page: Rc<SearchPage>,
}

impl View for SearchIdeas {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, places, size, is_on_screen) = (Core::shared(), Places::shared(), cx.measures().poster(), self.is_on_screen);
        let (page, is_offline) = (&self.page, core.is_offline.get());
        let search: Rc<dyn Fn(&str)> = { let page = page.clone(); Rc::new(move |words| page.search(words)) };
        let ideas = page.ideas.ideas(core);
        let genres = ideas.as_ref().map(|ideas| ideas.genres()).filter(|genres| !genres.is_empty());
        let (asks, takes, leaves) = (page.clone(), page.clone(), page.clone());
        vstack(20.0, els![
            (!page.recents.texts().is_empty()).then(|| RecentStrip { page: page.clone(), search: search.clone() }),
            (!is_offline).then(|| DescribeStrip { search: search.clone() }),
            genres.zip(ideas.as_ref()).map(|(genres, ideas)| GenreGrid { genres, posters: ideas.items.clone() }),
            ideas.as_ref().filter(|ideas| !ideas.items.is_empty()).map(|ideas| {
                let cards = for_each(ideas.items.iter(), |poster| poster.id.clone(), |poster| poster_card(poster, size).title_menu(poster));
                home_section(Ideas::name(ideas), strip(cards)).open(|| Places::shared().push(PageStep::Discover { choice: None })).el().pad_top(10.0)
            }),
            ListIdeas { is_on_screen },
        ]).align(H::Leading)
            .task_id((is_on_screen, is_offline, Ideas::addons(core)), move || { let page = asks.clone(); async move { page.ideas.ask(is_on_screen, places, core).await } })
            .on_change(page.ideas.open(places, core), move |_, discover| takes.ideas.take(discover.clone(), places, core))
            .on_disappear(move || leaves.ideas.leave(places, core))
    }
}

/// The last searches beside each other. A tap searches again.
struct RecentStrip { page: Rc<SearchPage>, search: Rc<dyn Fn(&str)> }

impl View for RecentStrip {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, asks_to_clear, texts) = (cx.theme(), cx.state(|| false), self.page.recents.texts());
        // One or two are gone as fast by themselves.
        let can_clear = texts.len() > 2;
        let recents = for_each(texts, |words| words.clone(), |words| {
            let (search, page, again, old) = (self.search.clone(), self.page.clone(), words.clone(), words.clone());
            hstack(0.0, els![
                text(words.as_str()).lettering(15.0, SemiBold).line_limit(1).pad_leading(17.0).min_height(44.0).press_button(move || search(&again)).accessibility_label(tr!("Search for %@", words)),
                icon_button(tr!("Forget %@", words), Icon::Close, 15.0, move || page.recents.remove(&old)).fg(theme.muted),
            ])
                // As a chip has it, which this can't be with two things to press.
                .background(Shape::rounded(ChipFace::ROUND).fill(theme.faint(0.08)).overlay(Shape::rounded(ChipFace::ROUND).border(theme.faint(0.22), 1.0)).pad_y(3.0))
        });
        let page = self.page.clone();
        chip_row(els![recents, can_clear.then(|| ThemeButton::new(ButtonLook::Quiet).height(44.0).button(move || asks_to_clear.set(true), text(tr!("Clear"))))]).pad_y(-3.0)
            .says(Says { label: Some(tr!("Recent searches").into()), ..Says::default() })
            .dialog(asks_to_clear.bind(), move || { let page = page.clone(); Dialog::new(tr!("Clear all recent searches?")).button(tr!("Clear"), ButtonRole::Destructive, move || page.recents.clear()) })
    }
}
