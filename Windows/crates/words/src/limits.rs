//! Letters and shapes that are many times as large as the screen. libass draws them whole, which takes gigabytes: a wrong number in a file from the net would
//! be enough to end the player. What is still larger than anybody can see stays as it is.

use crate::letters::{number, whole};

/// How many screens high letters may be, and how many wide or high a shape.
const LETTERS: f64 = 5.0;
const SHAPES: f64 = 4.0;

#[derive(Clone, Copy)]
pub(crate) struct Limits { pub letters: f64, pub edge: f64, pub shape: f64 }
impl Limits {
    pub fn of(across: f64, down: f64) -> Limits { Limits { letters: down * LETTERS, edge: down, shape: across.max(down) * SHAPES } }
    /// In hundredths, for letters of that size. Shapes have a limit of their own.
    pub fn scale(&self, size: f64) -> f64 { self.letters * 100.0 / size.max(1.0) }
}

type Change = (usize, usize, f64);
/// Numbers that follow each other, such as the points of a shape.
fn points(text: &[u8], from: usize, to: usize, most: f64, largest: &mut f64, changes: &mut Vec<Change>) {
    let mut at = from;
    while at < to {
        if text[at] == b' ' { at += 1; continue }
        let (value, size) = number(&text[at..to]);
        if size == 0 { at += 1; continue }
        if value.abs() > most { changes.push((at, size, most.copysign(value))) }
        *largest = largest.max(value.abs().min(most));
        at += size;
    }
}

/// The same line with smaller numbers, or nothing if it can stay as it is.
/// - `size`: of the letters in the line's style.
pub(crate) fn tamed(text: &[u8], size: f64, limits: Limits) -> Option<Vec<u8>> {
    // No tag and no shape without it.
    if !text.contains(&b'\\') { return None }
    let (mut changes, mut scales) = (Vec::new(), Vec::new());
    let (mut is_inside, mut shape, mut at, mut now) = (false, 0u32, 0, size);
    // The largest letters, and the largest shape before it is scaled.
    let (mut letters, mut largest) = (0.0f64, 0.0f64);
    while at < text.len() {
        if !is_inside {
            let end = text[at..].iter().position(|letter| *letter == b'{').map_or(text.len(), |size| at + size);
            if shape > 0 {
                let unit = f64::from(1u32 << (shape - 1).min(20));
                let mut most = 0.0;
                points(text, at, end, limits.shape * unit, &mut most, &mut changes);
                largest = largest.max(most / unit);
            } else if end > at { letters = letters.max(now) }
            (at, is_inside) = (end + 1, true);
            continue
        }
        match text[at] { b'}' => { is_inside = false; at += 1; continue } b'\\' => at += 1, _ => { at += 1; continue } }
        while text.get(at) == Some(&b' ') { at += 1 }
        let name = text[at..].iter().take_while(|letter| letter.is_ascii_alphabetic()).count();
        let (tag, mut value) = (&text[at..at + name], at + name);
        while text.get(value) == Some(&b' ') { value += 1 }
        let (amount, long) = number(&text[value..]);
        match tag {
            b"fs" if long > 0 => {
                let is_more = matches!(text[value], b'+' | b'-');
                now = if is_more { now * (1.0 + amount / 10.0) } else { amount };
                if now <= 0.0 { now = size }
                if now > limits.letters { now = limits.letters; changes.push((value, long, now)) }
            }
            b"fscx" | b"fscy" if long > 0 => scales.push((value, long, amount)),
            b"bord" | b"xbord" | b"ybord" if amount > limits.edge => changes.push((value, long, limits.edge)),
            b"p" if long > 0 => shape = whole(&text[value..]).0.clamp(0, 32) as u32,
            b"r" => now = size,
            b"clip" | b"iclip" if text.get(value) == Some(&b'(') => {
                let end = text[value..].iter().position(|letter| matches!(letter, b')' | b'}')).map_or(text.len(), |size| value + size);
                // A number of its own in front says how fine the others are.
                let (fine, _) = whole(&text[value + 1..end]);
                let has = text[value + 1..end].iter().filter(|letter| **letter == b',').count() == 1;
                points(text, value + 1, end, limits.shape * if has { f64::from(1u32 << (fine.clamp(1, 21) - 1)) } else { 1.0 }, &mut 0.0, &mut changes);
                at = end;
                continue
            }
            _ => {}
        }
        at += name;
    }
    let most = if letters > 0.0 { limits.scale(letters) } else { f64::MAX }.min(if largest > 0.0 { limits.shape * 100.0 / largest } else { f64::MAX });
    changes.extend(scales.into_iter().filter(|one| one.2 > most).map(|one| (one.0, one.1, most)));
    if changes.is_empty() { return None }
    changes.sort_unstable_by_key(|one| one.0);
    let (mut made, mut last) = (Vec::with_capacity(text.len()), 0);
    for (place, size, value) in changes {
        made.extend_from_slice(&text[last..place]);
        made.extend_from_slice(format!("{value:.2}").as_bytes());
        last = place + size;
    }
    made.extend_from_slice(&text[last..]);
    Some(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_nobody_could_see_is_made_smaller() {
        let limits = Limits::of(1920.0, 1080.0);
        let tamed = |text: &str| tamed(text.as_bytes(), 60.0, limits).map(|text| String::from_utf8(text).unwrap());
        // As signs are made: a dot that fills the screen, fine shapes, and letters that come near.
        for usual in ["Hello", "{\\fs90\\fscx200}Hello", "{\\p1\\fscx192000\\fscy108000}m 0 0 l 1 0 1 1 0 1", "{\\p4}m 0 0 l 15360 0 15360 8640",
            "{\\t(0,500,\\fscx5000\\fscy5000)}In",
            "{\\clip(4,m 0 0 l 15360 8640 0 8640)}Hello", "{\\fs+5}More", "1234567 {note 99999999}"] { assert_eq!(tamed(usual), None, "{usual}") }
        for (text, want) in [
            ("{\\fs20000}Hello", "{\\fs5400.00}Hello"), ("{\\fscx99999}Hello", "{\\fscx9000.00}Hello"),
                ("{\\fs+50\\fs+50\\fs+50}Hello", "{\\fs+50\\fs+50\\fs5400.00}Hello"),
            ("{\\p1}m 0 0 l 99999999 -99999999{\\p0}ok", "{\\p1}m 0 0 l 7680.00 -7680.00{\\p0}ok"),
                ("{\\p1\\fscx9000}m 0 0 l 768 0", "{\\p1\\fscx1000.00}m 0 0 l 768 0"),
            ("{\\bord50000\\clip(0,0,1e9,5)}Hello", "{\\bord1080.00\\clip(0,0,7680.00,5)}Hello"),
        ] { assert_eq!(tamed(text).as_deref(), Some(want), "{text}") }
        // An end in the middle of anything.
        for text in ["{\\", "{\\fs", "{\\clip(", "{\\clip", "{\\p1}", "{\\p1}m 1", "\\", "{\\p99}m 9 9", "{\\bord"] { tamed(text); }
    }
}
