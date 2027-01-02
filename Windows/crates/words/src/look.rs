//! What the app says about subtitles: their look, where they stand, and which.

use std::sync::Arc;

use pplay_reel::Seconds;

/// How much smaller the second language is than the first.
pub const SECOND_SIZE: f64 = 0.8;
/// Where lines stand that nobody moved, in hundredths of the height.
pub const REST: f64 = 96.0;

/// What is drawn around letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Around { #[default] EdgeAndShadow, /// A box for each line.
    Boxes, /// One box for all of them. `back_colour` is its own, and `shadow` the room around the letters.
    Box }

/// What is done with subtitles that bring a look of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Styled {
    /// "no": as they were made. Their height follows the viewer's, and so does their size once that isn't 1.
    #[default] Own,
    /// "scale": only the size is the viewer's.
    Size,
    /// "spoken": what people say gets the viewer's look. Songs and signs stay as they were made.
    Spoken,
    /// "strip": nothing but the words, in the viewer's look.
    Plain,
    /// "yes" and "force" of mpv: gives way to the viewer's place, and with the second to all of the look.
    Place, All,
}

/// Anywhere on the screen, instead of `pos` and `side`. All of these are parts of the screen. Near a side the lines break into more and shorter ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Free {
    /// Where the middle of the lines is from the left, and how the room is shared out that they leave: 0 at the top and 1 at the bottom.
    pub x: f64, pub y: f64,
    /// They stay between these heights, such as on the picture or below it. A floor of 0 is the lower edge of the screen.
    pub roof: f64, pub floor: f64,
    /// How wide they may be, whatever breaks they bring themselves. 0 leaves both to them.
    pub wide: f64,
}

/// What `SubtitleLook.engine` makes of the viewer's settings. Sizes are for a picture of 720 lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// Empty for the usual one.
    pub font: String,
    pub size: f64, pub scale: f64,
    pub is_bold: bool, pub is_slanted: bool,
    /// Between letters.
    pub spacing: f64,
    /// 0xRRGGBBAA, as all colours here. See [`colour`].
    pub colour: u32,
    pub edge: f64, pub edge_colour: u32,
    /// Of the shadow, or of the box.
    pub back_colour: u32, pub shadow: f64,
    /// How soft the edge is.
    pub blur: f64,
    pub around: Around,
    /// -1 at the left or the top, 0 in the middle, 1 at the right or the bottom.
    pub across: i32, pub down: i32,
    pub margin_x: f64, pub margin_y: f64,
    /// From 0 at the top to 100. What the controls lie over is in it already.
    pub pos: f64,
    /// What the controls lie over, from below and in hundredths of the height.
    pub covered: f64,
    /// How far to the right of the middle, as a part of the picture's width. Not for pictures.
    pub side: f64,
    pub free: Option<Free>,
    /// The first ones leave room for a second language.
    pub has_second: bool,
    pub styled: Styled,
    /// They may stand on the black bars.
    pub uses_bars: bool,
    /// Holds a line over a gap of a few pictures, so that it doesn't flicker.
    pub closes_gaps: bool,
    /// Without sounds and the names of who speaks.
    pub hides_sounds: bool,
    /// For subtitles that are pictures: how much softer, from 0 to 3, and without their colours.
    pub softness: f64, pub is_grey: bool,
    /// Of what is white elsewhere on the screen. HDR films can make that look too bright.
    pub brightness: f64,
}
impl Default for Style {
    fn default() -> Style {
        Style { font: String::new(), size: 52.0, scale: 1.0, is_bold: false, is_slanted: false, spacing: 0.0, colour: 0xD8D8D8FF, edge: 2.4,
            edge_colour: 0x0000_00E6, back_colour: 0x0000_0073, shadow: 1.2,
            blur: 0.0, around: Around::EdgeAndShadow, across: 0, down: 1, margin_x: 25.0, margin_y: 28.0, pos: REST, covered: 0.0, side: 0.0, free: None,
                has_second: false, styled: Styled::Own,
            uses_bars: true, closes_gaps: false, hides_sounds: false, softness: 0.0, is_grey: false, brightness: 1.0 }
    }
}
/// A colour of the settings, such as "#FFE45C", and how much of it covers.
pub fn colour(hex: &str, covers: f64) -> u32 {
    let hex = hex.trim().trim_start_matches('#');
    let end = hex.bytes().take_while(u8::is_ascii_hexdigit).count().min(6);
    u32::from_str_radix(&hex[..end], 16).unwrap_or(0xFFFFFF) << 8 | (covers.clamp(0.0, 1.0) * 255.0).round_ties_even() as u32
}

/// The screen and where the film is on it, in the screen's pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WordsScreen {
    pub size: (u32, u32),
    /// x, y, wide and high. It can be larger than the screen.
    pub picture: [f64; 4],
    /// What the film is stored at. Styled subtitles were made for that.
    pub film: (u32, u32),
    /// The film is ordinary HD. Older styled subtitles need their colours corrected for it, as in mpv.
    pub is_ordinary_hd: bool,
}

/// Which of the two places for subtitles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place { First, /// A second language, drawn smaller, at its own height and without its own styling.
    Second }

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// One of the film's streams, by its place among all of them.
    Stream(usize),
    /// A file, by its path or its address.
    File(String),
}

