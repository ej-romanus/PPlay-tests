//! Anywhere on the screen: where lines go that the viewer has put somewhere, and how they break and shrink to fit in there.

use std::ffi::CString;

use crate::ass;
use crate::look::{self, Force, Free, Look};
use crate::page::{FIRST_PRINT, Part, mixed};
use crate::track::{Frame, Track};

/// Where lines may stand, in dots. A second language stands below a line that the two share, which moves with them.
pub(crate) struct Room { pub gap: f64, pub top: f64, pub bottom: f64, pub widest: f64 }

impl Room {
    /// - `line`: how high one is.
    pub fn of(frame: &Frame, look: &Look, free: &Free, line: f64) -> Room {
        let (w, h) = (frame.w as f64, frame.h as f64);
        let gap = 0.018 * w.min(h);
        let (roof, floor) = (gap.max(free.roof * h), if free.floor > 0.0 { free.floor * h } else { h - gap });
        let mut room = Room { gap, top: roof, bottom: floor.max(roof + 1.0), widest: w - 2.0 * gap };
        if look.part == look::Part::Alone { return room }
        // Two lines for each, as long as there is room for that.
        let is_below = look.part == look::Part::Below;
        let less = ((floor - roof) / (2.0 * line * (1.0 + look.other))).min(1.0);
        let (above, below) = (2.0 * line * less * if is_below { look.other } else { 1.0 }, 2.0 * line * less * if is_below { 1.0 } else { look.other });
        let mut shared = roof + above + free.y * (floor - roof - above - below).max(0.0);
        if look.style.covered > 0.0 { shared = shared.min((h * (1.0 - look.style.covered / 100.0) - below).max(roof + line)) }
        if is_below { room.top = shared } else { room.bottom = shared }
        room
    }
    /// The upper edge of something so high.
    pub fn top_of(&self, frame: &Frame, look: &Look, free: &Free, high: f64) -> f64 {
        match look.part { look::Part::Below => return self.top, look::Part::Above => return self.bottom - high, look::Part::Alone => {} }
        let left = self.bottom - self.top - high;
        if left <= 0.0 { return self.bottom - high }
        let top = self.top + free.y * left;
        if look.style.covered > 0.0 { top.min((frame.h as f64 * (1.0 - look.style.covered / 100.0) - high).max(self.top)) } else { top }
    }
    pub fn middle_of(&self, frame: &Frame, free: &Free, wide: f64) -> f64 {
        let (w, least) = (frame.w as f64, self.gap + wide / 2.0);
        if least >= w / 2.0 { w / 2.0 } else { (free.x * w).clamp(least, w - least) }
    }
}

/// How the lines of the moment fit in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Fit { which: u64, wide: f64, small: f64, is_joined: bool }
/// - `across`: how wide libass takes the picture to be.
/// - `below`: the margin under the lines, in the file's own numbers.
pub(crate) struct Fitting { fit: Fit, across: f64, below: i32 }

/// Whether a line goes where the viewer wants it. Not what its maker gave a place or a shape.
fn is_loose(text: &[u8], effect: &[u8]) -> bool {
    if !effect.is_empty() { return false }
    let (mut is_inside, mut at) = (false, 0);
    while at < text.len() {
        match text[at] {
            b'{' => is_inside = true,
            b'}' => is_inside = false,
            b'\\' if is_inside => {
                while text.get(at + 1) == Some(&b' ') { at += 1 }
                let code = &text[at + 1..];
                if ["pos", "move", "org", "clip", "iclip"].iter().any(|own| code.starts_with(own.as_bytes())) { return false }
                let digit = |at: usize| code.get(at).is_some_and(u8::is_ascii_digit);
                if code.first() == Some(&b'a') {
                    let number = if code.get(1) == Some(&b'n') { 2 } else { 1 };
                    if digit(number) && (code[number] != b'2' || digit(number + 1)) { return false }
                }
                if code.len() > 1 && code[0] == b'p' && (b'1'..=b'9').contains(&code[1]) { return false }
            }
            _ => {}
        }
        at += 1;
    }
    true
}
/// How many lines a text has by itself.
fn own_lines(text: &[u8]) -> usize { 1 + text.windows(2).filter(|two| two == b"\\N").count() }
/// Whether somebody else says what comes now: "- Who?", ">> Who?" or "ANNA: Who?"
fn speaks_anew(text: &[u8]) -> bool {
    if ["-", "\u{2010}", "\u{2013}", "\u{2014}", ">>"].iter().any(|one| text.starts_with(one.as_bytes())) { return true }
    let mut letters = 0;
    for (at, letter) in text.iter().enumerate().take(32) {
        match letter {
            b':' => return letters > 1 && !text.get(at + 1).is_some_and(u8::is_ascii_digit),       // and not "AT 10:30"
            b'\\' | b'{' | b'a'..=b'z' => return false,
            b'A'..=b'Z' | 0x80.. => letters += 1,
            _ => {}
        }
    }
    false
}
/// Smaller, or with its own breaks taken out. What somebody else says keeps its break.
fn refitted(text: &[u8], style: &ass::Style, fit: &Fit) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 96);
    if fit.small < 1.0 {
        let share = |scale: f64| (100.0 * fit.small * if scale > 0.0 { scale } else { 1.0 }).round_ties_even() as i32;
        out.extend_from_slice(format!("{{\\fscx{}\\fscy{}\\bord{:.2}\\shad{:.2}}}", share(style.scale_x), share(style.scale_y), style.edge * fit.small,
            style.shadow * fit.small).as_bytes());
    }
    let mut at = 0;
    while at < text.len() {
        if fit.is_joined && text[at..].starts_with(b"\\N") {
            let mut next = at + 2;
            while text.get(next) == Some(&b'{') && let Some(end) = text[next..].iter().position(|letter| *letter == b'}') { next += end + 1 }
            while text.get(next) == Some(&b' ') { next += 1 }
            if !speaks_anew(&text[next..]) { if !matches!(out.last(), None | Some(b' ')) { out.push(b' ') } at += 2; continue }
        }
        out.push(text[at]);
        at += 1;
    }
    out
}

