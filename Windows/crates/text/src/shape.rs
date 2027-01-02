//! Turns words into letters in a row, one endless line for each paragraph. Nothing in here knows how wide a page is, so another width,
//! another scale or a smaller size need none of this again.

use std::cell::RefCell;
use std::rc::Rc;

use fontique::Language;
use parlance::{FontFeature, Tag};
use parley_engine::itemize::Item;
use parley_engine::shape::Whitespace;
use parley_engine::{Analysis, AnalysisDataSources, AnalysisOptions, Analyzer, ShapeOptions, ShapedText, Shaper};
use pplay_draw::text::{Font, Glyph, Words};
use pplay_draw::Color;

use crate::fonts::{Fonts, Loaded, Picker};

/// Everything in here has its full size. What makes a text smaller multiplies these numbers.
pub struct Style {
    pub font: Rc<Loaded>,
    pub size: f64,
    pub ascent: f64,
    pub descent: f64,
    pub tracking: f32,
    pub even_digits: bool,
    pub color: Option<Color>,
    pub underline: bool,
    pub strike: bool,
}

/// Letters beside each other that have one font, one style and one direction.
pub struct Part { pub font: Rc<Loaded>, pub style: u16, pub level: u8, /// Its first piece.
    pub from: u32 }

/// The smallest part of a text that has a place of its own: mostly one letter.
#[derive(Clone, Copy)]
pub struct Piece {
    /// Where it begins, with everything before it in the order in which one reads on one line.
    pub x: f32,
    /// Its place in [`Shaped::text`].
    pub byte: u32,
    /// Where its glyphs begin. They end where the next one's begin.
    pub glyphs: u32,
    pub part: u16,
    pub flags: u8,
}

/// A line may end before it.
pub const BREAK: u8 = 1;
/// A letter begins here, as a reader counts them.
pub const LETTER: u8 = 2;
/// A word begins here, or what is between two words.
pub const WORD: u8 = 4;
pub const SPACE: u8 = 8;
/// More than one letter, drawn as one. Where the others begin is in [`Paragraph::inner`].
pub const JOINED: u8 = 16;

pub struct Paragraph {
    /// With one more at the end, which stands for the end.
    pub pieces: Vec<Piece>,
    /// Each from the left side of its piece.
    pub glyphs: Vec<Glyph>,
    pub parts: Vec<Part>,
    /// Letters that begin within a piece: the piece, and the place in the text.
    pub inner: Vec<(u32, u32)>,
    /// Even for one that is read from left to right.
    pub level: u8,
    /// Some of it is read from right to left.
    pub is_mixed: bool,
    /// For its height when it is empty.
    pub style: u16,
}

impl Paragraph {
    pub fn end(&self) -> usize { self.pieces.len() - 1 }
    pub fn is(&self, piece: usize, flag: u8) -> bool { self.pieces[piece].flags & flag != 0 }
    pub fn width(&self, from: usize, to: usize) -> f32 { self.pieces[to].x - self.pieces[from].x }
    /// Without the spaces at the end.
    pub fn trimmed(&self, from: usize, mut to: usize) -> usize {
        while to > from && self.is(to - 1, SPACE) { to -= 1; }
        to
    }
}

pub struct Shaped {
    pub styles: Vec<Style>,
    pub paragraphs: Vec<Paragraph>,
    /// How long the words are, as they were given.
    pub length: u32,
    /// For each byte of the text as it is shown, where it comes from in the words. `None` where that is the same.
    pub origins: Option<Box<[u32]>>,
    /// The sign for what was left out, in the styles that needed one.
    ellipses: RefCell<Vec<(u16, Rc<Paragraph>)>>,
    /// For those.
    own: Vec<usize>,
}

impl Shaped {
    pub fn origin(&self, byte: u32) -> u32 { self.origins.as_ref().map_or(byte, |all| all.get(byte as usize).copied().unwrap_or(self.length)) }
    pub fn is_empty(&self) -> bool { self.length == 0 }
}

const EVEN_DIGITS: FontFeature = FontFeature::new(Tag::new(b"tnum"), 1);
/// Letters that stand apart don't join, as in CSS and on a Mac.
const APART: [FontFeature; 4] = [FontFeature::new(Tag::new(b"liga"), 0), FontFeature::new(Tag::new(b"clig"), 0), FontFeature::new(Tag::new(b"dlig"), 0), FontFeature::new(Tag::new(b"hlig"), 0)];
const APART_AND_EVEN: [FontFeature; 5] = [APART[0], APART[1], APART[2], APART[3], EVEN_DIGITS];

fn features(style: &Style) -> &'static [FontFeature] {
    match (style.tracking != 0.0, style.even_digits) { (false, false) => &[], (false, true) => &[EVEN_DIGITS], (true, false) => &APART, (true, true) => &APART_AND_EVEN }
}

/// Makes paragraphs. Keeps its tools, and the room they needed.
#[derive(Default)]
pub struct Shaping {
    analyzer: Analyzer,
    analysis: Analysis,
    shaper: Shaper,
    out: ShapedText,
    text: String,
    /// The style of each letter.
    styles: Vec<u16>,
    origins: Vec<u32>,
}

