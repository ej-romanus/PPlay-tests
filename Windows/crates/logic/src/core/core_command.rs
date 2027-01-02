//! What the app can ask the core for. Libraries/Core/src/command.rs explains each one.

use super::{PosterShape, Url};
use crate::shell::TitleRef;

/// The core's own commands. Those without anything in them are written as `CoreCommand::Refresh {}`.
pub use pplay_core::Command as CoreCommand;
pub use pplay_core::{Described, Listed};

/// What a list says of a title, for the core to remember it by.
pub fn listed(title: &TitleRef, shape: PosterShape) -> Listed {
    Listed {
        r#type: title.r#type.clone(),
        id: title.id.clone(),
        name: title.name.clone(),
        poster: title.poster.as_ref().map(Url::to_string),
        shape: shape.into(),
    }
}

/// A title to say more about.
pub fn described(r#type: &str, id: &str, video: Option<&str>) -> Described {
    Described { r#type: r#type.to_owned(), id: id.to_owned(), video: video.map(str::to_owned) }
}