impl Track {
    /// Gives some of the lines other margins, and another text where they have to be smaller or break elsewhere.
    pub(crate) fn refit(&self, fitting: &Fitting, events: &mut [ass::Event], texts: &mut Vec<CString>) {
        let (fit, styles, raw) = (&fitting.fit, self.ass.styles(), self.ass.raw());
        for event in events {
            // The margins say how wide they may be. Below there is as little as the edge and the shadow need, so that much fits above.
            event.margin_down = fitting.below;
            event.margin_left = (((self.frame.w as f64 - fit.wide) / 2.0 * raw.across as f64 / fitting.across).round_ties_even() as i32).max(1);
            event.margin_right = event.margin_left;
            let Some(style) = styles.get(if self.is_plain { raw.default_style } else { event.style }.max(0) as usize) else { continue };
            if fit.small >= 1.0 && !fit.is_joined { continue }
            let text = ass::text(&refitted(self.ass.text(event), style, fit));
            event.text = text.as_ptr().cast_mut();
            texts.push(text);
        }
    }

    /// Finds out how the lines fit in, and puts them there.
    fn draw_loose(&mut self, which: &[usize], now: i64, is_fresh: bool, free: &Free) -> Option<Part> {
        let (frame, look) = (self.frame, self.look.clone());
        let raw = self.ass.raw();
        let down_by = raw.down.max(1) as f64;
        let first = &self.ass.events()[*which.first()?];
        let style = self.ass.styles().get(if self.is_plain { raw.default_style } else { first.style }.max(0) as usize)?;
        let (w, h) = (frame.w as f64, frame.h as f64);
        // As libass counts: the picture as large as it is without filling the screen.
        let (wide, tall) = (frame.wide().max(1.0), frame.high().max(1.0));
        let (across, down) = (w.min(h * wide / tall), h.min(w * tall / wide));
        let size = (style.size * down / down_by * if self.is_plain || matches!(look.force, Force::Size | Force::All) { look.style.scale } else { 1.0 })
            .max(0.01);
        // What reaches below the letters would be cut off at the edge of the screen before they are moved away from there.
        let below = (1.0 + size / down * down_by * (0.1 + (style.edge + style.shadow.abs() + 2.0 * style.blur) / style.size.max(1.0))).ceil() as i32;
        let foot = h - below as f64 * down / down_by;       // the lower edge of the lines that libass draws
        let room = Room::of(&frame, &look, free, size);
        let (high, half) = (room.bottom - room.top, free.x.min(1.0 - free.x) * w - room.gap);
        let (mut key, mut own) = (FIRST_PRINT, 0);
        for at in which {
            let text = self.ass.text(&self.ass.events()[*at]);
            key = crate::page::print_of(mixed(key, *at as u64 + 1), text);
            own += own_lines(text);
        }
        // Left, top and right of what there is to see, for finding out how it fits. Nothing is mixed for that.
        let measure = |images: &[ass::Image]| images.iter().fold(None, |b: Option<(i32, i32, i32)>, i| {
             let (x, y, r) = b.unwrap_or((i32::MAX, i32::MAX, 0)); Some((x.min(i.x), y.min(i.y), r.max(i.x + i.w as i32))) });
        let high_of = |top: i32, small: f64| ((foot - top as f64) / (size * small) - 0.2).ceil().max(1.0) * size * small;
        if is_fresh || key != self.fit.which {
            // A width of the viewer's own is for all of the text, so breaks that it brings don't count.
            let most_wide = if free.wide > 0.0 { room.widest.min(free.wide * w) } else { room.widest };
            self.fit = Fit { which: key, wide: (2.0 * half).min(most_wide).clamp((4.5 * size).min(room.widest), room.widest), small: 1.0,
                is_joined: free.wide > 0.0 };
            for round in 0..=40 {
                if is_fresh || round > 0 { for at in which { self.ass.forget_place(*at) } }
                let fitting = Fitting { fit: self.fit, across, below };
                let Some((left, top, right)) = self.with_images(which, now, Some(&fitting), measure) else { break };
                if round == 40 { break }
                let (broad, lines, fit) = ((right - left) as f64, high_of(top, self.fit.small), &mut self.fit);
                if !fit.is_joined && own > which.len() && fit.wide < room.widest && lines > (own as f64 + 0.5) * size { fit.is_joined = true; continue }
                // A line above the screen isn't there at all, so one that is this near to its edge may not be the first.
                if lines > high || (top as f64) < 0.75 * size * fit.small {
                    // Too many lines. First they get wider again, and only then smaller.
                    if fit.wide < room.widest { fit.wide = room.widest.min(fit.wide * 1.25) }
                    else if fit.small > 0.05 { fit.small = (fit.small * (high / lines).sqrt().clamp(0.6, 0.95)).max(0.05) }
                    else { break }
                } else if broad > room.widest + size * 0.2 && fit.small > 0.05 { fit.small = (fit.small * (room.widest / broad).clamp(0.6, 0.97)).max(0.05) }
                else { break }
            }
        }
        let fitting = Fitting { fit: self.fit, across, below };
        let before = self.parts[1].take();
        let mut part = self.render_some(which, now, Some(&fitting), before.as_ref())?;
        let [x0, y0, x1, y1] = part.bounds().map(f64::from);
        let (broad, tall, lines) = (x1 - x0, y1 - y0, high_of(y0 as i32, self.fit.small));
        // The box around letters, or their edge, is part of what has to fit. Lines stand on the same height whatever letters they have.
        let mut x = x0 + (room.middle_of(&frame, free, broad) - w / 2.0).round_ties_even();
        let mut y = y0 + (room.top_of(&frame, &look, free, lines) - (foot - lines)).round_ties_even();
        if tall <= h { y = y.clamp(0.0, h - tall) }
        if broad <= w { x = x.clamp(0.0, w - broad) }
        part.move_by((x - x0) as f32, (y - y0) as f32);
        Some(part)
    }

