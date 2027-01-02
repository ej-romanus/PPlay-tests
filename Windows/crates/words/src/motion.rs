//! When a styled line looks different from one moment to the next. What stands still is drawn once, however long it is there.

use crate::letters::{number, whole};

/// From and to, in milliseconds after the line begins. Between them it changes all the time. Where both are the same, it only is another one from there on.
pub(crate) type Span = (i64, i64);

/// The numbers in front of a tag's own tags, and how many there are of them. At most 7.
fn numbers(mut text: &[u8]) -> ([f64; 7], usize) {
    let (mut all, mut count) = ([0.0; 7], 0);
    while count < 7 {
        while text.first() == Some(&b' ') { text = &text[1..] }
        let (value, size) = number(text);
        if size == 0 { break }
        all[count] = value;
        count += 1;
        text = &text[size..];
        while text.first() == Some(&b' ') { text = &text[1..] }
        match text.first() { Some(b',') => text = &text[1..], _ => break }
    }
    (all, count)
}

/// - `duration`: of the line, in milliseconds.
pub(crate) fn spans(text: &[u8], effect: &[u8], duration: i64) -> Vec<Span> {
    let always = vec![(0, duration)];
    if [&b"Banner"[..], b"Scroll"].iter().any(|one| effect.len() >= 6 && effect[..6].eq_ignore_ascii_case(one)) { return always }
    let (mut all, mut is_inside, mut sung, mut at) = (Vec::new(), false, 0, 0);
    while at < text.len() {
        let letter = text[at];
        at += 1;
        if letter == b'{' { is_inside = true } else if letter == b'}' { is_inside = false }
        if letter != b'\\' || !is_inside { continue }
        while text.get(at) == Some(&b' ') { at += 1 }
        let tag = &text[at..];
        let name = tag.iter().take_while(|letter| letter.is_ascii_alphabetic()).count();
        // What stands between its brackets.
        let open = tag[name..].iter().take_while(|letter| **letter == b' ').count() + name;
        let inside = (tag.get(open) == Some(&b'(')).then(|| &tag[open + 1..]);
        match &tag[..name] {
            b"move" => {
                let (n, count) = numbers(inside.unwrap_or_default());
                let (a, b) = (n[4].min(n[5]) as i64, n[4].max(n[5]) as i64);
                if count >= 6 && (a > 0 || b > 0) { all.push((a, b)) } else { return always }
            }
            b"t" => {
                let (n, count) = numbers(inside.unwrap_or_default());
                // Two times, or how it speeds up, or all three.
                if count < 2 || n[1] as i64 == 0 || n[0] > n[1] { return always }
                all.push((n[0] as i64, n[1] as i64));
            }
            b"fad" | b"fade" => {
                let (n, count) = numbers(inside.unwrap_or_default());
                let n = n.map(|value| value as i64);
                match count { 2 => all.extend([(0, n[0]), (duration - n[1], duration)]), 7 => all.extend([(n[3], n[4]), (n[5], n[6])]), _ => {} }
            }
            b"k" | b"K" | b"kf" | b"ko" => {
                let length = whole(&tag[name..]).0 * 10;
                all.push((sung, if matches!(&tag[..name], b"k" | b"ko") { sung } else { sung + length }));
                sung += length;
            }
            b"kt" => return always,
            _ => {}
        }
    }
    for one in &mut all { *one = (one.0.clamp(0, duration), one.1.clamp(0, duration)) }
    all.retain(|one| one.0 <= one.1 && *one != (0, 0) && *one != (duration, duration));
    all
}

/// From when to when a line looks as it does at `now`, and whether it moves there. All after its beginning.
pub(crate) fn around(spans: &[Span], now: i64, from: &mut i64, to: &mut i64) -> bool {
    let mut moves = false;
    for span in spans {
        for edge in [span.0, span.1] { if edge <= now { *from = (*from).max(edge) } else { *to = (*to).min(edge) } }
        moves |= span.0 <= now && now < span.1;
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_moves_and_when() {
        let of = |text: &str| spans(text.as_bytes(), b"", 2000);
        for still in ["Hello", "{\\pos(1,2)\\an8\\bord3}Hello", "\\move(1,2,3,4)", "{\\fad(0,0)}x", "{\\kern}x"] { assert_eq!(of(still), [], "{still}") }
        for moving in ["{\\move(1,2,3,4)}x", "{\\move(1,2,3,4,0,0)}x", "{\\t(\\fs20)}x", "{\\t(0.5,\\fs20)}x", "{\\t(0,0,\\fs20)}x",
            "{\\kt10\\k5}x"] { assert_eq!(of(moving), [(0, 2000)], "{moving}") }
        assert_eq!(of("{\\move(1,2,3,4,100,300)}x"), [(100, 300)]);
        assert_eq!(of("{\\an5\\t(100,500,0.8,\\frz30\\clip(1,2,3,4))}x"), [(100, 500)]);
        assert_eq!(of("{\\fad(200,300)}x"), [(0, 200), (1700, 2000)]);
        assert_eq!(of("{\\fade(255,0,255,0,100,1900,2500)}x"), [(0, 100), (1900, 2000)]);
        assert_eq!(of("{\\k20}la {\\k30}la{\\kf40}la{\\ko10}la"), [(200, 200), (500, 900), (900, 900)]);
        assert_eq!(spans(b"Hello", b"Banner;40", 500), [(0, 500)]);
        let look = |now| { let (mut from, mut to) = (0, 2000); let moves = around(&of("{\\fad(200,300)}x"), now, &mut from, &mut to); (from, to, moves) };
        assert_eq!((look(100), look(200), look(1000), look(1800)), ((0, 200, true), (200, 1700, false), (200, 1700, false), (1700, 2000, true)));
    }
}
