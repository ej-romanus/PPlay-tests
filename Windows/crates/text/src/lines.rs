//! Breaks paragraphs into lines, makes them smaller until they fit, cuts off what doesn't, and puts every letter in its place.

use std::ops::Range;
use std::rc::Rc;

use pplay_draw::text::{Cut, Glyph, GlyphRun, Laid, Setting, Stroke};
use pplay_draw::{H, size};
use smallvec::SmallVec;

use crate::shape::{BREAK, LETTER, Paragraph, Piece, SPACE, Shaped};

/// What a width may be too large by, in points, before it is. Widths come back from pages rounded.
const SLACK: f64 = 0.01;

#[derive(Clone)]
pub struct Line {
    pub paragraph: usize,
    /// The pieces that are seen: before the sign for what was cut off, and after it.
    pub head: Range<usize>,
    pub tail: Range<usize>,
    /// Where the next line goes on. Between the end of what is seen and this are only spaces, if nothing was cut off.
    pub end: usize,
    /// That sign, with the style it has.
    pub ellipsis: Option<(u16, Rc<Paragraph>)>,
    /// At full size.
    pub width: f32,
    pub ascent: f64,
    pub descent: f64,
}

impl Line {
    fn new(paragraph: usize, head: Range<usize>, end: usize, width: f32) -> Line { Line { paragraph, tail: head.end..head.end, head, end, ellipsis: None, width, ascent: 0.0, descent: 0.0 } }
}

/// A text on its lines.
pub struct Arranged {
    pub lines: SmallVec<[Line; 2]>,
    /// How much smaller it got.
    pub shrink: f64,
    pub is_cut: bool,
}

/// One paragraph on lines no wider than `room`.
/// - `most`: no more lines than this in all.
/// - Returns: whether a word had to be broken.
fn break_up(paragraph: &Paragraph, number: usize, room: f32, most: usize, lines: &mut SmallVec<[Line; 2]>) -> bool {
    let (pieces, end) = (&paragraph.pieces, paragraph.end());
    let (mut from, mut has_broken) = (0, false);
    while lines.len() < most {
        let start = pieces[from].x;
        if pieces[end].x - start <= room { lines.push(Line::new(number, from..end, end, pieces[end].x - start)); break }
        // The first one that is too far to the right. Spaces may be.
        let mut over = from + pieces[from + 1..=end].partition_point(|next| next.x - start <= room);
        while over < end && pieces[over].flags & SPACE != 0 { over += 1; }
        if over >= end {
            let seen = pieces[paragraph.trimmed(from, end)].x - start;
            lines.push(Line::new(number, from..end, end, seen.max(room)));
            break;
        }
        let last = |flag: u8| (from + 1..=over).rev().find(|&place| pieces[place].flags & flag != 0);
        let to = last(BREAK).unwrap_or_else(|| {
            has_broken = true;
            last(LETTER).or_else(|| (over + 1..end).find(|&place| pieces[place].flags & LETTER != 0)).unwrap_or(end)
        });
        let seen = paragraph.trimmed(from, to);
        lines.push(Line::new(number, from..seen, to, pieces[seen].x - start));
        if to == end { break }
        from = to;
    }
    has_broken
}

/// As Apple does it: what is above a line's foot and what is below it are each a whole number of pixels, the nearest one.
fn whole(length: f64, shrink: f64, scale: f64) -> f64 { let by = shrink * scale; if by > 0.0 { (length * by).round() / by } else { length } }

/// - `scale`: pixels for each point.
fn measure(shaped: &Shaped, line: &mut Line, shrink: f64, scale: f64) {
    let paragraph = &shaped.paragraphs[line.paragraph];
    let mut add = |style: u16| {
        let style = &shaped.styles[style as usize];
        line.ascent = line.ascent.max(whole(style.ascent, shrink, scale));
        line.descent = line.descent.max(whole(style.descent, shrink, scale));
    };
    if shaped.styles.len() == 1 || paragraph.parts.is_empty() { return add(paragraph.style) }
    for range in [&line.head, &line.tail] {
        if range.is_empty() { continue }
        for part in paragraph.pieces[range.start].part..=paragraph.pieces[range.end - 1].part { add(paragraph.parts[part as usize].style); }
    }
    if let Some((style, _)) = &line.ellipsis { add(*style) }
    if line.head.is_empty() && line.tail.is_empty() && line.ellipsis.is_none() { add(paragraph.parts[paragraph.pieces[line.head.start].part as usize].style) }
}