    pub(crate) fn draw_free(&mut self, which: &[usize], now: i64, is_fresh: bool) -> Vec<Part> {
        let Some(free) = self.look.style.free else { return Vec::new() };
        let (loose, fixed): (Vec<usize>, Vec<usize>) = which.iter().partition(|at| {
            let event = &self.ass.events()[**at];
            (self.is_plain || self.ass.styles().get(event.style.max(0) as usize).is_some_and(|style| style.alignment == 2))
                && is_loose(self.ass.text(event), self.ass.effect(event))
        });
        let before = self.parts[0].take();
        if !fixed.is_empty() { self.parts[0] = self.render_some(&fixed, now, None, before.as_ref()) }
        self.parts[1] = if loose.is_empty() { None } else { self.draw_loose(&loose, now, is_fresh, &free) };
        self.parts.iter().flatten().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_has_a_place_of_its_own_keeps_it() {
        for loose in ["Hello", "{\\i1}Hello", "{\\an2}Hello", "{\\a2}x", "{\\alpha&H80&}x", "\\pos",
            "{\\p0}x"] { assert!(is_loose(loose.as_bytes(), b""), "{loose}") }
        for fixed in ["{\\pos(1,2)}x", "{\\ move(1,2,3,4)}x", "{\\an8}x", "{\\a6}x", "{\\a10}x", "{\\p1}m 0 0",
            "{\\clip(1,2,3,4)}x"] { assert!(!is_loose(fixed.as_bytes(), b""), "{fixed}") }
        assert!(!is_loose(b"x", b"Banner;1"));
    }

    #[test]
    fn who_speaks() {
        for new in ["- Who?", ">> Who?", "ANNA: Who?", "\u{2013} Who?"] { assert!(speaks_anew(new.as_bytes()), "{new}") }
        for same in ["the storm", "AT 10:30", "Anna: who?", "A: x"] { assert!(!speaks_anew(same.as_bytes()), "{same}") }
    }
}
