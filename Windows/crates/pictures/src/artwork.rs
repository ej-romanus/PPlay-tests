//! What a poster, a still or the picture behind a title needs to know before it is drawn.

use pplay_base::net::Url;
use pplay_draw::{Picture, Point, Size};
use pplay_logic::look::Theme;

use crate::cut::Cut;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ArtShape { Poster, Still, SmallStill, Card, Melting, #[default] Plain }

impl ArtShape {
    /// While a window changes its size, the last picture stays until the right one is there.
    pub fn keeps_the_last(self) -> bool { matches!(self, ArtShape::Plain | ArtShape::Card | ArtShape::Melting) }
}

impl Cut {
    /// What the store has to make for such a picture. It can be asked for before the picture is on screen.
    /// - `anchor`: the part that stays when the picture has another shape, from 0 to 1.
    pub fn artwork(size: Size, shape: ArtShape, scale: f64, anchor: Point, theme: &Theme) -> Cut {
        let cut = Cut::new(size, scale).with_anchor(anchor);
        match shape {
            ArtShape::Plain => cut,
            ArtShape::Poster => Cut { anchor, ..Cut::poster(size, scale, theme) },
            ArtShape::Still => Cut { corner: theme.still_corner, border: theme.picture_edge(scale), ..cut },
            ArtShape::SmallStill => Cut { corner: theme.small_corner, border: theme.picture_edge(scale), ..cut },
            ArtShape::Card => Cut { corner: theme.card_corner(), ..cut },
            ArtShape::Melting => Cut { corner: theme.card_corner(), melts: true, ..cut },
        }
    }

    /// Around a picture that is no poster, such as a channel's logo, when all of it is shown inside of a poster's shape.
    pub const ROOM: f64 = 10.0;

    /// For such a picture. Its name stands below it, unless the theme has names below every poster.
    pub fn inside_of_poster(size: Size, scale: f64, theme: &Theme) -> Cut {
        let words = if theme.names_posters { 0.0 } else { 26.0 };
        let room = Size { w: (size.w - 2.0 * Cut::ROOM).max(1.0), h: (size.h - 2.0 * Cut::ROOM - words).max(1.0) };
        // With corners, a logo that one can see through doesn't get a black ground.
        Cut::whole(room, scale).with_corner(4.0)
    }
}

/// What a view shows from the store's memory. The store lets go of pictures when it likes, also of those on screen, and the view would be
/// empty the next time it is drawn. Its renderer has the picture anyway, so keeping it here costs nothing, and draws nothing again.
#[derive(Default)]
pub struct ShownPicture { kept: Option<(Url, Cut, Picture)> }

impl ShownPicture {
    pub fn picture(&self, address: Option<&Url>, cut: &Cut) -> Option<Picture> {
        self.kept.as_ref().filter(|(known, made, _)| Some(known) == address && made == cut).map(|kept| kept.2.clone())
    }
    pub fn keep(&mut self, picture: Picture, address: &Url, cut: Cut) { self.kept = Some((address.clone(), cut, picture)) }
    pub fn forget(&mut self) { self.kept = None }
}
