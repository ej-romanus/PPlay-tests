//! Finds the answer to a question in the search field.

use super::{Answer, Answers, Entry, FactTable, Question, QuestionOrder};
use crate::core::TypeName;
use crate::lists::Rater;
use pplay_base::{Calendar, Date, Signal, blocking, dates, sleep, tr, tr_known};
use std::cell::RefCell;
use std::time::Duration;

/// Finds the answer to a question in the search field, and keeps it until something else is asked.
pub struct Asking {
    /// Of the words in the field, or `None` when they aren't a question or nobody knows the answer.
    pub question: Signal<Option<Question>>,
    /// It stays while the next one is looked up.
    pub answer: Signal<Option<Answer>>,
    pub is_looking: Signal<bool>,
    pub has_key: Signal<bool>,
    done: RefCell<Option<Wish>>,
    answers: Answers,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub words: String,
    /// Another site than the one in the question.
    pub rater: Option<Rater>,
    /// Whoever comes back from Settings may have a key by now.
    pub is_here: bool,
}

impl Default for Asking { fn default() -> Asking { Asking::new(Answers::default()) } }

impl Asking {
    pub fn new(answers: Answers) -> Asking {
        Asking { question: Signal::new(None), answer: Signal::new(None), is_looking: Signal::new(false), has_key: Signal::new(false), done: RefCell::new(None), answers }
    }

    /// These sites can be asked now.
    pub fn raters(&self) -> Vec<Rater> {
        let mut all = if self.has_key.get() { Rater::ALL.to_vec() } else { vec![Rater::Imdb, Rater::Metacritic] };
        if let Some(own) = self.question.with(|question| question.as_ref()?.rater) && !all.contains(&own) { all.push(own) }
        all
    }

    /// Dropping it stops the search. What was there stays then.
    /// - `pause`: the viewer may still be typing.
    pub async fn look(&self, wish: Wish, pause: Option<Duration>) {
        if !wish.is_here { return }
        let year = Calendar::viewers().year(Date::now());
        // The first time it reads the lists of the viewer's languages, which takes a while.
        let words = wish.words.clone();
        let Some(mut next) = blocking(move || Question::new(&words, year)).await else {
            self.question.set(None);
            self.answer.set(None);
            self.is_looking.set(false);
            self.done.replace(None);
            return;
        };
        if wish.rater.is_some() { next.rater = wish.rater }
        let key = self.answers.base.has_key().await;
        if self.done.borrow().as_ref() == Some(&wish) && key == self.has_key.peek() && self.question.peek_with(Option::is_some) { return }
        if self.question.peek_with(|question| question.as_ref() != Some(&next)) && self.answer.peek_with(|answer| answer.as_ref().is_some_and(|answer| !is_almost(&answer.question, &next))) {
            self.answer.set(None);
        }
        self.question.set(Some(next.clone()));
        self.has_key.set(key);
        self.is_looking.set(true);
        if let Some(pause) = pause { sleep(pause).await }
        let found = self.answers.answer(next, &Date::now().iso_day()).await;
        if found.is_none() { self.question.set(None) }
        self.answer.set(found);
        self.is_looking.set(false);
        self.done.replace(Some(wish));
    }
}

/// Only whose rating it goes by is another one.
fn is_almost(one: &Question, other: &Question) -> bool {
    (one.order, one.is_highest, one.count) == (other.order, other.is_highest, other.count) && one.name == other.name && one.findings == other.findings
}

/// What stands above an answer.
pub struct AnswerWords;

impl AnswerWords {
    pub fn heading(question: &Question, rater: Option<Rater>) -> String {
        match (question.order, question.is_highest) {
            (QuestionOrder::Rating, is_highest) => {
                let site = rater.or(question.rater).unwrap_or(Rater::Imdb).name();
                if is_highest { tr!("Highest on %@", site) } else { tr!("Lowest on %@", site) }
            }
            (QuestionOrder::Length, true) => tr!("Longest"),
            (QuestionOrder::Length, false) => tr!("Shortest"),
            (QuestionOrder::Day, true) => tr!("Newest first"),
            (QuestionOrder::Day, false) => tr!("Oldest first"),
            (QuestionOrder::Oscars, _) => tr!("Most Oscars"),
            (QuestionOrder::BestPicture, _) => tr!("Oscar for Best Picture"),
            (QuestionOrder::Emmys, _) => tr!("Most Emmys"),
            (QuestionOrder::Money, _) => tr!("Highest grossing"),
            (QuestionOrder::Fame, _) => tr!("Most popular"),
        }
    }

    /// "Films · Thriller · South Korea · 1990–1999"
    pub fn about(question: &Question, r#type: &str, person: Option<&str>) -> String {
        let findings = &question.findings;
        let mut all = vec![TypeName::of(r#type)];
        all.extend(person.map(str::to_owned));
        all.extend(findings.genres.iter().map(|genre| tr_known(genre)));
        all.extend(FactTable::codes(&findings.countries).into_iter().take(2).filter_map(dates::region_name).map(str::to_owned));
        all.extend(findings.years.as_ref().map(|years| if years.start() == years.end() { years.start().to_string() } else { format!("{}–{}", years.start(), years.end()) }));
        all.join(" · ")
    }

    pub fn spoken(number: usize, entry: &Entry, rater: Option<Rater>) -> String {
        let value = entry.value.as_ref().map(|value| match rater { Some(rater) => format!("{} {value}", rater.name()), None => value.clone() });
        [Some(tr!("Number %@, %@", number, entry.poster.name)), entry.poster.release.clone(), value].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}
