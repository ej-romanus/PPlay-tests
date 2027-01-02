//! From what a film asks for to what a screen can show: a curve that leaves dark and middle tones as they are and bends bright ones, as libplacebo's "spline" does. It
//! works on how bright something looks (PQ), and is set up for each scene.

use pplay_reel::dolby::DolbyLight;
use pplay_reel::{Frame, Transfer};

use crate::light::pq;

/// Two curves that meet at a point with the same slope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve { pub from: f32, pub to: f32, /// Below it: squared and straight.
    pub low: [f32; 2], /// Above it: cubed, squared and straight.
    pub high: [f32; 3], pub most: f32, pub end: f32 }

fn mix(a: f64, b: f64, share: f64) -> f64 { a + (b - a) * share }
fn smooth(from: f64, to: f64, at: f64) -> f64 { let t = ((at - from) / (to - from)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

impl Curve {
    pub const NONE: Curve = Curve { from: 0.0, to: 0.0, low: [0.0, 1.0], high: [0.0, 0.0, 1.0], most: 1.0, end: 1.0 };

    /// All in PQ. `average` is the scene's, or 0.
    pub fn new((in_least, in_most): (f64, f64), (out_least, out_most): (f64, f64), average: f64, is_soft: bool) -> Curve {
        const LEAST: f64 = 0.1;
        const MOST: f64 = 0.8;
        const USUAL: f64 = 0.4;
        // How far the middle goes towards where it would be if everything were only squeezed. What is bright has more room with that.
        let adapts = if is_soft { 0.6 } else { 0.3 };
        let knee = if average > 0.0 { average } else { mix(in_least, in_most, USUAL) }.clamp(mix(in_least, in_most, LEAST), mix(in_least, in_most, MOST));
        let place = (knee - in_least) / (in_most - in_least);
        let wanted = mix(out_least, out_most, place);
        // In the middle of the picture the eye adapts to what the film had. Near either end there is no room for that.
        let far = 1.0 - smooth(MOST, USUAL, place) * smooth(LEAST, USUAL, place);
        let to = mix(knee, wanted, mix(adapts, 1.0, far)).clamp(mix(out_least, out_most, LEAST), mix(out_least, out_most, MOST));
        // How steep it goes through there: closer to as the film had it where little has to be bent.
        let much = (1.5 * (in_most / out_most - 1.0)).clamp(0.2, 1.2);
        let slope = ((to - out_least) / (knee - in_least)).powf((1.0 - if is_soft { 0.0 } else { 0.5 }) * much);
        let (in_low, in_high, out_low, out_high) = (in_least - knee, in_most - knee, out_least - to, out_most - to);
        let twice = 2.0 * in_high * in_high;
        Curve { from: knee as f32, to: to as f32, low: [((out_low - slope * in_low) / (in_low * in_low)) as f32, slope as f32],
            high: [((slope * in_high - out_high) / (in_high * twice)) as f32, (-3.0 * (slope * in_high - out_high) / twice) as f32, slope as f32], most: in_most as f32, end: out_most as f32 }
    }
    pub fn of(&self, at: f32) -> f32 {
        let x = at.min(self.most) - self.from;
        self.to + if x > 0.0 { ((self.high[0] * x + self.high[1]) * x + self.high[2]) * x } else { (self.low[0] * x + self.low[1]) * x }
    }
}

/// How bright a scene gets and is on average, in nits, as far as the film says it. What it says for one scene counts before what it says for all, and that before what its
/// makers' display could do.
pub fn of_scene(frame: &Frame) -> (f32, f32) {
    if frame.colour.transfer == Transfer::Hlg && frame.dolby.is_none() { return (1000.0, 0.0) }
    if let Some(dolby) = &frame.dolby && dolby.light.most > 0.0 {
        return ((crate::light::nits(f64::from(dolby.light.most)) as f32).max(1.0), crate::light::nits(f64::from(dolby.light.average)) as f32)
    }
    if let Some(plus) = &frame.plus {
        let most = plus.most.iter().fold(0.0f32, |most, one| most.max(*one));
        if most > 1.0 { return (most, plus.average) }
    }
    let light = &frame.light;
    let said = frame.dolby.as_ref().map_or(0.0, |dolby| crate::light::nits(f64::from(dolby.light.source_most)) as f32);
    let (most, mastering) = (light.content_most, if light.mastering_most > 0.0 { light.mastering_most } else { said });
    // Some say 1 nit, or more than there can be.
    let most = if (50.0..=10000.0).contains(&most) { if mastering >= 50.0 { most.min(mastering) } else { most } } else if (50.0..=10000.0).contains(&mastering) { mastering } else { 1000.0 };
    (most, 0.0)
}

/// What a film's makers want changed for a display of so many nits: between the two kinds of display that are nearest to it. For the one it was made on that is nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish { pub slope: f32, pub offset: f32, pub power: f32, pub saturation: f32, pub chroma: f32 }
impl Wish { pub const NONE: Wish = Wish { slope: 1.0, offset: 0.0, power: 1.0, saturation: 1.0, chroma: 0.0 }; }

pub fn wish(light: &DolbyLight, screen: f32) -> Wish {
    let at = pq(f64::from(screen)) as f32;
    let all = light.trims.iter().filter(|trim| trim.target > 0.0 && trim.slope.is_finite() && trim.power > 0.0)
        .map(|trim| (trim.target, Wish { slope: trim.slope, offset: trim.offset, power: trim.power, saturation: 1.0 + trim.saturation, chroma: trim.chroma }));
    let own = if light.source_most > 0.0 { light.source_most } else { pq(1000.0) as f32 };
    let (mut below, mut above) = (None::<(f32, Wish)>, None::<(f32, Wish)>);
    for one in all.chain([(own, Wish::NONE)]) {
        // The film's own display wins where it is named twice.
        if one.0 <= at && below.is_none_or(|best| one.0 >= best.0) { below = Some(one) }
        if one.0 >= at && above.is_none_or(|best| one.0 <= best.0) { above = Some(one) }
    }
    match (below, above) {
        (Some(a), Some(b)) if b.0 - a.0 > 1e-4 => {
            let share = (at - a.0) / (b.0 - a.0);
            let mix = |a: f32, b: f32| a + (b - a) * share;
            Wish { slope: mix(a.1.slope, b.1.slope), offset: mix(a.1.offset, b.1.offset), power: mix(a.1.power, b.1.power), saturation: mix(a.1.saturation, b.1.saturation), chroma: mix(a.1.chroma, b.1.chroma) }
        }
        (Some(one), _) | (_, Some(one)) => one.1,
        _ => Wish::NONE,
    }
}
