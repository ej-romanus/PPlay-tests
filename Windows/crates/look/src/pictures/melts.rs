//! Artwork that goes over into the page below it.

use pplay_pictures::Melt;
use pplay_ui::{Color, El, color, els, fill, zstack};

/// What a picture that melts shows of itself, for what isn't a finished picture yet, or is drawn because there is none.
#[track_caller]
pub fn melt_shade() -> El { let (down, across) = Melt::shade(); fill(down).mask(fill(across)) }

pub trait Melts {
    /// Goes over between a whole picture and one that melts, for a picture that is on its way to where the page has a melted one.
    fn melts(self, is_melted: bool, is_wanted: bool) -> El;
}

impl Melts for El {
    #[track_caller]
    fn melts(self, is_melted: bool, is_wanted: bool) -> El {
        if !is_wanted { return self }
        self.mask(zstack(els![melt_shade(), color(Color::BLACK).opacity(if is_melted { 0.0 } else { 1.0 })]))
    }
}
