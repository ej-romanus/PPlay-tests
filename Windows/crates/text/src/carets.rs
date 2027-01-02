//! What a text field asks of its text: where the caret stands, what a click meant, what a selection looks like, and where letters and
//! words begin. All places in the text are bytes of [`pplay_draw::text::Words::string`].

use std::ops::Range;

use pplay_draw::{Point, Rect, rect};
use pplay_draw::text::Setting;

use crate::lines::{Arranged, lead, stretches, up};
use crate::shape::{JOINED, SPACE, Shaped, WORD};

/// One letter as a reader counts them: it may be several bytes, and more than one sign.
struct Letter {
    byte: usize,
    /// Its side where one begins to read it, and the other one.
    from: f32,
    to: f32,
    /// A word begins here, or a comma, but not a space.
    is_word: bool,
    is_space: bool,
}

struct Row { bytes: Range<usize>, letters: Range<usize>, /// Where its caret is when it has no letters.
    start: f32, y: f64, height: f64 }

/// A text on its lines, with a place for every letter.
pub struct Carets { letters: Vec<Letter>, rows: Vec<Row>, length: usize }

impl Carets {
    pub(crate) fn new(shaped: &Shaped, arranged: &Arranged, setting: &Setting, scale: f64) -> Carets {
        let shrink = arranged.shrink;
        let width = up(arranged.widest(), if scale > 0.0 { scale } else { 1.0 });
        let mut letters: Vec<Letter> = Vec::new();
        let mut rows = Vec::with_capacity(arranged.lines.len());
        let mut y = 0.0;
        for line in &arranged.lines {
            let paragraph = &shaped.paragraphs[line.paragraph];
            let begin = letters.len();
            let all = stretches(shaped, line, true);
            let whole: f32 = all.iter().map(|one| one.paragraph.width(one.pieces.start, one.pieces.end)).sum();
            let start = lead(setting.align, width, line.width as f64 * shrink) as f32;
            // Spaces that hang over the end of a line hang over at its left where one reads to the left.
            let mut x = if paragraph.level % 2 == 1 { start - ((whole - line.width) * shrink as f32).max(0.0) } else { start };
            for stretch in &all {
                let row = &paragraph.pieces;
                let (pieces, is_turned) = (&stretch.pieces, stretch.level % 2 == 1);
                let wide = stretch.paragraph.width(pieces.start, pieces.end) * shrink as f32;
                if stretch.is_text {
                    for piece in pieces.clone() {
                        let [near, far] = [piece, piece + 1].map(|place| (row[place].x - row[pieces.start].x) * shrink as f32).map(|along| if is_turned { x + wide - along } else { x + along });
                        // Several letters in one drawing share its width evenly.
                        let others = if row[piece].flags & JOINED != 0 { &paragraph.inner[paragraph.inner.partition_point(|inner| (inner.0 as usize) < piece)..] } else { &[] };
                        let others = others.iter().take_while(|inner| inner.0 as usize == piece).map(|inner| inner.1);
                        let count = others.clone().count() + 1;
                        let step = (far - near) / count as f32;
                        for (number, byte) in std::iter::once(row[piece].byte).chain(others).enumerate() {
                            let (flags, byte) = (row[piece].flags, shaped.origin(byte) as usize);
                            let from = near + step * number as f32;
                            let is_first = number == 0;
                            let is_letter = !is_first || flags & crate::shape::LETTER != 0;
                            // What isn't a letter of its own belongs to the one before it.
                            if let Some(last) = letters[begin..].last_mut().filter(|last| !is_letter || last.byte == byte) { last.to = from + step; continue }
                            letters.push(Letter { byte, from, to: from + step, is_word: is_first && flags & WORD != 0 && flags & SPACE == 0, is_space: flags & SPACE != 0 });
                        }
                    }
                }
                x += wide;
            }
            letters[begin..].sort_by_key(|letter| letter.byte);
            let bytes = shaped.origin(paragraph.pieces[line.head.start].byte) as usize..shaped.origin(paragraph.pieces[line.end].byte) as usize;
            let height = (line.ascent + line.descent) * shrink;
            rows.push(Row { bytes, letters: begin..letters.len(), start, y, height });
            y += height + setting.line_gap * shrink;
        }
        Carets { letters, rows, length: shaped.length as usize }
    }

    /// For a machine without any font.
    pub(crate) fn nothing(height: f64) -> Carets { Carets { letters: vec![], rows: vec![Row { bytes: 0..0, letters: 0..0, start: 0.0, y: 0.0, height }], length: 0 } }

    fn row(&self, index: usize) -> &Row { &self.rows[self.rows.partition_point(|row| row.bytes.start <= index).max(1) - 1] }

