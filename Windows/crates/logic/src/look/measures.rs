//! The sizes a page is laid out with.

use pplay_base::{kept_enum, tr_str};
use pplay_draw::{Insets, Rect, Size, Unit, rect, size, unit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasuresKind {
    /// Everything in one column.
    Phone,
    /// Larger pictures.
    Upright,
    /// Room for things beside each other.
    Wide,
}

/// The sizes a page is laid out with. They follow from the window, not from the device, because the app can be given any window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measures {
    /// The whole window, with what is under its own buttons.
    pub window: Size,
    pub safe: Insets,
    /// How far `safe` was moved down, so that the page begins below the window's own buttons.
    buttons: f64,
    /// How large the viewer wants posters, 1 being the usual size.
    pub poster_scale: f64,
    /// Not over a film, whose controls have sizes of their own.
    pub grows: bool,
}

impl Default for Measures { fn default() -> Measures { Measures::new(size(390.0, 844.0), Insets::default()) } }

impl Measures {
    pub fn new(window: Size, safe: Insets) -> Measures { Measures { window, safe, buttons: 0.0, poster_scale: 1.0, grows: true } }

    pub fn with(self, size: PosterSize) -> Measures { Measures { poster_scale: size.scale(), ..self } }

    /// - `grows`: see the field of this name.
    pub fn growing(self, grows: bool) -> Measures { Measures { grows, ..self } }

    pub fn buttons(&self) -> f64 { self.buttons }

    /// A window can have buttons of its own in a corner, `corner` large from the window's edge. The bar at the top has room beside them.
    /// A narrow window has not, so there everything begins below them.
    pub fn make_room(&mut self, corner: Size) {
        if self.has_top_bar() || corner.w <= 0.0 || corner.h <= self.safe.top { return }
        self.buttons = corner.h - self.safe.top;
        self.safe.top = corner.h;
    }

    /// The bar at the top, below the window's own.
    pub const TOP_BAR: f64 = 54.0;
    /// How far its soft lower edge lies over the page.
    pub const TOP_BAR_EDGE: f64 = 12.0;
    /// The bar at the bottom, above the screen's edge.
    pub const BAR: f64 = 54.0;

    pub fn kind(&self) -> MeasuresKind {
        let Size { w, h } = self.window;
        if w < 700.0 { MeasuresKind::Phone } else if w >= 1000.0 && w > h { MeasuresKind::Wide } else { MeasuresKind::Upright }
    }

    /// The places stand at the top where there is room for them. A narrow window has them at the bottom.
    pub fn has_top_bar(&self) -> bool { self.window.w >= 700.0 && self.window.h >= 480.0 }

    /// How much larger pictures are in a window that is far larger than a tablet or a small laptop. Otherwise a large display would show more and
    /// more of the same small posters. In steps, so that a window that is being pulled larger isn't laid out anew for every point.
    pub fn growth(&self) -> f64 {
        if !self.grows || !self.has_top_bar() { return 1.0 }
        (((self.window.w / 1400.0).min(self.window.h / 790.0) * 20.0).floor() / 20.0).clamp(1.0, 1.6)
    }
    /// The same for words and icons. They are read from further away, but not from as far as the window is larger.
    pub fn letters(&self) -> f64 { 1.0 + (self.growth() - 1.0) / 2.0 }

    fn below_bar(&self) -> f64 { self.safe.top + Measures::TOP_BAR }

    /// The page's own size. It begins below the bar at the top, and otherwise goes up to the window's edge.
    pub fn page(&self) -> f64 { self.window.w }
    pub fn page_height(&self) -> f64 { self.window.h - if self.has_top_bar() { self.below_bar() } else { 0.0 } }
    /// The widest that posters beside each other get.
    pub fn grid(&self) -> f64 { self.page().min(if self.has_top_bar() { 1500.0 * self.growth() } else { 960.0 }) }

    /// From the edge to the text.
    pub fn margin(&self) -> f64 {
        match self.kind() {
            MeasuresKind::Wide => 34.0,
            MeasuresKind::Phone => self.safe.leading.max(self.safe.trailing).max(20.0),
            MeasuresKind::Upright => self.safe.leading.max(self.safe.trailing).max(34.0),
        }
    }
    /// Between the margins.
    pub fn column(&self) -> f64 { self.page() - 2.0 * self.margin() }

