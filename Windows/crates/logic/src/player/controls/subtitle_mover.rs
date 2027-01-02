//! The subtitles are moved with a finger, sized with two or by a corner, and made wider or narrower by a side, on a line that stands
//! where they will. The buttons do the same. In Apple's player they go anywhere on the screen, and in mpv as far as that can.

use super::{PlayerLayout, SubtitleArea};
use crate::player::SubtitleKind;
use crate::player::look::{SubtitleLook, SubtitlePlace, SubtitleSample, SubtitleSpot, SubtitleSpread};
use pplay_base::tr;
use pplay_draw::geom::{Insets, Point, Size, point};

/// What the line stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoverScene {
    pub layout: PlayerLayout,
    /// How wide the picture is for its height, and whether it fills the screen.
    pub shape: f64,
    pub fills: bool,
    /// Of the subtitles that are on, or plain ones.
    pub kind: SubtitleKind,
    /// In Apple's player.
    pub goes_anywhere: bool,
    pub has_second: bool,
    pub is_anime: bool,
}

/// What a finger and the buttons make of it. The film's player hears of it at the end, which is whenever a function here returns a look.
///
/// `look` is always the one that the player has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubtitleMover {
    /// While a finger moves it.
    moving: Option<SubtitleLook>,
    /// Where the line was, and how large, when a finger began.
    started_at: Option<f64>,
    started_aside: Option<i64>,
    started_with: Option<SubtitlePlace>,
    /// Where the middle of the line is wanted while a finger moves it, and where it was when that began.
    wanted: Option<Point>,
    began: Option<Point>,
    /// The sides of the box when a finger began to pull at one, and how the room above and below was shared out.
    sides: Option<((f64, f64), f64)>,
    /// What the line takes at the moment, and where its middle is.
    fit: Option<SubtitleSpread>,
    middle: Point,
}

impl MoverScene {
    fn area(&self) -> SubtitleArea { SubtitleArea::new(Some(self.shape), self.layout.size, self.layout.safe.bottom, self.fills) }
    pub fn is_upright(&self) -> bool { self.area().is_upright() }
    pub fn picture(&self) -> f64 { self.area().picture() }
    /// As the film's own lines are drawn.
    pub fn drawn(&self, look: &SubtitleLook) -> SubtitleLook { self.area().drawn(look, self.kind, self.goes_anywhere) }
    /// How wide the whole picture is on the screen, which is what the players count from.
    pub fn width(&self) -> f64 { self.layout.size.w.min(self.layout.size.h * self.shape).max(1.0) }
    /// Pictures stay in the middle, because mpv can't move those to the side.
    pub fn goes_aside(&self) -> bool { self.goes_anywhere || !self.is_upright() && self.kind != SubtitleKind::Pictures }
    /// Pictures come as they are, so their lines can't be put together.
    pub fn widens(&self) -> bool { self.goes_anywhere && self.kind != SubtitleKind::Pictures }

    /// The lower edge of the line, from the top.
    pub fn bottom(&self, look: &SubtitleLook) -> f64 { self.area().foot(self.drawn(look).place(self.is_upright()), self.has_second, false) }

    /// In mpv: how large the letters are, how wide the line may be, and how far its middle is beside that of the screen.
    pub fn line(&self, look: &SubtitleLook) -> (f64, f64, f64) {
        let (aside, width) = (if self.goes_aside() { look.sideways.aside(false) } else { 0.0 }, self.width());
        let letters = SubtitleSample::letters(self.picture(), look.place(self.is_upright()).scale.min(SubtitleLook::LARGEST_IN_MPV));
        let most = if aside == 0.0 { self.layout.size.w } else { width * (1.0 - 2.0 * aside.abs()) };
        (letters, (most - 24.0).max(60.0), aside * width)
    }

    /// Which height puts it there. Only a few hundred sums, and right for both ways to hold the device.
    fn nearest(&self, wanted: f64, look: &SubtitleLook) -> i64 {
        let (area, is_upright) = (self.area(), self.is_upright());
        let (mut best, mut least) = (0, f64::INFINITY);
        let mut place = *self.drawn(look).place(is_upright);
        for up in SubtitleLook::HEIGHTS {
            place.up = up;
            let off = (area.foot(&place, self.has_second, false) - wanted).abs();
            // The usual place is easy to find again.
            let is_usual = up == 0 && off < 6.0;
            if off < least || is_usual { (best, least) = (up, if is_usual { -1.0 } else { off }) }
        }
        best
    }

    // Words

    pub fn heading(&self) -> String { if self.widens() { tr!("Drag to move, pull a corner to resize or a side to widen") } else { tr!("Drag to move, pull a corner to resize") } }
    /// Below it.
    pub fn about(&self, look: &SubtitleLook) -> String {
        if let Some(words) = self.kind.words(look) { return words }
        if self.is_upright() { tr!("For high windows, below the film.") } else if self.is_anime { tr!("For all anime.") } else { tr!("For every film.") }
    }
    /// For a screen reader.
    pub fn spoken(&self, look: &SubtitleLook) -> String {
        let place = look.place(self.is_upright());
        let words = tr!("Size %@, height %@", place.size_words(), place.height_words());
        let side = if self.goes_anywhere { place.side_words() } else { look.sideways.side_words() };
        if self.goes_aside() { format!("{words}, {side}") } else { words }
    }