    /// Where the caret stands before a letter, as a box without width, as high as its line.
    pub fn caret(&self, index: usize) -> Rect {
        let row = self.row(index);
        let letters = &self.letters[row.letters.clone()];
        let x = letters.iter().find(|letter| letter.byte >= index).map(|letter| letter.from).or(letters.last().map(|letter| letter.to)).unwrap_or(row.start);
        rect(x as f64, row.y, 0.0, row.height)
    }

    /// The place in the text that is nearest to a point.
    pub fn index(&self, at: Point) -> usize {
        let row = &self.rows[self.rows.partition_point(|row| row.y <= at.y).max(1) - 1];
        let letters = &self.letters[row.letters.clone()];
        let x = at.x as f32;
        let away = |letter: &Letter| { let (left, right) = (letter.from.min(letter.to), letter.from.max(letter.to)); (left - x).max(x - right).max(0.0) };
        let Some((number, letter)) = letters.iter().enumerate().min_by(|one, other| away(one.1).total_cmp(&away(other.1))) else { return row.bytes.start };
        if (x - letter.from).abs() <= (x - letter.to).abs() { return letter.byte }
        match letters.get(number + 1) {
            Some(next) => next.byte,
            // The end of a line in the middle of a paragraph is the start of the next one. The place before the last space is still on this one.
            None if letter.is_space && self.rows.iter().any(|next| next.bytes.start == row.bytes.end && next.y > row.y) => letter.byte,
            None => row.bytes.end,
        }
    }

    /// What is behind a part of the text that is selected: one box for each line, or more where the text runs both ways.
    pub fn rects(&self, range: Range<usize>) -> Vec<Rect> {
        let mut all: Vec<Rect> = Vec::new();
        for row in &self.rows {
            if row.bytes.start >= range.end || row.bytes.end <= range.start { continue }
            let begin = all.len();
            for letter in self.letters[row.letters.clone()].iter().filter(|letter| range.contains(&letter.byte)) {
                let (left, right) = (letter.from.min(letter.to) as f64, letter.from.max(letter.to) as f64);
                match all[begin..].last_mut() {
                    Some(last) if (last.max_x() - left).abs() < 0.01 => last.w = right - last.x,
                    Some(last) if (last.x - right).abs() < 0.01 => { last.w += last.x - left; last.x = left }
                    _ => all.push(rect(left, row.y, right - left, row.height)),
                }
            }
        }
        all
    }

    /// The place after the letter at `index`.
    pub fn next(&self, index: usize) -> usize {
        let place = self.letters.partition_point(|letter| letter.byte <= index);
        let next = self.letters.get(place).map_or(self.length, |letter| letter.byte);
        // A new line is a letter too, though it has no place.
        self.rows.iter().map(|row| row.bytes.end).find(|&end| end > index && end < next).unwrap_or(next)
    }

    /// The place before the letter that ends at `index`.
    pub fn previous(&self, index: usize) -> usize {
        let place = self.letters.partition_point(|letter| letter.byte < index);
        let last = if place == 0 { 0 } else { self.letters[place - 1].byte };
        self.rows.iter().map(|row| row.bytes.end).filter(|&end| end < index).max().unwrap_or(0).max(last)
    }

    /// Where the next word begins, as Windows goes with the control key.
    pub fn next_word(&self, index: usize) -> usize { self.letters.iter().find(|letter| letter.is_word && letter.byte > index).map_or(self.length, |letter| letter.byte) }
    /// Where this word began, or the one before it.
    pub fn previous_word(&self, index: usize) -> usize { self.letters.iter().rev().find(|letter| letter.is_word && letter.byte < index).map_or(0, |letter| letter.byte) }

    /// The word at a place, for a double click: without the spaces around it, or those alone.
    pub fn word(&self, index: usize) -> Range<usize> {
        let row = self.row(index);
        let letters = &self.letters[row.letters.clone()];
        let Some(at) = letters.partition_point(|letter| letter.byte <= index).checked_sub(1) else { return index..index };
        let is_space = letters[at].is_space;
        let from = (0..=at).rev().find(|&place| if is_space { place == 0 || !letters[place - 1].is_space } else { letters[place].is_word }).unwrap_or(0);
        let to = letters[at + 1..].iter().find(|letter| letter.is_space != is_space || letter.is_word).map_or(row.bytes.end, |letter| letter.byte);
        letters[from].byte..to
    }

    /// The line that a place is on, for the keys that go to its start and its end.
    pub fn line(&self, index: usize) -> Range<usize> {
        let row = self.row(index);
        let goes_on = self.rows.iter().any(|next| next.bytes.start == row.bytes.end && next.y > row.y);
        let last = self.letters[row.letters.clone()].last().filter(|letter| goes_on && letter.is_space);
        row.bytes.start..last.map_or(row.bytes.end, |letter| letter.byte)
    }

    pub fn line_count(&self) -> usize { self.rows.len() }
}