/// What to show in one of the two places.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub what: What,
    pub delay: Seconds,
    /// How much longer than they say everything takes, before the delay.
    pub rate: f64,
    /// A moment of the film and the one of the file that is shown then, both in order. Between two of them it goes evenly, and outside of them the delay and
    /// the rate count.
    pub places: Arc<[(Seconds, Seconds)]>,
    /// For the second one, from 0 at the top to 100.
    pub height: f64,
    /// Followed, but not shown.
    pub is_hidden: bool,
}
impl Choice {
    pub fn of(what: What) -> Choice { Choice { what, delay: 0.0, rate: 1.0, places: Arc::new([]), height: REST, is_hidden: false } }
    /// What of the subtitles is shown at a moment of the film, in seconds.
    pub fn moment_at(&self, film: Seconds) -> Seconds {
        let next = self.places.partition_point(|pair| pair.0 <= film);
        if next == 0 || next == self.places.len() { return (film - self.delay) / self.rate }
        let (from, to) = (self.places[next - 1], self.places[next]);
        from.1 + (film - from.0) * (to.1 - from.1) / (to.0 - from.0)
    }
    /// The reverse.
    pub fn film_at(&self, moment: Seconds) -> Seconds {
        let next = self.places.partition_point(|pair| pair.1 <= moment);
        if next == 0 || next == self.places.len() { return moment * self.rate + self.delay }
        let (from, to) = (self.places[next - 1], self.places[next]);
        from.0 + (moment - from.1) * (to.0 - from.0) / (to.1 - from.1)
    }
    /// In the subtitle's own milliseconds. A line belongs to a picture, so it changes with the first one that begins no earlier, and not one before. Times in
    /// films are cut to whole milliseconds, mostly the same way as those of lines.
    pub(crate) fn tick_at(&self, film: Seconds) -> i64 { (self.moment_at(film) * 1000.0 - 0.001).ceil() as i64 }
}

/// A line, as somebody would read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Said { /// Of the film.
    pub from: Seconds, pub to: Seconds, pub text: String }

/// What the app is told. Comes from the thread that draws words, so it has to be quick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The subtitles for that place are here. Files from the net can take a while.
    Ready(Place),
    /// They couldn't be fetched or read, so there are none.
    Missed(Place),
    /// What shows at the moment of the last question is there now, or is something else. While a film is paused this is the time to ask again.
    Changed,
}

/// What `smpv_look` is: the style as it counts in one of the two places.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look { pub style: Style, pub part: Part, /// How large the other of the two is next to this one.
    pub other: f64, pub is_old: bool, pub force: Force }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part { Alone, Above, Below }
/// `smpv_look.override`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Force { No, Light, Size, All, Spoken }

impl Look {
    pub fn of(style: &Style, place: Place, choice: &Choice, is_old: bool) -> Look {
        let (mut style, is_second) = (style.clone(), place == Place::Second);
        if style.font.is_empty() { style.font = USUAL.into() }
        if is_second { style.scale *= SECOND_SIZE; style.pos = choice.height }
        style.brightness = 1.0;         // the painter's part
        let force = match style.styled { Styled::Place => Force::Light, Styled::Size => Force::Size, Styled::All => Force::All,
            Styled::Spoken => Force::Spoken, _ if style.scale != 1.0 => Force::Size, _ => Force::No };
        let part = if is_second { Part::Below } else if style.has_second { Part::Above } else { Part::Alone };
        Look { part, other: if is_second { 1.0 / SECOND_SIZE } else { SECOND_SIZE }, is_old, force, style }
    }
    /// Whether a styled track's own place gives way to the viewer's.
    pub fn is_moved(&self) -> bool { matches!(self.force, Force::Light | Force::All) }
}
/// libass knows a font of the system for this.
pub(crate) const USUAL: &str = "sans-serif";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_of_the_settings() {
        assert_eq!((colour("#FFE45C", 0.8), colour("000000", 1.0), colour("nonsense", 2.0)), (0xFFE45CCC, 0xFF, 0xFFFFFFFF));
    }

    #[test]
    fn a_moment_of_the_film_and_one_of_the_file() {
        let mut choice = Choice::of(What::Stream(0));
        (choice.delay, choice.rate) = (2.0, 25.0 / 23.976);
        assert!((choice.moment_at(102.0) - 95.904).abs() < 1e-9);
        for film in [5.0, 9.0, 12.0, 15.0, 30.0] { assert!((choice.film_at(choice.moment_at(film)) - film).abs() < 1e-9) }
        choice.places = [(10.0, 9.0), (14.0, 12.0), (20.0, 19.0)].into();
        assert_eq!((choice.moment_at(10.0), choice.moment_at(12.0), choice.moment_at(17.0)), (9.0, 10.5, 15.5));
        assert_eq!((choice.film_at(10.5), choice.film_at(15.5)), (12.0, 17.0));
        assert_eq!(choice.moment_at(2.0), 0.0);
        // A line that begins at 1.001 s comes with the picture that does.
        choice = Choice::of(What::Stream(0));
        assert_eq!((choice.tick_at(1.001), choice.tick_at(1001.0 / 24000.0 * 24.0), choice.tick_at(1.0003), choice.tick_at(0.0)), (1001, 1001, 1001, 0));
    }
}
