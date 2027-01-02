//! What was found: at once what the device knows, and below it what the add-ons say.

use crate::prelude::*;
use crate::search::{AskedRows, CorrectedNote, DescribedBlanks, DescribedRows, MeantNames, MissingNote, PeopleRow, SearchGroupRow, SearchLackNote, TopResults, YourTitles};
use crate::title::HasTitleMenu;
use crate::home::home_section;
use pplay_logic::lists::Rater;
use pplay_logic::search::{Answers, Asking, DescribedView, LackView, SearchAsked, SearchEnd, SearchHead, SearchPage, SearchResults as Results, Wish};

/// A title or a person with this name was opened.
pub type Opened = Rc<dyn Fn(&str)>;

/// What was found: at once what the device knows, and below it what the add-ons say. Rows only change when there is something new for them.
pub struct SearchResults {
    /// What is found by itself, and what else the page knows.
    pub page: Rc<SearchPage>,
    pub words: String,
}

impl View for SearchResults {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, measures, words) = (Core::shared(), cx.measures(), self.words.as_str());
        let results = cx.keep(Results::default);
        // The words may be a question.
        let asking = cx.keep(|| Asking::new(Answers::default()));
        // Whose ratings the viewer wants to see instead, and for which words.
        let rater = cx.state(|| None::<(String, Rater)>);
        let page = &self.page;
        let asked = SearchAsked {
            words: self.words.clone(), found: page.found(), finder: page.finder(), asks: page.asks(words), is_typed: page.is_typed(words), corrected: page.corrected(words),
            is_question: asking.question.with(Option::is_some),
        };
        let on_open: Opened = { let (page, words) = (page.clone(), self.words.clone()); Rc::new(move |name| page.opened(name, &words)) };
        let plan = results.plan(&asked);
        let questions = || {
            let (read, written) = (self.words.clone(), self.words.clone());
            let other = Bind::new(move || rater.with(|rater| rater.as_ref().filter(|rater| rater.0 == read).map(|rater| rater.1)), move |new: Option<Rater>| rater.set(new.map(|new| (written.clone(), new))));
            AskedRows { asking: asking.clone(), rater: other, on_open: on_open.clone() }
        };
        let described = plan.described_first.as_ref().map(|view| match view {
            DescribedView::Rows { rows, is_dim } => DescribedRows { rows: rows.clone(), left_out: results.wish().and_then(|wish| wish.left_out.clone()), is_dim: *is_dim, on_open: on_open.clone() }.el(),
            DescribedView::Blanks => match results.wish() { Some(wish) => DescribedBlanks { wish }.el(), None => empty() },
        });
        let content = vstack(measures.row_gap(), els![
            plan.has_questions_first.then(questions),
            plan.head.clone().map(|head| self.head(head)),
            described,
            plan.has_device.then(|| self.from_device(&results, &asked, &on_open)),
            plan.has_addons.then(|| self.from_addons(cx, &results, &asked, plan.lack, &on_open)),
            plan.has_questions_last.then(questions),
            plan.described_last.clone().map(|rows| DescribedRows { rows, left_out: results.wish().and_then(|wish| wish.left_out.clone()), is_dim: false, on_open: on_open.clone() }),
        ]).align(H::Leading);

        // Finding
        let (step, sent, is_held, is_done) = (results.step(&asked, core), results.sent(&asked.asks, core), results.is_held(), results.is_done(&asked));
        let other = rater.get().filter(|rater| rater.0 == self.words).map(|rater| rater.1);
        let wish = Wish { words: self.words.clone(), rater: other, is_here: Places::shared().is_at_start(Place::Search) };
        let pause = (asked.is_typed && other.is_none()).then_some(Duration::from_millis(350));
        let content = { let (results, asked, now) = (results.clone(), asked.clone(), step.clone());
            content.task_id(step, move || { let (results, asked, step) = (results.clone(), asked.clone(), now.clone()); async move { results.work(&asked, step).await } }) };
        let content = { let (results, now) = (results.clone(), sent.clone());
            content.task_id(sent, move || { let (results, sent) = (results.clone(), now.clone()); async move { results.wait(sent).await } }) };
        let content = { let results = results.clone();
            content.task_id(is_held, move || { let results = results.clone(); async move { results.dim(is_held).await } }) };
        let content = { let (results, page, asked) = (results.clone(), page.clone(), asked.clone());
            content.task_id(self.words.clone(), move || {
                let (results, page, words, is_typed) = (results.clone(), page.clone(), asked.words.clone(), asked.is_typed);
                async move { results.describe(&words, is_typed, pplay_base::untracked(|| core.seen_titles()), || page.found().is_some_and(|found| found.is_named)).await }
            }) };
        let content = { let now = wish.clone();
            content.task_id(wish, move || { let (asking, wish) = (asking.clone(), now.clone()); async move { asking.look(wish, pause).await } }) };
        let content = { let results = results.clone();
            content.task_id(self.words.clone(), move || { let results = results.clone(); async move { results.slow().await } }) };
        let (page, results) = (page.clone(), results);
        content.on_change(is_done, move |_, is_done| if *is_done { match results.finish(&asked) {
            SearchEnd::Nothing => {}
            SearchEnd::Correct(name) => page.correct(&asked.words, name),
            SearchEnd::Say(words) => announce(&words),
        } })
    }
}