    /// Artwork is wide and the text stands beside its subject, or else it is tall and the text stands below.
    pub fn has_wide_hero(&self) -> bool { self.kind() == MeasuresKind::Wide || self.window.w > self.window.h }
    /// Home's is a card everywhere. In a narrow upright window it is a tall one, with the words in its middle.
    pub fn home_hero(&self) -> f64 {
        if self.has_top_bar() { return self.card(600.0, 2.17, 440.0 * self.letters(), 260.0) }
        let high = self.window.h;
        if self.has_wide_hero() { (high * 0.68).max(250.0) } else { (self.home_card() * 1.32).min(high * 0.6).min(600.0) }
    }
    /// With a row of stills below it, whose names and how much is left are in sight on a page that was just opened.
    /// - `above_row`: there is one.
    pub fn home_hero_above(&self, above_row: bool) -> f64 {
        if !above_row || !self.has_top_bar() || !self.has_wide_hero() { return self.home_hero() }
        // The gap above the row, its name and the gap below that, the still, its line, and two lines of words.
        let row = self.row_head() * self.letters() + 16.0 + self.still().h + (17.0 + 42.0) * self.letters();
        self.home_hero().min((self.page_height() - self.top() - 26.0 - row).max(420.0))
    }
    /// How high Home's picture can be for a card of this height below it to be seen, clear of the bar.
    /// - `head`: what stands above the picture where there is no bar at the top.
    pub fn home_room(&self, card: f64, head: f64) -> f64 {
        let has_bar = self.has_top_bar();
        let top = if has_bar { self.below_bar() + self.top() } else { head };
        let bottom = if has_bar { self.safe.bottom + 24.0 } else { Measures::BAR + self.bar_below() + 16.0 };
        self.window.h - top - if has_bar { 26.0 } else { 22.0 } - card - bottom
    }
    pub fn home_card(&self) -> f64 { self.column() }
    /// From the card's edge to its words.
    pub fn home_inset(&self) -> f64 { if self.has_top_bar() { 30.0 } else if self.is_home_card_tall() { 14.0 } else { 20.0 } }
    /// Its words stand in its middle.
    pub fn is_home_card_tall(&self) -> bool { !self.has_top_bar() && !self.has_wide_hero() }
    /// With a row of episodes below it, of which at least the upper half is in sight.
    pub fn title_hero(&self) -> f64 { if self.has_top_bar() { self.card(560.0, 2.3, 470.0 * self.letters(), 330.0) } else { self.hero(520.0) } }
    /// Where that artwork is in the window while the page is at its top.
    pub fn title_art(&self) -> Rect {
        if self.has_top_bar() {
            rect(self.margin(), self.below_bar() + self.top(), self.column(), self.title_hero())
        } else {
            rect(0.0, 0.0, self.page(), self.title_hero())
        }
    }
    /// How high it is where it goes over into the page, behind what comes first below it. `None` where nearly all of it is seen anyway, or
    /// where it is upright. In a small window the words reach into the middle of the picture, so there it keeps the card and its shade.
    pub fn title_spread(&self) -> Option<f64> {
        let hero = self.title_hero();
        if !self.has_top_bar() || self.kind() != MeasuresKind::Wide || self.column() < 1040.0 || hero < 440.0 { return None }
        let high = (self.column() * 9.0 / 16.0).floor().min(hero + 190.0);
        (high >= hero + 60.0).then_some(high)
    }
    /// Where all of it can be seen in the window, between the bars.
    pub fn art_room(&self) -> Rect {
        let has_bar = self.has_top_bar();
        let first = if has_bar { self.below_bar() + self.top() } else { self.safe.top };
        let bottom = self.window.h - if has_bar { self.safe.bottom + 20.0 } else { Measures::BAR + self.bar_below() };
        rect(if has_bar { self.margin() } else { 0.0 }, first, if has_bar { self.column() } else { self.page() }, (bottom - first).max(1.0))
    }
    /// The part of the artwork that stays when it is cut. Heads are near its upper edge, so wide artwork only loses something below, where
    /// the shade and the words are.
    pub fn title_anchor(&self) -> Unit { if self.has_wide_hero() { unit(0.75, 0.0) } else { unit(0.5, 0.12) } }
    /// Between the margins of what lies in the artwork.
    pub fn hero_column(&self) -> f64 { if self.has_top_bar() { self.column() - 2.0 * self.margin() } else { self.column() } }
    /// The widest that the title's name and the words below it get in its artwork.
    pub fn hero_words(&self) -> f64 { if self.has_wide_hero() { (460.0 * self.letters()).round().min(self.hero_column()) } else { self.hero_column() } }