/// How many of the lines have room, at least one.
fn fitting(lines: &[Line], gap: f64, shrink: f64, height: f64) -> usize {
    let mut all = -gap;
    for (number, line) in lines.iter().enumerate() {
        all += line.ascent + line.descent + gap;
        if all * shrink > height + SLACK { return number.max(1) }
    }
    lines.len()
}

pub fn arrange(shaped: &Shaped, setting: &Setting, width: Option<f64>, height: Option<f64>, scale: f64, mut dots: impl FnMut(u16) -> Rc<Paragraph>) -> Arranged {
    // Also no number at all counts as no limit.
    let limit = |limit: Option<f64>| limit.filter(|limit| !limit.is_nan()).map_or(f64::INFINITY, |limit| limit.max(0.0));
    let (width, height) = (limit(width), limit(height));
    let most = setting.lines.unwrap_or(usize::MAX).max(1);
    // One more than there may be shows that there are too many.
    let enough = most.saturating_add(1);
    let mut lines: SmallVec<[Line; 2]> = SmallVec::new();
    let room = |shrink: f64| ((width + SLACK) / shrink) as f32;
    let attempt = |shrink: f64, lines: &mut SmallVec<[Line; 2]>| {
        lines.clear();
        let mut has_broken = false;
        for (number, paragraph) in shaped.paragraphs.iter().enumerate() {
            if lines.len() >= enough { break }
            has_broken |= break_up(paragraph, number, room(shrink), enough, lines);
        }
        for line in lines.iter_mut() { measure(shaped, line, shrink, scale); }
        !has_broken && lines.len() <= most && fitting(lines, setting.line_gap, shrink, height) == lines.len()
            && (lines.len() > 1 || (lines[0].ascent + lines[0].descent) * shrink <= height + SLACK)
    };

    let mut shrink = 1.0;
    let least = if setting.least_scale > 0.0 { setting.least_scale.min(1.0) } else { 1.0 };
    if !attempt(1.0, &mut lines) && least < 1.0 {
        // In steps of a hundredth, the largest that fits. Smaller always fits better, so half of what is left is ruled out each time.
        let scale = |step: u32| (1.0 - step as f64 * 0.01).max(least);
        let (mut low, mut high) = (1, ((1.0 - least) / 0.01).ceil() as u32);
        while low < high {
            let middle = (low + high) / 2;
            if attempt(scale(middle), &mut lines) { high = middle } else { low = middle + 1 }
        }
        shrink = scale(low);
        attempt(shrink, &mut lines);
    }

    let stay = most.min(fitting(&lines, setting.line_gap, shrink, height));
    let is_cut = stay < lines.len();
    if is_cut {
        lines.truncate(stay);
        if let Some(line) = lines.last_mut() {
            cut(shaped, line, room(shrink), setting.cut, &mut dots);
            (line.ascent, line.descent) = (0.0, 0.0);
            measure(shaped, line, shrink, scale);
        }
    }
    Arranged { lines, shrink, is_cut }
}

