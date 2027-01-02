//! What happens to the numbers of one dot, from those of the film to those of the screen, set up for a film, a look and a screen. `shown` in
//! `shaders/common.hlsl` does it, and has a twin in `twin.rs`.

use pplay_reel::{Colour, Frame, Layout, Matrix, Primaries, Transfer};

use crate::light::{self, Three, WHITE, pq};
use crate::look::{Lift, Look, Screen};
use crate::tone::{self, Curve, Wish};

/// What has to be done, as bits of `flags`.
pub mod way {
    /// The film is stored in PQ, or in HLG. Without either it is an ordinary one.
    pub const PQ: u32 = 1;
    pub const HLG: u32 = 2;
    /// The screen takes PQ with the colours of BT.2020. Otherwise it is an ordinary one.
    pub const TO_PQ: u32 = 4;
    /// Nothing has to become light on the way: what the film has is what the screen takes.
    pub const STRAIGHT: u32 = 8;
    pub const COLOURS: u32 = 16;
    pub const TONE: u32 = 32;
    pub const NARROW: u32 = 64;
    /// BT.2020 with constant luminance.
    pub const CONSTANT: u32 = 128;
    /// A recipe makes it brighter, and a table of a title's own colours.
    pub const RECIPE: u32 = 256;
    pub const TINTS: u32 = 512;
    /// Lights go above white by what the scene is like.
    pub const LIGHTS: u32 = 1024;
    /// Brightness is taken from what is around a dot, so that grain stays as fine as it was.
    pub const NEAR: u32 = 2048;
    /// Colours are the eye's three kinds of light until they are light.
    pub const EYE: u32 = 4096;
    /// The three numbers of a dot are Dolby Vision's own, from 0 to 1 each.
    pub const BENT: u32 = 8192;
    /// They still have to go through its curves.
    pub const CURVES: u32 = 16384;
}
pub(crate) type Row = [f32; 4];

/// As the shaders take it: all of it in rows of four. The names are the same there.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Work {
    /// What the film's stored numbers times the first plus the second are: light from 0 to 1, and the same for colour, which is around 0.
    pub code: Row,
    /// Those three to red, green and blue, which are still bent. The last of each is added.
    pub rows: [Row; 3],
    /// Once they are light: to BT.2020 in HDR, where 1 is 10,000 nits, and for the others to the screen's colours, where 1 is white.
    pub light: [Row; 3],
    /// From BT.2020 to what the screen takes, where 1 is as much as its numbers can say.
    pub to_screen: [Row; 3],
    /// Brightness, contrast, saturation and power.
    pub colours: Row,
    /// The turn of colours, and what warmth does to red and blue.
    pub turn: Row,
    /// From where to where the curve goes, and its lower part.
    pub low: Row,
    /// Its upper part, and the most that goes in.
    pub high: Row,
    /// The most that comes out. Slope, offset and power that the film's makers ask for.
    pub wish: Row,
    /// The same for colour: saturation and weight. The gamma of an ordinary film, and that of the screen.
    pub more: Row,
    /// The recipe: base, shade, foot, white.
    pub recipe: Row,
    /// Its power. For lights above white: how far they go, from where on, and how much strong colours count.
    pub lift: Row,
    pub flags: u32,
    pub none: [u32; 3],
}

fn rows(m: &Three, added: [f64; 3]) -> [Row; 3] { std::array::from_fn(|i| [m[i][0] as f32, m[i][1] as f32, m[i][2] as f32, added[i] as f32]) }

/// How a texture with these numbers has to be read, where the largest that it can hold is 1: times the first plus the second, for light and for colour.
pub fn codes(layout: Layout, colour: &Colour, is_dolby: bool) -> Row {
    let bits = f64::from(layout.bits.clamp(8, 16));
    let largest = bits.exp2() - 1.0;
    // What 1 in the texture is, in the film's own numbers.
    let whole = if layout.bits <= 8 { 255.0 } else if layout.is_low { 65535.0 } else { 65535.0 / (16.0 - bits).exp2() };
    let step = (bits - 8.0).exp2();
    let (light, tint) = if is_dolby {
        // Its curves take the number as a part of all there are.
        ((whole / bits.exp2(), 0.0), (whole / bits.exp2(), 0.0))
    } else if colour.is_full {
        ((whole / largest, 0.0), (whole / largest, -(bits - 1.0).exp2() / largest))
    } else {
        ((whole / step / 219.0, -16.0 / 219.0), (whole / step / 224.0, -128.0 / 224.0))
    };
    let tint = if layout.is_grey { if is_dolby { (0.0, 0.5) } else { (0.0, 0.0) } } else if colour.matrix == Matrix::Rgb { light } else { tint };
    [light.0 as f32, light.1 as f32, tint.0 as f32, tint.1 as f32]
}

