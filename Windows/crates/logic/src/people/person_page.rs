//! Someone's picture, who they are, and everything they played in or made.

use super::{Person, WorkRows, Works};
use pplay_base::dates::Date;
use pplay_base::{Signal, tr};

/// What a person's page knows.
pub struct PersonPage {
    /// `None` until they are there.
    pub rows: Signal<Option<WorkRows>>,
    pub has_answer: Signal<bool>,
    /// Goes up with each "Try again".
    pub attempt: Signal<i64>,
}

impl Default for PersonPage { fn default() -> PersonPage { PersonPage { rows: Signal::default(), has_answer: Signal::new(true), attempt: Signal::default() } } }

impl PersonPage {
    /// Asked for again whenever the connection comes or goes, and with each attempt.
    pub async fn look(&self, works: &Works, person: &Person) {
        if self.rows.peek_with(Option::is_some) { return }
        let found = works.of(&person.id).await;
        self.has_answer.set(found.is_some());
        self.rows.set(found.map(|works| WorkRows::new(&works, &Date::now().iso_day())));
    }

    /// Shows the blanks again meanwhile.
    pub fn try_again(&self) {
        self.has_answer.set(true);
        self.attempt.update(|attempt| *attempt += 1);
    }

    /// What the notice says where there are no rows.
    pub fn problem(has_answer: bool, is_offline: bool) -> String {
        if has_answer { tr!("Nothing is listed here yet") } else if is_offline { tr!("You’re offline") } else { tr!("This page didn’t load") }
    }

    /// Who they are, as a sentence of its own begins.
    pub fn about(person: &Person) -> Option<String> {
        person.about.as_ref().map(|about| {
            let mut letters = about.chars();
            letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
        })
    }
}