    /// Around the panel with the buttons.
    pub fn insets(&self) -> Insets {
        let layout = &self.layout;
        Insets { top: layout.top(), leading: layout.side(), bottom: (layout.safe.bottom + 6.0).max(20.0), trailing: layout.side() }
    }
}

impl SubtitleMover {
    /// So far from its corners a finger takes them, too.
    pub const GRIP: f64 = 44.0;
    /// The widest that the panel with the buttons is.
    pub const WIDEST: f64 = 720.0;

    /// The look as it is shown now.
    pub fn now<'a>(&'a self, look: &'a SubtitleLook) -> &'a SubtitleLook { self.moving.as_ref().unwrap_or(look) }
    /// Whether a finger changes it at the moment. The whole screen is for the line then, and the buttons are away.
    pub fn is_held(&self) -> bool { self.wanted.is_some() || self.sides.is_some() }
    /// Call it with what `SubtitleBlock` says, whenever that changes.
    pub fn tell(&mut self, fit: SubtitleSpread, middle: Point) { (self.fit, self.middle) = (Some(fit), middle) }

    /// The line is low on the screen, so the buttons stand at its top.
    pub fn is_low(&self, look: &SubtitleLook, scene: &MoverScene) -> bool {
        let y = if scene.goes_anywhere { self.began.unwrap_or(self.middle).y } else { scene.bottom(self.now(look)) };
        y > scene.layout.size.h * 0.5
    }

    /// Where `SubtitleBlock` stands in Apple's player, and how wide it may be.
    pub fn spot(&self, look: &SubtitleLook, scene: &MoverScene) -> (SubtitleSpot, Option<f64>) {
        let (look, is_upright) = (self.now(look), scene.is_upright());
        let place = look.place(is_upright);
        let spot = match (self.wanted, place.x, place.y) {
            (Some(wanted), ..) => SubtitleSpot::Middle(wanted),
            (None, Some(x), Some(y)) => SubtitleSpot::Share { x, y },
            _ => SubtitleSpot::Foot { x: scene.layout.size.w / 2.0 + place.aside(is_upright) * scene.width(), y: scene.bottom(look) },
        };
        (spot, place.wide.filter(|_| scene.widens()))
    }

    fn change(&mut self, look: &SubtitleLook, change: impl FnOnce(&mut SubtitleLook)) { change(self.moving.get_or_insert_with(|| look.clone())) }
    fn keep(&mut self) -> Option<SubtitleLook> { self.moving.take() }

    // Fingers

    /// A finger on the line or beside it, so far from where it came down.
    pub fn drags(&mut self, way: Point, look: &SubtitleLook, scene: &MoverScene) {
        let size = scene.layout.size;
        if scene.goes_anywhere {
            let from = *self.began.get_or_insert(self.middle);
            self.wanted = Some(point((from.x + way.x).clamp(0.0, size.w), (from.y + way.y).clamp(0.0, size.h)));
            return;
        }
        let is_upright = scene.is_upright();
        self.change(look, |look| look.change(is_upright, SubtitlePlace::leave));
        let start = *self.started_at.get_or_insert_with(|| scene.bottom(self.moving.as_ref().unwrap_or(look)));
        let up = scene.nearest(start + way.y, self.now(look));
        self.change(look, |look| look.change(is_upright, |place| place.up = up));
        if !scene.goes_aside() { return }
        let side = self.now(look).sideways.side;
        let (from, most) = (*self.started_aside.get_or_insert(side), SubtitlePlace::FARTHEST * scene.width());
        let aside = from as f64 / 100.0 * most + way.x;
        // The middle is easy to find again.
        self.change(look, |look| look.change(false, |place| place.side = if aside.abs() < 14.0 { 0 } else { (aside / most * 100.0).round() as i64 }));
    }

    /// Two fingers.
    /// - `times`: how much farther apart they are than when they came down.
    pub fn pinches(&mut self, times: f64, look: &SubtitleLook, scene: &MoverScene) {
        let is_upright = scene.is_upright();
        let start = *self.started_with.get_or_insert(*self.moving.as_ref().unwrap_or(look).place(is_upright));
        self.change(look, |look| look.change(is_upright, |place| place.resize(start.scale * times, &start)));
        if scene.goes_anywhere && self.wanted.is_none() { (self.began, self.wanted) = (Some(self.middle), Some(self.middle)) }
    }

