use super::shown_tests::{film, finder};
use super::wished_tests::{COMEDIES, finder as describes};
use super::*;
use crate::core::{BoardRow, LoadState, Search};
use crate::letterboxd::SeenTitles;
use pplay_base::{AppLanguage, exec};
use std::sync::Arc;

fn asked(words: &str) -> SearchAsked {
    let titles = Arc::new(finder(vec![film("tt1", "90s Comedies", "1999"), film("tt2", "Kestrel", "2001")], Vec::new()));
    SearchAsked {
        words: words.into(), found: Some(Arc::new(titles.find(words))), finder: Some(titles), asks: words.into(), is_typed: false, corrected: None, is_question: false,
    }
}

fn answer(asked: &SearchAsked, state: LoadState, items: Vec<crate::core::Poster>) -> SearchStep {
    let rows = vec![BoardRow { r#type: "movie".into(), addon: "One".into(), state, items: Arc::new(items), ..BoardRow::default() }];
    let search = Search { text: asked.asks.clone(), state, problem: None, rows };
    SearchStep { found: asked.found.clone(), answer: Some(Arc::new(search)), is_late: false }
}

#[test]
fn a_description_stands_first_unless_a_film_is_called_that() {
    AppLanguage::set_viewer(&["en"], "GB", None);
    exec::run_until(async {
        let results = SearchResults::new(describes(Some(COMEDIES)));
        let films = asked("comedies from the 90s");
        results.describe(&films.words, false, SeenTitles::default(), || false).await;
        let plan = results.plan(&films);
        assert!(matches!(&plan.described_first, Some(DescribedView::Rows { rows, is_dim: false }) if rows[0].name == "Films that fit" && rows[0].items.len() == 2));
        assert!(plan.has_device && plan.has_addons && plan.described_last.is_none() && !plan.has_questions_first);
        // A whole name means the film, so what it describes comes below it.
        let called = asked("90s comedies");
        results.describe(&called.words, false, SeenTitles::default(), || true).await;
        results.work(&called, answer(&called, LoadState::Ready, Vec::new())).await;
        let plan = results.plan(&called);
        assert!(plan.described_first.is_none() && plan.described_last.is_some());
        // A question stands above both, and the add-ons aren't asked for it.
        let question = SearchAsked { is_question: true, ..asked("comedies from the 90s") };
        let plan = SearchResults::new(describes(Some(COMEDIES))).plan(&question);
        assert!(plan.has_questions_first && !plan.has_addons && plan.has_device);
    });
}

#[test]
fn what_was_meant_takes_the_place_of_nothing() {
    AppLanguage::set_viewer(&["en"], "GB", None);
    exec::run_until(async {
        let results = SearchResults::new(describes(Some(COMEDIES)));
        let slip = asked("kestrle");
        assert_eq!(results.finish(&slip), SearchEnd::Nothing);
        results.work(&slip, answer(&slip, LoadState::Loading, Vec::new())).await;
        assert!(!results.is_done(&slip) && results.plan(&slip).head.is_none());
        results.work(&slip, answer(&slip, LoadState::Empty, Vec::new())).await;
        assert!(results.is_done(&slip));
        assert_eq!(results.plan(&slip).head, Some(SearchHead::Meant(vec!["Kestrel".into()])));
        assert_eq!(results.finish(&slip), SearchEnd::Correct("Kestrel".into()));
        // The viewer wants it as it is.
        let corrected = SearchAsked { corrected: Some("Kestrel".into()), ..slip };
        assert_eq!(results.plan(&corrected).head, Some(SearchHead::Corrected("Kestrel".into())));
        assert_eq!(results.finish(&corrected), SearchEnd::Say("1 result".into()));
        assert_eq!(results.finish(&corrected), SearchEnd::Nothing, "it was said");
    });
}

#[test]
fn says_what_is_missing() {
    AppLanguage::set_viewer(&["en"], "GB", None);
    exec::run_until(async {
        let results = SearchResults::new(describes(Some(COMEDIES)));
        let nothing = asked("xyzzy");
        results.work(&nothing, answer(&nothing, LoadState::Empty, Vec::new())).await;
        assert_eq!(results.plan(&nothing).lack, Some(LackView::Notice { lack: SearchLack::NothingFound, is_below_others: false, has_ideas: true }));
        let known = asked("kestrel");
        results.work(&known, answer(&known, LoadState::Failed, Vec::new())).await;
        assert_eq!(results.plan(&known).lack, Some(LackView::Missing));
        let words = SearchLack::NothingFound.words("xyzzy", false, false, true, false);
        assert!(words.title == "Nothing called “xyzzy”" && words.can_try_again && words.note.is_some());
    });
}
