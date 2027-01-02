//! Colours as the themes count with them.

use pplay_draw::{Color, Fill};

/// A colour as the themes count with it: in whole steps, so that the same maths gives the same colours as in the design.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub opacity: f64,
}

/// "#RRGGBB" in the code. Anything else is black.
pub(crate) const fn tone(hex: &str) -> Tone {
    match Tone::read(hex) { Some(tone) => tone, None => Tone::BLACK }
}

impl Tone {
    pub const WHITE: Tone = Tone::new(255, 255, 255);
    pub const BLACK: Tone = Tone::new(0, 0, 0);

    pub const fn new(red: u8, green: u8, blue: u8) -> Tone { Tone { red, green, blue, opacity: 1.0 } }

    /// For one that was saved.
    pub const fn read(hex: &str) -> Option<Tone> {
        const fn digit(byte: u8) -> Option<u8> {
            match byte {
                b'0'..=b'9' => Some(byte - b'0'),
                b'a'..=b'f' => Some(byte - b'a' + 10),
                b'A'..=b'F' => Some(byte - b'A' + 10),
                _ => None,
            }
        }
        const fn part(hex: &[u8], at: usize) -> Option<u8> {
            match (digit(hex[at]), digit(hex[at + 1])) { (Some(high), Some(low)) => Some(high << 4 | low), _ => None }
        }
        let hex = hex.as_bytes();
        if hex.len() != 7 || hex[0] != b'#' { return None }
        match (part(hex, 1), part(hex, 3), part(hex, 5)) { (Some(red), Some(green), Some(blue)) => Some(Tone::new(red, green, blue)), _ => None }
    }

    pub fn hex(self) -> String { format!("#{:02X}{:02X}{:02X}", self.red, self.green, self.blue) }

    pub const fn opacity(self, value: f64) -> Tone { Tone { opacity: value, ..self } }

    /// As it is drawn.
    pub fn color(self) -> Color {
        Color { r: f32::from(self.red) / 255.0, g: f32::from(self.green) / 255.0, b: f32::from(self.blue) / 255.0, a: self.opacity as f32 }
    }

    pub fn mixed(self, other: Tone, part: f64) -> Tone {
        let step = |from: u8, to: u8| (f64::from(from) + (f64::from(to) - f64::from(from)) * part + 0.5).floor().clamp(0.0, 255.0) as u8;
        Tone::new(step(self.red, other.red), step(self.green, other.green), step(self.blue, other.blue))
    }

    /// The same hue, brighter and stronger.
    pub fn lit(self, times: f64, strength: f64) -> Tone {
        let middle = (f64::from(self.red) + f64::from(self.green) + f64::from(self.blue)) / 3.0;
        let step = |value: u8| ((middle + (f64::from(value) - middle) * strength) * times).round().clamp(0.0, 255.0) as u8;
        Tone { red: step(self.red), green: step(self.green), blue: step(self.blue), opacity: self.opacity }
    }

    /// The same hue and brightness, no stronger than this. Measured in OKLab, where one strength looks alike in every hue: blue and red
    /// shout there at a strength that is quiet in a green.
    pub fn softened(self, most: f64) -> Tone {
        fn light(value: u8) -> f64 {
            let value = f64::from(value) / 255.0;
            if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        }
        fn step(light: f64) -> u8 {
            let value = if light <= 0.0031308 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 };
            (value * 255.0).round().clamp(0.0, 255.0) as u8
        }
        let (r, g, b) = (light(self.red), light(self.green), light(self.blue));
        let long = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let middle = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let short = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        let across = 1.9779984951 * long - 2.4285922050 * middle + 0.4505937099 * short;
        let up = 0.0259040371 * long + 0.7827717662 * middle - 0.8086757660 * short;
        let chroma = across.hypot(up);
        if chroma <= most { return self }
        let bright = 0.2104542553 * long + 0.7936177850 * middle - 0.0040720468 * short;
        let (across, up) = (across * most / chroma, up * most / chroma);
        let l = (bright + 0.3963377774 * across + 0.2158037573 * up).powi(3);
        let m = (bright - 0.1055613458 * across - 0.0638541728 * up).powi(3);
        let s = (bright - 0.0894841775 * across - 1.2914855480 * up).powi(3);
        Tone {
            red: step(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s), green: step(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
            blue: step(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s), opacity: self.opacity,
        }
    }

    /// How bright it looks, from 0 to 1, as the rules for readable text count it.
    pub fn luminance(self) -> f64 {
        fn light(value: u8) -> f64 {
            let value = f64::from(value) / 255.0;
            if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        }
        0.2126 * light(self.red) + 0.7152 * light(self.green) + 0.0722 * light(self.blue)
    }

    /// From 1 to 21. Words need 4.5.
    pub fn contrast(self, other: Tone) -> f64 {
        let (one, two) = (self.luminance(), other.luminance());
        (one.max(two) + 0.05) / (one.min(two) + 0.05)
    }
}

// So that a tone can be given wherever something is coloured.
impl From<Tone> for Color { fn from(tone: Tone) -> Color { tone.color() } }
impl From<Tone> for Fill { fn from(tone: Tone) -> Fill { Fill::Solid(tone.color()) } }
