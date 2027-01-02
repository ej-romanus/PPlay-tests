//! What is asked of the painter: how a film shall look, and what the screen can do. The pages of `App/Player/Look` decide it; here it is only numbers.

use std::path::PathBuf;
use std::sync::Arc;

/// What the viewer turned, from -0.5 to 0.5 each, with 0 for the film's own.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Colours { pub brightness: f32, pub contrast: f32, pub saturation: f32, pub gamma: f32, pub hue: f32, /// Towards yellow and red above 0, towards blue below.
    pub warmth: f32 }
impl Colours { pub fn are_plain(&self) -> bool { *self == Colours::default() } }

/// How much contrast ordinary films get (`FilmRoom`). Studios finish them in a dark room, on a screen with a gamma of 2.4 (BT.1886). In bright surroundings shade has
/// to be brighter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Room { Bright, #[default] Dim, Dark }
impl Room {
    /// Of the screen that a film is meant for.
    pub fn gamma(self) -> f32 { match self { Room::Bright => 1.961, Room::Dim => 2.2, Room::Dark => 2.4 } }
}

/// How "Like HDR releases" turns an ordinary film into HDR (`HDRRecipe`): the gamma of the screen it was made for, and how many times as bright each tone gets.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe { pub gamma: f32, pub base: f32, pub shade: f32, pub foot: f32, pub white: f32, pub power: f32,
    /// What is left to a title's own colours: 13 steps of red, green and blue each, with three numbers from -127 to 127 for the power of e that each gets on top.
    pub tints: Option<Arc<[i8]>> }
impl Recipe {
    /// Anime is put into HDR as it is, with white at 100 nits.
    pub const ANIME: Recipe = Recipe { gamma: 2.2, base: 1.0, shade: 0.0, foot: 1.0, white: 0.0, power: 1.0, tints: None };
    /// Nearly all others follow one curve closely: 1.5 to 2 times as bright up to the middle tones, and four to five times in white.
    pub const OTHERS: Recipe = Recipe { gamma: 2.4, base: 1.157, shade: 0.128, foot: 0.077, white: 3.22, power: 3.76, tints: None };
    pub(crate) const SIDE: usize = 13;
    /// How many times as bright as with its gamma alone.
    pub fn times(&self, tone: f32) -> f32 { self.base + self.shade / (tone + self.foot) + self.white * tone.powf(self.power) }
    /// The light of a tone from 0 to 1, where 1 is 100 nits.
    pub fn light(&self, tone: f32) -> f32 { tone.powf(self.gamma) * self.times(tone) }
    pub(crate) fn tints(&self) -> Option<&Arc<[i8]>> { self.tints.as_ref().filter(|tints| tints.len() == Recipe::SIDE.pow(3) * 3) }
}

/// An ordinary film in HDR, while it plays (`HDRLift`). Only on a screen in HDR.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Lift { #[default] Off,
    /// Lights get up to so many times as bright as white, and all else stays as it was made.
    Lights { peak: f32 },
    /// Like the HDR version of a film that came out in both. In nits, whatever white is for everything else on the screen.
    Release(Recipe) }

/// Steps in skies, and blocks, which too few bits or strong compression leave (the three forms of "Deband").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Steps { #[default] Stay, Light, Usual, Strong }
impl Steps {
    /// How often it looks further out, what still counts as alike, and how far it looks at first, in dots.
    pub(crate) fn numbers(self) -> [f32; 3] {
        match self { Steps::Stay => [0.0; 3], Steps::Light => [1.0, 32.0 / 16384.0, 16.0], Steps::Usual => [2.0, 40.0 / 16384.0, 18.0], Steps::Strong => [3.0, 48.0 / 16384.0, 20.0] }
    }
}

/// What is done to the finest detail at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Detail { #[default] Stays, Fine, Strong, /// Less of it, where it looks like grain.
    Smooth }
impl Detail { pub(crate) fn gain(self) -> f32 { match self { Detail::Stays => 0.0, Detail::Fine => 0.48, Detail::Strong => 0.95, Detail::Smooth => -0.55 } } }

/// Something that is done to the film before it is sized. In the order they are given.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// One of the networks in `nets`, by the name of its shader file.
    Net(String),
    /// A file of the viewer's own, as mpv takes them.
    File(PathBuf),
    /// "Less noise".
    Quiet,
    Steps(Steps),
}

/// How a film shall look.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub colours: Colours,
    pub room: Room,
    /// Like a film's, from 0 for none: 0.006 is fine, and 0.012 strong. Only ordinary films get it.
    pub grain: f32,
    pub detail: Detail,
    pub lift: Lift,
    /// Drawn and not filmed. Its lines are treated differently.
    pub is_drawn: bool,
    /// HDR films keep more room for what is bright on a screen that can't show all of it, so that faces in the sun don't look blown out. The middle is a little darker for that.
    pub has_softer_highlights: bool,
    /// Uses the second layer of Dolby Vision where a film has one.
    pub adds_layer: bool,
    /// Combed pictures are made whole.
    pub makes_whole: bool,
    /// Black bars that belong to the film are left out.
    pub cuts_bars: bool,
    /// Sets of work, the lightest first. The painter takes the last one that the card has time for. None: nothing but sizing.
    pub sets: Vec<Vec<Effect>>,
    /// Takes a lighter set when the card can't keep up. Off, only heat does, which whoever calls says with [`crate::Painter::ease`].
    pub eases_off: bool,
    /// Colour gets the fine detail that only light still has, and light loses what compression left behind. How much more of it than usual: 1 for a film with so many bits that little is
    /// gone, and up to 3 (2.3 in HDR) for a stream with few. None, or a card without time for it: nothing of that.
    pub finer: Option<f32>,
}
impl Default for Look {
    fn default() -> Look {
        Look { colours: Colours::default(), room: Room::Dim, grain: 0.0, detail: Detail::Stays, lift: Lift::Off, is_drawn: false, has_softer_highlights: false, adds_layer: true, makes_whole: true,
            cuts_bars: false, sets: Vec::new(), eases_off: true, finer: None }
    }
}

/// What the screen can do, in nits. 0 where nobody knows.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Screen {
    pub is_hdr: bool,
    /// The brightest small spot, and a whole white picture.
    pub peak: f32, pub full: f32,
    pub least: f32,
    /// What white is for everything else on it, as Windows is set to.
    pub white: f32,
}
impl Screen {
    pub(crate) fn white(&self) -> f32 { if self.white > 1.0 { self.white } else { crate::light::WHITE } }
    /// What a film may use. Screens that say nothing, or something that can't be, count as most are.
    pub(crate) fn most(&self) -> f32 { if !self.is_hdr { crate::light::WHITE } else if self.peak >= 80.0 { self.peak.min(10000.0) } else { 1000.0 } }
}
