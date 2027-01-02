//! What the viewer thought of titles.

use super::Unwanted;
use crate::core::{Poster, Url, lenient};
use crate::title::{AlikeGenres, AlikeTitle};
use pplay_base::tidy::Saved;
use pplay_base::{Settings, Signal, kept_enum, shared};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

kept_enum!(pub enum Thumb { Not = "not", Like = "like", Love = "love" });

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Liked {
    pub id: String,
    pub r#type: String,
    pub name: String,
    #[serde(default, deserialize_with = "lenient::one", skip_serializing_if = "Option::is_none")]
    pub poster: Option<Url>,
    pub genres: Vec<String>,
    pub thumb: Thumb,
}

impl Liked {
    pub fn alike(&self) -> AlikeTitle {
        AlikeTitle {
            id: self.id.clone(),
            r#type: self.r#type.clone(),
            name: self.name.clone(),
            poster: self.poster.clone(),
            genres: AlikeGenres::usual(&self.genres),
            ..AlikeTitle::default()
        }
    }
}

/// What the viewer thought of titles. What they like brings similar ones to Home. Saved on this device.
///
/// "Not for me" is in `Unwanted`, which knows it from the menus too, so a title is only ever in one of the two.
pub struct Opinions {
    /// The newest first.
    liked: Signal<Arc<Vec<Liked>>>,
    unwanted: &'static Unwanted,
}

shared!(Opinions);

impl Opinions {
    pub const KEY: &'static str = "Opinions";
    pub const MOST: usize = 500;

    fn new() -> Opinions { Opinions::with(Unwanted::shared()) }

    pub fn with(unwanted: &'static Unwanted) -> Opinions {
        let example = Liked { id: String::new(), r#type: "movie".into(), name: String::new(), poster: None, genres: vec![String::new()], thumb: Thumb::Like };
        Opinions { liked: Signal::new(Arc::new(Saved::list(Settings::data(Opinions::KEY).as_deref(), &example, &["id"]).0)), unwanted }
    }

    pub fn liked(&self) -> Arc<Vec<Liked>> { self.liked.get() }

    pub fn of(&self, id: &str) -> Option<Thumb> {
        if self.unwanted.has(id) { return Some(Thumb::Not) }
        self.liked.with(|liked| liked.iter().find(|one| one.id == id).map(|one| one.thumb))
    }

    /// - `thumb`: `None` takes back what was said.
    pub fn say(&self, thumb: Option<Thumb>, title: &Poster) {
        if thumb == Some(Thumb::Not) {
            self.unwanted.add(title)
        } else if self.unwanted.ids.peek_with(|ids| ids.contains(&title.id)) {
            self.unwanted.remove(&title.id)
        }
        let before = self.liked.peek();
        let new = thumb.filter(|thumb| *thumb != Thumb::Not).map(|thumb| Liked {
            id: title.id.clone(), r#type: title.r#type.clone(), name: title.name.clone(), poster: title.poster.clone(), genres: title.genres.clone(), thumb,
        });
        let next: Vec<Liked> = new.into_iter().chain(before.iter().filter(|one| one.id != title.id).cloned()).take(Opinions::MOST).collect();
        if next == *before { return }
        if next.is_empty() { Settings::remove(Opinions::KEY) } else { Settings::set_json(Opinions::KEY, &next) }
        self.liked.put(Arc::new(next));
    }

    /// The newest ones. Home asks each time it is drawn, and doesn't use more.
    pub fn titles(&self, thumb: Thumb) -> Vec<AlikeTitle> {
        self.liked.with(|liked| liked.iter().filter(|one| one.thumb == thumb).take(60).map(Liked::alike).collect())
    }
}