    fn hero(&self, phone: f64) -> f64 {
        let high = self.window.h;
        if self.has_wide_hero() { (high * 0.68).max(high.min(330.0)) } else { phone.min(high * 0.72) }
    }

    /// Below the bar at the top the artwork is a card, low enough that the first row stays in sight.
    /// - `holds`: what has to fit into it in the lowest window.
    fn card(&self, upright: f64, shape: f64, least: f64, holds: f64) -> f64 {
        if self.has_wide_hero() {
            (self.column() / shape).max(least).min(self.page_height() * 0.68).min(760.0 * self.growth()).max(holds)
        } else {
            (upright * self.growth()).min(self.page_height() * 0.55)
        }
    }

    /// As wide as a design has it, times what the viewer chose, and larger in a very large window.
    fn sized(&self, phone: f64, upright: f64, wide: f64) -> Size {
        let usual = match self.kind() { MeasuresKind::Phone => phone, MeasuresKind::Upright => upright, MeasuresKind::Wide => wide };
        let width = (usual * self.poster_scale * self.growth()).round();
        size(width, (width * 1.5).round())
    }

    pub fn poster(&self) -> Size { self.sized(116.0, 148.0, 166.0) }
    /// The first ones that a search finds.
    pub fn top_poster(&self) -> Size { self.sized(138.0, 176.0, 196.0) }
    /// In a row with numbers, which need some of the room.
    pub fn ranked_poster(&self) -> Size { self.sized(106.0, 136.0, 150.0) }
    /// A picture that isn't a poster, as large as the window allows.
    pub fn grown(&self, width: f64, height: f64) -> Size { size((width * self.growth()).round(), (height * self.growth()).round()) }

    pub fn still(&self) -> Size { if self.kind() == MeasuresKind::Phone { size(212.0, 119.0) } else { self.grown(272.0, 153.0) } }
    /// A card with wide artwork, in a row of those.
    pub fn wide_card(&self) -> Size {
        match self.kind() {
            MeasuresKind::Phone => size(264.0, 149.0),
            MeasuresKind::Upright => self.grown(324.0, 182.0),
            MeasuresKind::Wide => self.grown(364.0, 205.0),
        }
    }
    pub fn row_head(&self) -> f64 { if self.has_top_bar() { 22.0 } else { 20.0 } }
    /// Between the rows of a page.
    pub fn row_gap(&self) -> f64 { if self.kind() == MeasuresKind::Phone { 30.0 } else { 32.0 } }

    /// Room at the end of a page, so that the bar doesn't cover it.
    pub fn below(&self) -> f64 { if self.has_top_bar() { 40.0 } else { Measures::BAR + self.bar_below() + 30.0 } }
    /// From the bar's words to the edge.
    pub fn bar_below(&self) -> f64 { (self.safe.bottom - 8.0).max(4.0) }
    /// What a page keeps free at its top: under the window's own buttons, or under the edge of the bar there.
    pub fn top(&self) -> f64 { if self.has_top_bar() { Measures::TOP_BAR_EDGE } else { self.safe.top } }
}

kept_enum!(
    /// How large the viewer wants the posters in rows and lists.
    pub enum PosterSize { Smaller = "smaller", Usual = "usual", Larger = "larger" }
);

impl PosterSize {
    pub fn name(self) -> &'static str {
        match self {
            PosterSize::Smaller => tr_str!("Smaller"),
            PosterSize::Usual => tr_str!("Usual"),
            PosterSize::Larger => tr_str!("Larger"),
        }
    }

    pub fn scale(self) -> f64 {
        match self {
            PosterSize::Smaller => 0.82,
            PosterSize::Usual => 1.0,
            PosterSize::Larger => 1.22,
        }
    }
}
