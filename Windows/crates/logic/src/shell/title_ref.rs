//! A way to a film or series, and what the player says about one.

use crate::core::{KeptTitle, Poster, Url};
use serde::{Deserialize, Serialize};

/// A way to a film or series: enough to open its page, and to show something there before the rest has loaded.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TitleRef {
    pub r#type: String,
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Url>,
    /// The episode to show first, or the film's own id when it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<String>,
}

impl TitleRef {
    pub fn new(r#type: &str, id: &str, name: &str) -> TitleRef { TitleRef { r#type: r#type.into(), id: id.into(), name: name.into(), ..TitleRef::default() } }

    pub fn is_series(&self) -> bool { self.r#type == "series" }
    /// The episode, or the film itself.
    pub fn played_id(&self) -> &str { self.video.as_deref().unwrap_or(&self.id) }
    /// The poster is this title's.
    pub fn is(&self, poster: &Poster) -> bool { self.id == poster.id && self.r#type == poster.r#type }
}

impl From<&Poster> for TitleRef {
    fn from(poster: &Poster) -> TitleRef {
        TitleRef {
            r#type: poster.r#type.clone(),
            id: poster.id.clone(),
            name: poster.name.clone(),
            poster: poster.poster.clone(),
            background: poster.background.clone(),
            video: None,
        }
    }
}

impl From<&KeptTitle> for TitleRef {
    fn from(kept: &KeptTitle) -> TitleRef {
        TitleRef {
            r#type: kept.r#type.clone(),
            id: kept.id.clone(),
            name: kept.name.clone(),
            poster: kept.poster.clone(),
            background: None,
            video: kept.video.clone(),
        }
    }
}

impl From<&KeptTitle> for Poster {
    fn from(kept: &KeptTitle) -> Poster {
        Poster {
            id: kept.id.clone(),
            r#type: kept.r#type.clone(),
            name: kept.name.clone(),
            poster: kept.poster.clone(),
            shape: kept.shape,
            ..Poster::default()
        }
    }
}

/// What the player says about the film it shows.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FilmAbout {
    pub title: String,
    /// Under the title, such as "S1 E2, Night Shift".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Wide artwork, for while there is no picture yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub art: Option<Url>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster: Option<Url>,
    /// The title's own lettering.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<Url>,
    /// What plays and where from, such as "4K Dolby Vision from Home Cloud".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}