/// Leaves out as much of what is left of a paragraph as it takes for one line, with the sign for it.
fn cut(shaped: &Shaped, line: &mut Line, room: f32, cut: Cut, dots: &mut impl FnMut(u16) -> Rc<Paragraph>) {
    let paragraph = &shaped.paragraphs[line.paragraph];
    let (from, end) = (line.head.start, paragraph.trimmed(line.head.start, paragraph.end()));
    let style = |piece: usize| paragraph.parts.get(paragraph.pieces[piece].part as usize).map_or(paragraph.style, |part| part.style);
    // The last place where a letter ends within so much room, and the first one from which the rest fits.
    let first = |room: f32| {
        let start = paragraph.pieces[from].x;
        let mut to = from + paragraph.pieces[from + 1..=end].partition_point(|next| next.x - start <= room);
        while to > from && !paragraph.is(to, LETTER) { to -= 1; }
        paragraph.trimmed(from, to)
    };
    let last = |room: f32, least: usize| {
        let stop = paragraph.pieces[end].x;
        let mut at = least + paragraph.pieces[least..end].partition_point(|piece| stop - piece.x > room);
        while at < end && (!paragraph.is(at, LETTER) || paragraph.is(at, SPACE)) { at += 1; }
        at
    };
    let (mut look, mut made) = (style(if cut == Cut::Head { end.max(from + 1) - 1 } else { from }.min(paragraph.end())), None);
    // The sign looks like what is beside it, and how much is beside it depends on how wide the sign is. Twice is enough.
    for _ in 0..2 {
        let sign = dots(look);
        let left = (room - sign.width(0, sign.end())).max(0.0);
        let (head, tail) = match cut {
            Cut::Tail => (from..first(left), end..end),
            Cut::Head => (from..from, last(left, from)..end),
            Cut::Middle if paragraph.width(from, end) <= left => (from..end, end..end),
            Cut::Middle => {
                let head = from..first(left / 2.0);
                let tail = last(left - paragraph.width(from, head.end), head.end)..end;
                (head, tail)
            }
        };
        let beside = if !head.is_empty() { style(head.end - 1) } else if !tail.is_empty() { style(tail.start) } else { look };
        line.width = paragraph.width(head.start, head.end) + paragraph.width(tail.start, tail.end) + sign.width(0, sign.end());
        (line.head, line.tail) = (head, tail);
        made = Some((look, sign));
        if beside == look { break }
        look = beside;
    }
    line.ellipsis = made;
}

/// A row of pieces that are beside each other on the screen too.
pub struct Stretch<'a> { pub paragraph: &'a Paragraph, pub pieces: Range<usize>, pub part: usize, pub level: u8, /// In the text, rather than the sign for what was cut off.
    pub is_text: bool }

/// A line from left to right.
/// - `is_whole`: with the spaces at its end, which nobody sees.
pub fn stretches<'a>(shaped: &'a Shaped, line: &'a Line, is_whole: bool) -> SmallVec<[Stretch<'a>; 4]> {
    let paragraph = &shaped.paragraphs[line.paragraph];
    let mut all: SmallVec<[Stretch; 4]> = SmallVec::new();
    let mut add = |paragraph: &'a Paragraph, range: Range<usize>, level: Option<u8>| {
        let mut from = range.start;
        while from < range.end {
            let part = paragraph.pieces[from].part as usize;
            let to = paragraph.parts.get(part + 1).map_or(range.end, |next| range.end.min(next.from as usize));
            all.push(Stretch { paragraph, pieces: from..to, part, level: level.unwrap_or(paragraph.parts[part].level), is_text: level.is_none() });
            from = to;
        }
    };
    let head = if is_whole && line.ellipsis.is_none() { line.head.start..line.end } else { line.head.clone() };
    add(paragraph, head, None);
    if let Some((_, sign)) = &line.ellipsis { add(sign, 0..sign.end(), Some(paragraph.level)); }
    add(paragraph, line.tail.clone(), None);
    if paragraph.is_mixed {
        // As Unicode's rule L2 says: from the highest level to the lowest odd one, turn around every row of at least that level.
        let (highest, lowest) = all.iter().fold((0, u8::MAX), |(highest, lowest), one| (one.level.max(highest), if one.level % 2 == 1 { one.level.min(lowest) } else { lowest }));
        for level in (lowest..=highest).rev() {
            let mut from = 0;
            while from < all.len() {
                let to = from + all[from..].iter().take_while(|one| one.level >= level).count();
                all[from..to].reverse();
                from = to + 1;
            }
        }
    }
    all
}

pub fn up(length: f64, scale: f64) -> f64 { (length * scale - 0.002).ceil().max(0.0) / scale }

/// Where a line begins within the whole width.
pub fn lead(align: H, width: f64, line: f64) -> f64 { match align { H::Leading => 0.0, H::Center => (width - line) / 2.0, H::Trailing => width - line } }

impl Arranged {
    pub fn widest(&self) -> f64 { self.lines.iter().fold(0.0_f32, |widest, line| widest.max(line.width)) as f64 * self.shrink }