impl Shaping {
    /// - `font`: for the parts that have none of their own.
    /// - Returns: `None` when there is no font at all.
    pub fn shape(&mut self, fonts: &mut Fonts, words: &Words, font: &Font, capitals: bool) -> Option<Shaped> {
        let mut styles: Vec<Style> = Vec::with_capacity(words.0.len());
        let mut own: Vec<usize> = Vec::with_capacity(words.0.len());
        self.text.clear(); self.styles.clear(); self.origins.clear();
        let mut length = 0;
        for run in words.0.iter() {
            // An empty one only matters where there is nothing else.
            if run.text.is_empty() && !(words.0.len() == 1) { continue }
            let font = run.font.as_ref().unwrap_or(font);
            let (number, style) = style(fonts, font, run)?;
            let place = styles.len().min(u16::MAX as usize - 1) as u16;
            if styles.len() <= place as usize { styles.push(style); own.push(number); }
            if capitals {
                for (at, letter) in run.text.char_indices() {
                    for large in letter.to_uppercase() {
                        self.text.push(large);
                        self.styles.push(place);
                        self.origins.extend(std::iter::repeat_n(length + at as u32, large.len_utf8()));
                    }
                }
            } else {
                self.text.push_str(&run.text);
                self.styles.extend(run.text.chars().map(|_| place));
            }
            length += run.text.len() as u32;
        }
        if styles.is_empty() {
            let (number, style) = style(fonts, font, &Default::default())?;
            styles.push(style); own.push(number);
        }

        let (text, letter_styles) = (std::mem::take(&mut self.text), std::mem::take(&mut self.styles));
        let mut paragraphs = Vec::with_capacity(1);
        let (mut from, mut letter) = (0, 0);
        loop {
            let rest = &text[from..];
            let (long, gap) = paragraph_end(rest);
            let count = if gap == 0 { letter_styles.len() - letter } else { rest[..long].chars().count() };
            let style = letter_styles.get(letter).or(letter_styles.last()).copied().unwrap_or(0);
            paragraphs.push(self.paragraph(fonts, &rest[..long], &letter_styles[letter..letter + count], from as u32, &styles, &own, style));
            if gap == 0 { break }
            letter += count + rest[long..long + gap].chars().count();
            from += long + gap;
        }
        (self.text, self.styles) = (text, letter_styles);
        // Capitals that are as long as the small letters need no list.
        let origins = (capitals && self.origins.iter().enumerate().any(|(place, origin)| self.text.is_char_boundary(place) && *origin as usize != place)).then(|| self.origins.as_slice().into());
        Some(Shaped { styles, paragraphs, length, origins, ellipses: RefCell::default(), own })
    }

    /// The three dots in one of a text's styles.
    pub fn ellipsis(&mut self, fonts: &mut Fonts, shaped: &Shaped, style: u16) -> Rc<Paragraph> {
        if let Some(known) = shaped.ellipses.borrow().iter().find(|one| one.0 == style) { return known.1.clone() }
        let text = if shaped.styles[style as usize].font.has('…') { "…" } else { "..." };
        let made = Rc::new(self.paragraph(fonts, text, &[style; 3][..text.chars().count()], 0, &shaped.styles, &shaped.own, style));
        shaped.ellipses.borrow_mut().push((style, made.clone()));
        made
    }

