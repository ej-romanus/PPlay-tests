//! What the answer to a question says beside its titles.

use super::{Answer, Lack};
use crate::core::Poster;
use crate::home::HomeWords;
use crate::lists::Rater;
use crate::title::{Rating, RatingSite};
use pplay_base::{tr, tr_known};

/// The answer to a question: the first one large, and the others beside each other with their numbers.
pub struct AskedRows;

/// Why somebody else was asked. With a button that opens Ratings in the settings, or only as a remark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LackSaid { pub text: String, pub button: Option<String> }

impl AskedRows {
    pub fn lack(lack: Lack) -> LackSaid {
        match lack {
            Lack::Key(rater) => LackSaid { text: tr!("%@’s ratings come with a free key from MDBList.", rater.name()), button: Some(tr!("Add a key")) },
            Lack::Refused => LackSaid { text: tr!("MDBList doesn’t accept your key"), button: Some(tr!("Open Ratings")) },
            Lack::UsedUp => LackSaid { text: tr!("MDBList has no more answers for today"), button: None },
        }
    }

    /// The line above the rows is there: the choice of a site, or why it goes by somebody else.
    pub fn has_head(question: &super::Question, answer: Option<&Answer>) -> bool {
        question.order == super::QuestionOrder::Rating || answer.is_some_and(|answer| answer.lack.is_some())
    }

    /// Of the first one: "2008 · Drama · Crime".
    pub fn facts(poster: &Poster) -> Option<String> {
        let year = poster.release.as_deref().and_then(HomeWords::year).map(str::to_owned);
        let facts: Vec<String> = year.into_iter().chain(poster.genres.iter().take(2).map(|genre| tr_known(genre))).collect();
        (!facts.is_empty()).then(|| facts.join(" · "))
    }

    /// The site's own mark beside "97%". The others have their name there.
    pub fn mark(rater: Option<Rater>, value: &str) -> Option<&'static str> {
        let site = match rater? {
            Rater::Metacritic => RatingSite::Metacritic,
            Rater::Tomatoes => RatingSite::RottenTomatoes,
            Rater::Letterboxd => RatingSite::Letterboxd,
            _ => return None,
        };
        Rating { site, value: value.to_owned() }.mark()
    }
}