    /// What a page draws.
    pub fn place(&self, shaped: &Shaped, setting: &Setting, scale: f64) -> Laid {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let (shrink, gap) = (self.shrink, setting.line_gap * self.shrink);
        let base = (whole(shaped.styles[0].ascent, shrink, scale) + whole(shaped.styles[0].descent, shrink, scale)) * shrink;
        let kept = if setting.keeps_lines { setting.lines.map_or(0.0, |lines| base * lines as f64 + gap * lines.saturating_sub(1) as f64) } else { 0.0 };
        if shaped.is_empty() { return Laid { size: size(0.0, up(kept, scale)), first_baseline: 0.0, last_baseline: 0.0, runs: vec![], strokes: vec![], is_cut: false, line_count: 0 } }

        let width = up(self.widest(), scale);
        let mut runs: SmallVec<[GlyphRun; 4]> = SmallVec::new();
        let mut strokes: Vec<Stroke> = Vec::new();
        let (mut top, mut first, mut last) = (0.0, 0.0, 0.0);
        for (number, line) in self.lines.iter().enumerate() {
            last = top + line.ascent * shrink;
            if number == 0 { first = last; }
            let mut x = lead(setting.align, width, line.width as f64 * shrink) as f32;
            for stretch in stretches(shaped, line, false) {
                x = self.draw(shaped, &stretch, x, last, &mut runs, &mut strokes);
            }
            top += (line.ascent + line.descent) * shrink + gap;
        }
        runs.retain(|run| !run.glyphs.is_empty());
        Laid {
            size: size(width, up((top - gap).max(kept), scale)), first_baseline: first, last_baseline: last, runs: runs.into_iter().map(Rc::new).collect(), strokes, is_cut: self.is_cut,
            line_count: self.lines.len(),
        }
    }

    /// - Returns: where the next one begins.
    fn draw(&self, shaped: &Shaped, stretch: &Stretch, x: f32, baseline: f64, runs: &mut SmallVec<[GlyphRun; 4]>, strokes: &mut Vec<Stroke>) -> f32 {
        let Stretch { paragraph, pieces, part, level, .. } = stretch;
        let (shrink, baseline_) = (self.shrink as f32, baseline as f32);
        let part = &paragraph.parts[*part];
        let style = &shaped.styles[part.style as usize];
        let row = &paragraph.pieces[pieces.start..pieces.end + 1];
        let (start, stop) = (row[0].x, row[row.len() - 1].x);
        let next = x + (stop - start) * shrink;

        let (count, size) = ((row[row.len() - 1].glyphs - row[0].glyphs) as usize, (style.size * self.shrink) as f32);
        if count > 0 {
            // Lines that look alike are one row of letters for the renderer, which then has less to change between them.
            let same = |run: &GlyphRun| run.font.id == part.font.file.id && run.size == size && run.color == style.color;
            let place = runs.iter().position(same).unwrap_or_else(|| {
                let all = if shaped.paragraphs.len() == 1 && paragraph.parts.len() == 1 { paragraph.glyphs.len() + 1 } else { count };
                runs.push(GlyphRun {
                    font: part.font.file.clone(), size, glyphs: Vec::with_capacity(all.min(if self.is_cut { count * self.lines.len() + 8 } else { all })), color: style.color,
                    bolder: (part.font.bolder * style.size * self.shrink) as f32, leans: part.font.leans, is_colored: part.font.is_colored,
                });
                runs.len() - 1
            });
            let glyphs = &mut runs[place].glyphs;
            let is_turned = level % 2 == 1;
            for pair in row.windows(2) {
                let [piece, after]: [Piece; 2] = [pair[0], pair[1]];
                let left = x + if is_turned { stop - after.x } else { piece.x - start } * shrink;
                for glyph in &paragraph.glyphs[piece.glyphs as usize..after.glyphs as usize] {
                    glyphs.push(Glyph { id: glyph.id, x: left + glyph.x * shrink, y: baseline_ + glyph.y * shrink });
                }
            }
        }

        for (is_on, (below, thickness)) in [(style.underline, style.font.underline), (style.strike, style.font.strike)] {
            if !is_on { continue }
            let full = style.size * self.shrink;
            let (y, thickness) = ((baseline + below * full) as f32, (thickness * full) as f32);
            match strokes.iter_mut().rev().take(2).find(|last| last.y == y && last.thickness == thickness && last.color == style.color && (last.x + last.width - x).abs() < 0.01) {
                Some(last) => last.width = next - last.x,
                None => strokes.push(Stroke { x, y, width: next - x, thickness, color: style.color }),
            }
        }
        next
    }
}