/// What the painter has to know of a picture besides its dots.
pub struct Ask<'a> { pub frame: &'a Frame, pub look: &'a Look, pub screen: &'a Screen, /// Dolby Vision's own numbers were made into the ones of HDR10 already.
    pub is_undone: bool }

impl Work {
    pub fn new(Ask { frame, look, screen, is_undone }: Ask, code: Row) -> Work {
        let colour = &frame.colour;
        let dolby = frame.dolby.as_deref();
        let is_hdr = dolby.is_some() || colour.transfer.is_hdr();
        let is_hlg = dolby.is_none() && colour.transfer == Transfer::Hlg;
        let c = &look.colours;
        let mut work = Work {
            code,
            colours: [c.brightness, 1.0 + c.contrast, 1.0 + c.saturation, (-(8f32.ln()) * c.gamma).exp()],
            turn: [(c.hue * std::f32::consts::PI).cos(), (c.hue * std::f32::consts::PI).sin(), (c.warmth * 0.5).exp2(), (-c.warmth * 0.5).exp2()],
            wish: [1.0, 1.0, 0.0, 1.0],
            more: [1.0, 0.0, 1.0, 1.0 / 2.2],
            recipe: [1.0, 0.0, 1.0, 0.0],
            lift: [1.0, 1.0, if look.is_drawn { 0.65 } else { 0.75 }, if look.is_drawn { 1.0 } else { 0.5 }],
            flags: if screen.is_hdr { way::TO_PQ } else { 0 } | if c.are_plain() { 0 } else { way::COLOURS },
            ..Work::default()
        };
        let goal = if screen.is_hdr { Primaries::Bt2020 } else { Primaries::Bt709 };
        if is_hdr {
            work.flags |= if is_hlg { way::HLG } else { way::PQ };
            let is_eye;
            if is_undone {
                work.rows = rows(&light::unmixed(Matrix::Bt2020, false), [0.0; 3]);
                work.light = rows(&light::ONE, [0.0; 3]);
                is_eye = false;
            } else if let Some(dolby) = dolby {
                let own = &dolby.colour;
                let m: Three = own.to_lms.map(|row| row.map(f64::from));
                let away = light::apply(&m, own.offset.map(f64::from));
                work.rows = rows(&m, away.map(|value| -value));
                work.light = rows(&own.to_rgb.map(|row| row.map(f64::from)), [0.0; 3]);
                work.flags |= way::BENT | if dolby.mapping.curves.iter().all(|curve| curve.is_straight()) { 0 } else { way::CURVES };
                is_eye = true;
            } else {
                work.rows = rows(&light::unmixed(colour.matrix, is_hlg), [0.0; 3]);
                is_eye = colour.matrix == Matrix::ICtCp;
                work.light = rows(&if is_eye { light::inverse(&light::TO_EYE) } else { light::between(colour.primaries, Primaries::Bt2020) }, [0.0; 3]);
                if colour.matrix == Matrix::Bt2020Constant { work.flags |= way::CONSTANT }
            }
            if is_eye { work.flags |= way::EYE }
            work.to_screen = rows(&light::scaled(&light::between(Primaries::Bt2020, goal), if screen.is_hdr { 1.0 } else { 10000.0 / f64::from(WHITE) }), [0.0; 3]);
            let (most, average) = tone::of_scene(frame);
            let room = screen.most();
            // What a screen has a little less of isn't worth changing anything for.
            if most > room * 1.02 {
                let curve = Curve::new((0.0, pq(f64::from(most))), (0.0, pq(f64::from(room))), if average > 0.0 { pq(f64::from(average)) } else { 0.0 }, look.has_softer_highlights);
                let wish = dolby.map_or(Wish::NONE, |dolby| tone::wish(&dolby.light, if screen.is_hdr { room } else { 100.0 }));
                work.low = [curve.from, curve.to, curve.low[0], curve.low[1]];
                work.high = [curve.high[0], curve.high[1], curve.high[2], curve.most];
                work.wish = [curve.end, wish.slope, wish.offset, wish.power];
                (work.more[0], work.more[1]) = (wish.saturation, wish.chroma);
                work.flags |= way::TONE;
            }
            if !screen.is_hdr { work.flags |= way::NARROW }
            let is_same = screen.is_hdr && !is_hlg && !is_eye && work.flags & (way::TONE | way::CONSTANT) == 0 && (is_undone || colour.primaries == Primaries::Bt2020) && c.warmth == 0.0;
            if is_same { work.flags |= way::STRAIGHT }
            return work;
        }
        work.rows = rows(&light::unmixed(colour.matrix, false), [0.0; 3]);
        if colour.matrix == Matrix::Bt2020Constant { work.flags |= way::CONSTANT }
        let own = match colour.transfer { Transfer::Linear => 1.0, Transfer::Gamma28 => 2.8, _ => look.room.gamma() };
        work.more[2] = own;
        let mut white = f64::from(screen.white());
        match &look.lift {
            _ if !screen.is_hdr => {}
            Lift::Off => {}
            Lift::Lights { peak } => {
                let most = peak.min(screen.most() / screen.white());
                if most > 1.0 { work.flags |= way::LIGHTS; work.lift[1] = most; if !look.is_drawn { work.flags |= way::NEAR } }
            }
            Lift::Release(recipe) => {
                work.recipe = [recipe.base, recipe.shade, recipe.foot, recipe.white];
                work.lift[0] = recipe.power;
                work.more[2] = recipe.gamma;
                white = 100.0;
                work.flags |= way::RECIPE;
                if recipe.tints().is_some() { work.flags |= way::TINTS }
                if !look.is_drawn { work.flags |= way::NEAR }
            }
        }
        // The colours that titles have of their own were measured in those of Display P3.
        let middle = if work.has(way::TINTS) { Primaries::DisplayP3 } else { goal };
        work.light = rows(&light::between(colour.primaries, middle), [0.0; 3]);
        work.to_screen = rows(&light::scaled(&light::between(middle, goal), if screen.is_hdr { white / 10000.0 } else { 1.0 }), [0.0; 3]);
        if !screen.is_hdr && colour.primaries == Primaries::Bt709 && colour.matrix != Matrix::Bt2020Constant && c.warmth == 0.0 {
            // Light on the way would only be made into numbers again. What is left of it is one power.
            work.flags |= way::STRAIGHT;
            if (own - 2.2).abs() > 1e-3 { work.colours[3] *= own / 2.2; work.flags |= way::COLOURS }
        }
        work
    }
    pub fn has(&self, flag: u32) -> bool { self.flags & flag != 0 }
    /// What a dot becomes depends on more than its own numbers.
    pub fn is_lifted_by_scene(&self) -> bool { self.has(way::LIGHTS) || self.has(way::NEAR) }
    /// It takes long enough for every dot that a table of all colours is quicker. That has to be worked out again whenever something changes, which is about a thirtieth of
    /// the work for one picture in 4K.
    pub fn wants_table(&self) -> bool { !self.has(way::STRAIGHT) && !self.is_lifted_by_scene() }
}
/// PQ, where 1 is 10,000 nits.
pub(crate) fn nits(code: f32) -> f32 { let p = code.clamp(0.0, 1.0).powf(1.0 / 78.84375); ((p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p)).powf(1.0 / 0.159_301_76) }

/// The light that a film's number from 0 to 1 stands for, for adding it up: 1 for the most there can be. What is below black is nothing here.
pub(crate) fn light_of(v: f32, is_hlg: bool) -> f32 {
    if !is_hlg { return nits(v) }
    (if v <= 0.5 { v * v / 3.0 } else { (((v - 0.55991073) / 0.17883277).exp() + 0.28466892) / 12.0 }).powf(1.2)
}