    #[allow(clippy::too_many_arguments)]
    fn paragraph(&mut self, fonts: &mut Fonts, text: &str, letter_styles: &[u16], start: u32, styles: &[Style], own: &[usize], style: u16) -> Paragraph {
        let end = Piece { x: 0.0, byte: start + text.len() as u32, glyphs: 0, part: 0, flags: BREAK | LETTER | WORD };
        if text.is_empty() { return Paragraph { pieces: vec![end], glyphs: vec![], parts: vec![], inner: vec![], level: 0, is_mixed: false, style } }

        self.analyzer.analyze(text, &AnalysisOptions::default(), &mut self.analysis, &AnalysisDataSources::default());
        let language = language(fonts, text);
        let count = letter_styles.len();
        let mut from = 0;
        let items = std::iter::from_fn(|| {
            if from == count { return None }
            let first = &styles[letter_styles[from] as usize];
            let same = |number: &u16| { let style = &styles[*number as usize]; style.size == first.size && style.tracking == first.tracking && style.even_digits == first.even_digits };
            from = letter_styles[from..].iter().position(|number| !same(number)).map_or(count, |more| from + more);
            let size = first.size as f32;
            Some(Item { char_end: from as u32, options: ShapeOptions { font_size: size, point_size: size, language, features: features(first), variations: &[] } })
        });
        self.shaper.shape_text(text, &self.analysis, letter_styles, items, Picker { fonts, own }, false, &mut self.out);

        let out = &self.out;
        let letters = out.characters();
        let mut made = Paragraph {
            pieces: Vec::with_capacity(out.shaped_clusters().len() + 1), glyphs: Vec::with_capacity(out.shaped_clusters().len() + out.glyphs().len()), parts: Vec::with_capacity(out.runs().len()), inner: vec![],
            level: self.analysis.paragraph_level().to_u8(), is_mixed: !self.analysis.bidi_levels().is_empty(), style,
        };
        let mut x = 0.0_f32;
        for run in out.runs() {
            let joins = run.script.is_cursive();
            let mut last = None;
            for cluster in &out.shaped_clusters()[run.shaped_clusters_range.start as usize..run.shaped_clusters_range.end as usize] {
                let style = &styles[cluster.style_index as usize];
                if last != Some(cluster.style_index) {
                    last = Some(cluster.style_index);
                    let font = fonts.chosen(&out.fonts()[run.font_index], own[cluster.style_index as usize]).unwrap_or(&style.font).clone();
                    made.parts.push(Part { font, style: cluster.style_index, level: run.bidi_level.to_u8(), from: made.pieces.len() as u32 });
                }
                let part = made.parts.len() - 1;
                let range = cluster.chars_range();
                let first = &letters[range.start as usize];
                let byte = first.text_byte_start as usize;
                let is_space = !matches!(first.whitespace, Whitespace::None | Whitespace::NoBreakSpace);
                let mut flags = 0;
                if cluster.is_soft_wrap_opportunity_before() { flags |= BREAK }
                if first.grapheme_start { flags |= LETTER }
                if first.flags.is_word_boundary() { flags |= WORD }
                if is_space { flags |= SPACE }
                for letter in &letters[range.start as usize + 1..range.end as usize] {
                    if letter.grapheme_start { flags |= JOINED; made.inner.push((made.pieces.len() as u32, start + letter.text_byte_start)) }
                }
                let mut width = cluster.advance;
                let glyphs = made.glyphs.len();
                made.pieces.push(Piece { x, byte: start + byte as u32, glyphs: glyphs as u32, part: part as u16, flags });
                let only = text.as_bytes()[byte];
                if only == b'\t' { width = 28.0 }
                else if only < 32 || only == 127 || first.whitespace == Whitespace::ControlWhitespace { width = 0.0 }
                else if first.whitespace == Whitespace::None {
                    if cluster.has_inline_glyph() { made.glyphs.push(Glyph { id: cluster.glyph_offset, x: 0.0, y: 0.0 }); }
                    else {
                        let mut within = 0.0;
                        let from = cluster.glyph_offset as usize;
                        for glyph in &out.glyphs()[from..from + cluster.glyph_len() as usize] {
                            made.glyphs.push(Glyph { id: glyph.id, x: within + glyph.x, y: glyph.y });
                            within += glyph.advance;
                        }
                    }
                    if style.even_digits && only.is_ascii_digit() && range.len() == 1 && let Some(widest) = made.parts[part].font.digit {
                        let widest = widest * style.size as f32;
                        for glyph in &mut made.glyphs[glyphs..] { glyph.x += (widest - width) / 2.0; }
                        width = widest;
                    }
                }
                if style.tracking != 0.0 && !joins && width != 0.0 { width += style.tracking }
                x += width;
            }
        }
        let last = made.parts.len().saturating_sub(1) as u16;
        made.pieces.push(Piece { x, glyphs: made.glyphs.len() as u32, part: last, ..end });
        // The first one always begins something.
        made.pieces[0].flags |= LETTER | WORD;
        made
    }
}

fn style(fonts: &mut Fonts, font: &Font, run: &pplay_draw::text::Run) -> Option<(usize, Style)> {
    let number = fonts.face(&font.face, font.italic)?;
    let loaded = fonts.get(number).clone();
    let size = if font.size.is_finite() { font.size.clamp(0.01, 10_000.0) } else { 17.0 };
    let (ascent, descent) = (loaded.ascent * size, loaded.descent * size);
    Some((number, Style { font: loaded, size, ascent, descent, tracking: font.tracking as f32, even_digits: font.even_digits, color: run.color, underline: run.underline, strike: run.strike }))
}

/// Where the first paragraph ends, and how long the sign is that ends it: 0 at the end of the text.
fn paragraph_end(text: &str) -> (usize, usize) {
    let bytes = text.as_bytes();
    for (place, &byte) in bytes.iter().enumerate() {
        match byte {
            b'\n' => return (place, 1),
            b'\r' => return (place, if bytes.get(place + 1) == Some(&b'\n') { 2 } else { 1 }),
            // U+2028 and U+2029.
            0xE2 if matches!(bytes.get(place + 1..place + 3), Some([0x80, 0xA8 | 0xA9])) => return (place, 3),
            _ => {}
        }
    }
    (bytes.len(), 0)
}

/// Chinese, Japanese and Korean share signs that each writes a little differently. Syllables of Japanese or Korean tell which it is.
/// Otherwise it is the app's language, if it is one of them, or what the system prefers.
fn language(fonts: &Fonts, text: &str) -> Option<Language> {
    if text.is_ascii() { return fonts.language }
    for letter in text.chars() {
        match letter as u32 {
            0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F => return Language::parse("ja").ok(),
            0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => return Language::parse("ko").ok(),
            _ => {}
        }
    }
    fonts.language
}