    /// A corner. The line grows around its middle, as fast as the finger leaves that.
    /// - `start`, `now`: where the finger came down and where it is, on the screen.
    pub fn pulls(&mut self, start: Point, now: Point, look: &SubtitleLook, scene: &MoverScene) {
        let is_upright = scene.is_upright();
        let place = *self.started_with.get_or_insert(*self.moving.as_ref().unwrap_or(look).place(is_upright));
        let from = *self.began.get_or_insert(self.middle);
        self.wanted = Some(from);
        self.change(look, |look| look.change(is_upright, |own| own.resize(place.scale * now.distance(from) / start.distance(from).max(20.0), &place)));
    }

    /// A side. The letters keep their size, and the other side stays where it is.
    /// - `by`: how far to the right the finger has gone.
    pub fn stretches(&mut self, by: f64, is_right: bool, look: &SubtitleLook, scene: &MoverScene) {
        let (screen, is_upright) = (scene.layout.size, scene.is_upright());
        let Some(fit) = &self.fit else { return };
        let (from, y) = *self.sides.get_or_insert_with(|| {
            let half = fit.box_at(self.middle, screen).w / 2.0;
            let place = self.moving.as_ref().unwrap_or(look).place(is_upright);
            ((self.middle.x - half, self.middle.x + half), place.y.unwrap_or_else(|| fit.share(self.middle, screen).1))
        });
        let ((middle, wide), all) = (fit.stretched(from, by, is_right, screen), screen.w.max(1.0));
        self.change(look, |look| look.change(is_upright, |place| {
            place.put(middle / all, y, is_upright);
            place.wide = Some(wide / all);
        }));
    }

    /// No finger is there any more, also when the system took it away. Leaves the line where it is.
    pub fn ends(&mut self, look: &SubtitleLook, scene: &MoverScene) -> Option<SubtitleLook> {
        if scene.goes_anywhere && let (Some(fit), Some(wanted)) = (&self.fit, self.wanted) {
            // Pressed against a side, it stays pressed as much as it was, so its width counts from the finger.
            let (screen, is_upright) = (scene.layout.size, scene.is_upright());
            let y = fit.share(fit.middle_near(wanted, screen), screen).1;
            self.change(look, |look| look.change(is_upright, |place| place.put(wanted.x / screen.w.max(1.0), y, is_upright)));
        }
        (self.wanted, self.began, self.sides, self.started_at, self.started_aside, self.started_with) = (None, None, None, None, None, None);
        self.keep()
    }

    // Buttons

    /// In Apple's player, where they first have to stand somewhere.
    fn freely(&mut self, look: &SubtitleLook, scene: &MoverScene, change: impl FnOnce(&mut SubtitlePlace)) -> Option<SubtitleLook> {
        let (screen, is_upright): (Size, bool) = (scene.layout.size, scene.is_upright());
        let share = self.fit.as_ref().map(|fit| fit.share(self.middle, screen));
        self.change(look, |look| look.change(is_upright, |place| {
            if let (false, Some((x, y))) = (place.is_free(), share) { place.put(x, y, is_upright) }
            change(place);
        }));
        self.keep()
    }

    /// One press each, and 1 for more or -1 for less.
    pub fn grows(&mut self, step: f64, look: &SubtitleLook, scene: &MoverScene) -> Option<SubtitleLook> {
        self.change(look, |look| look.change(scene.is_upright(), |place| place.grow(step)));
        self.keep()
    }
    /// Higher, by two hundredths of the screen.
    pub fn rises(&mut self, step: f64, look: &SubtitleLook, scene: &MoverScene) -> Option<SubtitleLook> {
        let is_upright = scene.is_upright();
        if scene.goes_anywhere { return self.freely(look, scene, |place| place.step(0.0, -2.0 * step, is_upright)) }
        self.change(look, |look| look.change(is_upright, |place| { place.leave(); place.up += step as i64 * 5 }));
        self.keep()
    }
    /// To the right.
    pub fn goes_right(&mut self, step: f64, look: &SubtitleLook, scene: &MoverScene) -> Option<SubtitleLook> {
        let is_upright = scene.is_upright();
        if scene.goes_anywhere { return self.freely(look, scene, |place| place.step(2.0 * step, 0.0, is_upright)) }
        self.change(look, |look| look.change(false, |place| { place.leave(); place.side += step as i64 * 5 }));
        self.keep()
    }
    pub fn widens(&mut self, step: f64, look: &SubtitleLook, scene: &MoverScene) -> Option<SubtitleLook> {
        let is_upright = scene.is_upright();
        self.freely(look, scene, |place| place.widen(step, is_upright))
    }
    /// The size and the place as they were at first. The button is only there where that changes something.
    pub fn resets(&mut self, look: &SubtitleLook, scene: &MoverScene) -> Option<SubtitleLook> {
        self.change(look, |look| look.change(scene.is_upright(), |place| *place = SubtitlePlace::default()));
        self.keep()
    }
    pub fn can_reset(&self, look: &SubtitleLook, scene: &MoverScene) -> bool { *self.now(look).place(scene.is_upright()) != SubtitlePlace::default() }
}