impl SearchResults {
    /// What else could be meant.
    fn head(&self, head: SearchHead) -> El {
        let page = self.page.clone();
        match head {
            SearchHead::Corrected(name) => { let words = self.words.clone(); CorrectedNote { name, typed: words.clone(), keep: Rc::new(move || page.keep_words(&words)) }.el() }
            SearchHead::Meant(names) => MeantNames { names, search: Rc::new(move |name| page.search(name)) }.el(),
        }
    }

    fn from_device(&self, results: &Results, asked: &SearchAsked, on_open: &Opened) -> Vec<El> {
        let (shown, found) = (results.shown(), asked.found.as_deref());
        let top = shown.as_ref().map(|shown| shown.top.clone()).unwrap_or_default();
        let (is_above, are_yours_first) = (found.is_some_and(|found| found.are_people_first), found.is_some_and(|found| found.are_yours_first));
        let people = || found.filter(|found| !found.people.is_empty()).map(|found| PeopleRow { people: found.people.clone(), on_open: on_open.clone() });
        let yours = || found.filter(|found| !found.yours.is_empty()).map(|found| YourTitles { titles: found.yours.clone(), on_open: on_open.clone() });
        els![
            if is_above { people() } else { None },
            if are_yours_first { yours() } else { None },
            (!top.is_empty()).then(|| TopResults { posters: top, on_open: on_open.clone() }),
            if are_yours_first { None } else { yours() },
            if is_above { None } else { people() },
        ]
    }

    fn from_addons(&self, cx: &mut Cx, results: &Rc<Results>, asked: &SearchAsked, lack: Option<LackView>, on_open: &Opened) -> Vec<El> {
        let Some(shown) = results.shown() else { return vec![] };
        let (is_dim, is_still) = (results.is_dim(), cx.reduces_motion());
        let rows = for_each(Results::groups(&shown), |group| group.r#type.clone(), |group| {
            SearchGroupRow { group, on_open: on_open.clone() }.el().opacity(if is_dim { 0.6 } else { 1.0 }).animation((!is_still).then(|| Animation::ease_out(0.2)), is_dim)
        });
        let try_again: Act = { let (results, asks) = (results.clone(), asked.asks.clone()); Rc::new(move || results.try_again(&asks, Core::shared())) };
        els![rows, lack.map(|lack| match lack {
            LackView::Missing => els![MissingNote { try_again }],
            LackView::Notice { lack, is_below_others, has_ideas } => {
                let instead = self.page.ideas.items();
                els![
                    SearchLackNote { lack, words: self.words.clone(), is_below_others, is_still_asking: shown.is_still_asking, has_failed: shown.has_failed, try_again },
                    // Something else, for when nothing is found.
                    (has_ideas && !instead.is_empty()).then(|| {
                        let size = cx.measures().poster();
                        home_section(tr!("You might like these"), strip(for_each(instead.iter(), |poster| poster.id.clone(), |poster| poster_card(poster, size).title_menu(poster)))).el().pad_top(20.0)
                    }),
                ]
            }
        })]
    }
}
