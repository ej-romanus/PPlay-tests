//! The public lists and those of the viewer's add-ons, on the page that searches.

use crate::home::home_section;
use crate::letterboxd::LetterboxdSheet;
use crate::lists::{ListStrip, blank_lists};
use crate::prelude::*;
use crate::search::found;
use pplay_logic::letterboxd::Purpose;
use pplay_logic::lists::{FoundLists as Finding, KeyLine as KeyWords, LinkedList as Linked, ListFinder, ListIdeas as Ideas};
use pplay_logic::search::{Question, Wished};

/// Lists stand above the titles that a search found.
pub static HAS_LISTS_ABOVE: EnvKey<bool> = EnvKey::new(|| false);

/// The public lists and those of the viewer's add-ons that have these words in their name, below the titles that were found. Above them when the
/// words ask for a list and no title is called that.
pub struct FoundLists {
    pub words: String,
    /// One of them was opened.
    pub on_open: Act,
    pub titles: El,
}

impl View for FoundLists {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, words, finding) = (Core::shared(), self.words.as_str(), cx.keep(Finding::default));
        // Whether the words ask for a list, and which ones. Worked out away from the page, because it reads through the lists of several languages.
        let wanted = cx.state(|| (String::new(), false));
        let asks = wanted.with(|wanted| wanted.0 == words && wanted.1);
        let is_first = finding.is_first(words, asks, core.search.get().as_deref());
        let has_above = is_first && finding.now(words).is_some_and(|now| !now.is_empty());
        let row = || self.row(&finding, asks);
        let is_here = Places::shared().is_at_start(Place::Search);
        // As far apart as everything on the page.
        let content = vstack(20.0, els![is_first.then(row), self.titles.clone().env(&HAS_LISTS_ABOVE, has_above), (!is_first).then(row)]).align(H::Leading);
        let typed = self.words.clone();
        content.task_id((self.words.clone(), is_here), move || {
            let (finding, typed) = (finding.clone(), typed.clone());
            async move {
                let words = typed.clone();
                let asks = blocking(move || Finding::asks(&words, |words, year| Wished::new(words, year).is_some(), |words, year| Question::new(words, year).is_some())).await;
                wanted.set((typed.clone(), asks));
                finding.look(&typed, is_here, || core.board.peek()).await;
            }
        })
    }
}

impl FoundLists {
    fn row(&self, finding: &Finding, asks: bool) -> Vec<El> {
        let (words, now) = (self.words.as_str(), finding.now(&self.words));
        let has_some = now.as_ref().is_some_and(|now| !now.is_empty());
        let lists = (finding.is_waiting(words, asks) || has_some).then(|| home_section(tr!("Lists"), hands_over(now.is_some(), || {
            let (addons, lists) = now.as_ref().map(|now| (now.addons.clone(), now.lists.clone())).unwrap_or_default();
            ListStrip { addons, lists: lists.into(), on_open: self.on_open.clone() }.el()
        }, blank_lists)));
        els![
            lists,
            finding.needs_key(words, asks).then(KeyLine::usual),
            finding.leads_to_letterboxd(words, asks).then(|| letterboxd_lists(words)),
        ]
    }
}

/// Where the lists of other sites come from.
pub struct KeyLine { pub text: String, pub button: String }

impl KeyLine { pub fn usual() -> KeyLine { KeyLine { text: KeyWords::text(), button: KeyWords::button() } } }

impl View for KeyLine {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        let parts = els![text(self.text.as_str()).lettering(15.0, Regular).fg(theme.muted).fixed(false, true), word_button(self.button.as_str(), 16.0, || Places::shared().open(SettingsStep::Ratings))];
        if cx.text_size().is_accessibility() { vstack(0.0, parts).align(H::Leading) } else { hstack(14.0, parts) }
            .flex(Flexible { max_w: Some(640.0), align: Align::LEADING, ..flexible() }).in_margins()
    }
}

/// Letterboxd lets no app search in its lists, so its own page does.
#[track_caller]
fn letterboxd_lists(words: &str) -> El {
    let words = words.to_owned();
    ThemeButton::new(ButtonLook::Quiet).height(44.0).button(move || LetterboxdSheet { purpose: Purpose::Lists(words.clone()) }.open(),
        hstack(10.0, els![named_icon("mark-letterboxd", 60.0, 13.0), text(tr!("Search Letterboxd’s lists"))])).in_margins()
}

/// The address of a list stands in the field.
pub struct LinkedList { pub list: TitleList }

impl View for LinkedList {
    fn body(&self, _: &mut Cx) -> El {
        let list = self.list.clone();
        found(message(Icon::List, tr!("This is a list"), Linked::text(&list)), move || Places::shared().push(PageStep::List(list.clone())), caption(tr!("Open the list"), Icon::List, 21.0))
    }
}

/// On the first page of Search: the lists that the viewer has kept, and what most people like on MDBList.
pub struct ListIdeas { pub is_on_screen: bool }

impl View for ListIdeas {
    fn body(&self, cx: &mut Cx) -> El {
        let (ideas, is_on_screen) = (cx.keep(Ideas::default), self.is_on_screen);
        let (kept, popular) = (ideas.kept(), ideas.popular.get());
        vstack(cx.measures().row_gap(), els![
            (!kept.is_empty()).then(|| home_section(tr!("Your lists"), ListStrip::new(kept.clone()))),
            (!popular.is_empty()).then(|| home_section(tr!("Popular lists"), ListStrip::new(popular.clone()))),
        ]).align(H::Leading).pad_top(10.0)
            .task_id(is_on_screen, move || { let ideas = ideas.clone(); async move { ideas.look(&ListFinder::default(), is_on_screen).await } })
    }
}
