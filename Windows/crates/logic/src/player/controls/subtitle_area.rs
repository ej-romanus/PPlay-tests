//! Where subtitles may be while the screen is upright: in the black under the picture, above the player's dock.

use super::PlayerLayout;
use crate::player::SubtitleKind;
use crate::player::look::{SubtitleLook, SubtitlePlace, SubtitleSample};
use pplay_draw::geom::{Insets, Rect, Size, rect};

/// What the film is shown in, for the sums about its subtitles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubtitleArea {
    /// How wide the picture is for its height, or `None` while that isn't known.
    pub shape: Option<f64>,
    pub size: Size,
    /// What the home bar takes at the lower edge.
    pub below: f64,
    pub fills: bool,
}

impl SubtitleArea {
    pub fn new(shape: Option<f64>, size: Size, below: f64, fills: bool) -> SubtitleArea { SubtitleArea { shape, size, below, fills } }

    /// The picture's shape where the subtitles get the black below it to themselves.
    fn upright(&self) -> Option<f64> {
        let shape = self.shape.filter(|shape| *shape > 0.0 && !self.fills)?;
        (self.size.h > self.size.w && self.size.h > self.size.w / shape).then_some(shape)
    }

    /// Whether the subtitles get the black below the picture to themselves.
    pub fn is_upright(&self) -> bool { self.upright().is_some() }

    /// The part of the player's view that the film and its subtitles get. The subtitles stand at its lower edge. It has
    /// the same middle as the view, so the picture stays where it is.
    /// - `place`: the size and height that the viewer chose.
    /// - `has_second`: a second language needs room below the first.
    pub fn canvas(&self, place: &SubtitlePlace, has_second: bool) -> Rect {
        let size = self.size;
        let Some(shape) = self.upright() else { return size.rect() };
        let picture = size.w / shape;
        let black = (size.h - picture) / 2.0;
        // Subtitles are as large as the picture makes them: a line is 0.072 of its height. The margin that both players
        // keep below them is about 0.08. A second language takes its part of this whole area, which grows with the room.
        let room = |lines: f64| picture * if has_second { 0.3 + 0.11 * lines * place.scale } else { 0.09 + 0.09 * lines * place.scale };
        let free = black - PlayerLayout::new(size, Insets { bottom: self.below, ..Insets::default() }).dock_top() - 8.0;
        // Two languages need room for two lines of the first, or those would stand on the picture.
        let most = if free >= room(if has_second { 2.0 } else { 1.0 }) { free } else { black };
        let usual = room(4.0).min(most);
        let least = usual.min(room(2.0));
        let up = place.up as f64 / 100.0;
        let taken = if up > 0.0 { usual - (usual - least) * up } else { usual + (most - usual) * -up };
        let top = (black - taken).max(0.0).floor();
        rect(0.0, top, size.w, size.h - 2.0 * top)
    }

    /// Between which heights Apple's player keeps the lines, as parts of the view, or `None` where they stand as the film has them.
    /// Lines that don't fit in there get smaller.
    pub fn between(&self, place: &SubtitlePlace, has_second: bool) -> Option<(f64, f64)> {
        let size = self.size;
        if !(size.w > 0.0 && size.h > 0.0) { return None }
        if place.is_free() { return Some((0.0, 1.0)) }
        let is_upright = self.is_upright();
        if !is_upright && place.scale <= 1.5 { return None }
        let known = SubtitleArea { shape: Some(self.shape.unwrap_or(16.0 / 9.0)), ..*self };
        let foot = known.foot(place, has_second, true) / size.h;
        let picture = if is_upright { (size.h + size.w / self.shape.unwrap_or(1.0)) / 2.0 / size.h } else { 0.0 };
        Some((picture.min(foot), foot.max(0.05).min(1.0)))
    }

    /// The lower edge of the lines that nobody has put anywhere, from the top.
    /// - `is_lowest`: of whatever stands lowest, which is the second language if there is one.
    pub fn foot(&self, place: &SubtitlePlace, has_second: bool, is_lowest: bool) -> f64 {
        let area = self.canvas(place, has_second);
        area.max_y() - area.h * (100 - place.position(self.is_upright(), has_second && !is_lowest, 0)) as f64 / 100.0 - self.picture() * 28.0 / 720.0
    }

    /// How high the picture is.
    pub fn picture(&self) -> f64 {
        let high = self.size.w / self.shape.unwrap_or(16.0 / 9.0);
        if self.fills { self.size.h.max(high) } else { self.size.h.min(high) }
    }

    /// How high letters are at least on an upright screen, in points. About 44 of them fit beside each other on an iPhone, and the lines of
    /// most films have up to 42.
    pub const LEAST_LETTERS: f64 = 16.0;

    /// How much larger than the picture asks for they are drawn. A wide film is so low on an upright iPhone that they would be smaller than
    /// the words under the buttons.
    pub fn enlarges(&self) -> f64 {
        if !self.is_upright() { return 1.0 }
        (SubtitleArea::LEAST_LETTERS / SubtitleSample::letters(self.picture(), 1.0).max(1.0)).max(1.0)
    }

    /// The viewer's look as Apple's player gets it there. What they set stays as it is, and so do pictures and subtitles with a look of their own.
    pub fn drawn(&self, look: &SubtitleLook, kind: SubtitleKind, is_apple: bool) -> SubtitleLook {
        let mut look = look.clone();
        if is_apple && look.shapes(kind) { look.upright.scale *= self.enlarges() }
        look
    }

    /// How far lines stay above the black below the picture, in hundredths of the height, or 0 to leave them where they are. Between
    /// 8 and 18 hundredths two lines would lie half on the picture and half on the black, as with most series on an iPad. Where the
    /// black is higher, it has room for both.
    pub fn edge(&self, place: &SubtitlePlace) -> i64 {
        let Some(shape) = self.shape.filter(|shape| *shape > 0.0) else { return 0 };
        // Whoever moved them wants them there.
        if self.fills || place.up != 0 || self.size.h <= 0.0 || self.is_upright() { return 0 }
        let black = (1.0 - self.size.w / shape / self.size.h) / 2.0 * 100.0;
        // Both players leave a margin of 4 below them.
        if black > 7.0 && black < 8.0 + 10.0 * place.scale { black.ceil() as i64 - 2 } else { 0 }
    }

    /// How high the shade behind the controls is. In the black below an upright picture it would only dim the subtitles.
    pub fn shade(&self) -> f64 { self.upright().map_or(self.size.h, |shape| (self.size.w / shape).ceil()) }
}
