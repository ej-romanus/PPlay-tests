//! One track of subtitles that are words: plain ones or styled ones. What `smpv_subs` is in MediaBridge.c, where it holds lines.

use std::collections::HashSet;
use std::ffi::CString;
use std::rc::Rc;
use std::sync::Arc;

use pplay_reel::ff::{CodecId, Parameters, ffi::AVCodecID};

use crate::ass::{self, Library, Renderer, empty_style, force};
use crate::decode::Decoder;
use crate::letters::{after_commas, as_utf8, is_utf8, only_said, only_words, plain_words};
use crate::limits::{Limits, tamed};
use crate::look::{Around, Force, Look, WordsScreen};
use crate::motion::{self, Span};
use crate::mp4::{Boxed, Line, Reader};
use crate::page::Part;
use crate::spoken::{self, SpokenStyle};

const PLAIN_HEADER: &[u8] = b"[Script Info]\nScriptType: v4.00+\nPlayResX: 384\nPlayResY: 288\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\n\
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing,
    Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
Style: Default,Arial,16,&Hffffff,&Hffffff,&H0,&H0,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1\n\n[Events]\n\
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

/// How a track is opened. Another one has to be opened for another of these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plain { /// Throws a styled track's own look away.
    pub is_plain: bool, /// Plain lines only have what is said, without sounds and names.
    pub is_quiet: bool }

/// The screen as libass counts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Frame { pub w: i32, pub h: i32, pub top: i32, pub bottom: i32, pub left: i32, pub right: i32, pub film: (i32, i32) }
impl Frame {
    pub fn of(screen: &WordsScreen) -> Frame {
        let round = |value: f64| value.round_ties_even() as i32;
        let (w, h, [x, y, wide, high]) = (screen.size.0 as i32, screen.size.1 as i32, screen.picture);
        let (left, top) = (round(x), round(y));
        Frame { w, h, left, top, right: w - left - round(wide), bottom: h - top - round(high), film: (screen.film.0 as i32, screen.film.1 as i32) }
    }
    pub fn wide(&self) -> f64 { (self.w - self.left - self.right) as f64 }
    pub fn high(&self) -> f64 { (self.h - self.top - self.bottom) as f64 }
}

/// What shows at a moment, and from when to when it is the same.
#[derive(Clone, Default)]
pub(crate) struct Drawn { pub parts: Vec<Part>, pub from: i64, pub to: i64, /// It changes all the time between those.
    pub moves: bool }

/// From when to when somebody says something.
#[derive(Clone)]
pub(crate) struct Text { pub start: i64, pub end: i64, pub text: Arc<[u8]> }

#[derive(Clone, Copy)]
struct Times { start: i64, end: i64 }
impl Times { fn has(&self, now: i64) -> bool { self.start <= now && now < self.end } }

pub(crate) struct Track {
    is_styled: bool,
    /// Drawn in the viewer's look.
    pub(crate) is_plain: bool,
    is_quiet: bool,
    decoder: Decoder,
    /// Of a kind that only MP4s have. What it gives are plain lines for `decoder`.
    boxed: Option<Reader>,
    /// What came of captions so far, in order. What they say depends on what was before.
    captions: Vec<(i64, i64, Arc<[u8]>)>, captions_wait: bool, open_line: Option<(Line, usize)>,
    pub(crate) ass: ass::Track, pub(crate) renderer: Renderer, _library: Rc<Library>,
    /// Styled lines that are shown without their styling. Those of a moment are joined to one, which is all that `ass` has then.
    joins: bool, joined: Vec<usize>, joined_once: i32,
    /// Every line: of `ass` in the same order, or those that are joined.
    lines: Vec<Text>, times: Vec<Times>, spans: Vec<Option<Box<[Span]>>>,
    /// What came already, as films give it again after a jump.
    known: HashSet<u64>,
    /// Lines that aren't UTF-8, to tell from them together which letters the film has.
    odd: Vec<u8>,
    pub(crate) look: Look, pub(crate) frame: Frame,
    /// Which one is for letters that no other has. `None` if it has to look for them again.
    fonts: Option<String>,
    configured: Option<(Look, Frame)>, pub(crate) is_fresh: bool,
    /// What the margins of styled text got, to the right.
    moved: i32,
    /// Styles for speech get a second one with the viewer's look, and the lines go from one to the other. How many the file has, and for each the second one.
    styles: usize, dressed: Option<Vec<Option<usize>>>, dresses: bool, looked: usize,
    pub(crate) fit: crate::free::Fit,
    /// What has a place of its own, and what goes where the viewer wants it.
    pub(crate) parts: [Option<Part>; 2],
}

impl Track {
    /// - `setup`: what the file says of the stream.
    pub fn open(codec: CodecId, tag: u32, setup: Option<&Parameters>, plain: Plain, look: &Look, library: &Rc<Library>) -> Option<Track> {
        let boxed = match codec {
            AVCodecID::AV_CODEC_ID_TTML => Some(Boxed::Ttml),
            AVCodecID::AV_CODEC_ID_EIA_608 => Some(Boxed::Captions),
            AVCodecID::AV_CODEC_ID_WEBVTT | AVCodecID::AV_CODEC_ID_NONE if tag == u32::from_le_bytes(*b"wvtt") => Some(Boxed::WebVtt),
            _ => None,
        };
        let is_styled = matches!(codec, AVCodecID::AV_CODEC_ID_ASS | AVCodecID::AV_CODEC_ID_SSA);
        let decoder = if boxed.is_some() { Decoder::new(AVCodecID::AV_CODEC_ID_SUBRIP, None)? } else { Decoder::new(codec, setup)? };
        let joins = plain.is_plain && is_styled;
        let mut ass = ass::Track::new(library, if is_styled && !joins { decoder.header() } else { PLAIN_HEADER })?;
        if ass.styles().is_empty() { ass.read_header(PLAIN_HEADER) }
        // A screen of a few dots makes letters of gigabytes. No film has one, and a damaged file shows with the usual size then.
        // What a file leaves out is worked out here the way libass would do it with its first picture, because the viewer's look needs it before that.
        let sizes = ass.raw_mut();
        let (x, y) = (if sizes.across < 32 { 0 } else { sizes.across }, if sizes.down < 32 { 0 } else { sizes.down });
        (sizes.across, sizes.down) = match (x, y) {
            (0, 0) => (384, 288),
            (1280, 0) => (1280, 1024),
            (x, 0) => (x, x - 1 - (x - 1) / 4),
            (0, 1024) => (1280, 1024),
            (0, y) => (y.saturating_add(y / 3), y),
            both => both,
        };
        let limits = Track::limits(&ass);
        for at in 0..ass.styles().len() { if let Some(style) = ass.style_mut(at) {
            style.size = style.size.min(limits.letters);
            style.edge = style.edge.min(limits.edge);
            let most = limits.scale(style.size) / 100.0;
            (style.scale_x, style.scale_y) = (style.scale_x.min(most), style.scale_y.min(most));
        } }
        let renderer = Renderer::new(library)?;
        Some(Track { is_styled, is_plain: plain.is_plain || !is_styled, is_quiet: plain.is_quiet, decoder, boxed: boxed.map(Reader::new),
            captions: Vec::new(), captions_wait: false, open_line: None, ass, renderer,
            _library: library.clone(), joins, joined: Vec::new(), joined_once: 0, lines: Vec::new(), times: Vec::new(), spans: Vec::new(),
                known: HashSet::new(), odd: Vec::new(), look: look.clone(),
            frame: Frame::default(), fonts: None, configured: None, is_fresh: true, moved: 0, styles: 0, dressed: None, dresses: false, looked: 0,
            fit: Default::default(), parts: [None, None] })
    }
    pub fn lines(&self) -> &[Text] { &self.lines }
    /// Whether what came before can become something else.
    pub fn changes_lines(&self) -> bool { self.boxed.as_ref().is_some_and(Reader::goes_on) }
    pub fn set_look(&mut self, look: &Look) { if self.look != *look { self.look = look.clone(); self.is_fresh = true } }
    pub fn set_frame(&mut self, frame: Frame) { if self.frame != frame { self.frame = frame; self.is_fresh = true } }
    /// There are more of them in the library.
    pub fn fonts_changed(&mut self) { self.fonts = None; self.is_fresh = true }
    /// Looks through every font there is, which takes a moment. Best before the first line has to be there, and once for all of them.
    pub fn find_fonts(&mut self) {
        if self.fonts.as_ref() == Some(&self.look.style.font) { return }
        self.renderer.use_fonts(&self.look.style.font);
        self.fonts = Some(self.look.style.font.clone());
        self.configured = None;
    }

    // Lines

    /// Takes what a film or a file has stored at a moment. Says from when to when something may look different now.
    /// - `length`: in milliseconds like the start. Below 0 if nobody knows.
    /// - `key`: where it stands, such as 2 for the usual place and 8 for above.
    pub fn add(&mut self, bytes: &[u8], start: i64, length: i64, key: u8) -> Option<(i64, i64)> {
        if bytes.is_empty() { return None }
        let print = crate::page::print_of(crate::page::mixed(start as u64, length as u64), bytes);
        if !self.known.insert(print) { return None }
        if self.boxed.as_ref().is_some_and(Reader::goes_on) {
            // All of what comes after it may say something else, and much of it can come at once. So they are read when somebody wants to see them.
            let at = self.captions.partition_point(|one| one.0 <= start);
            if at == self.captions.len() && !self.captions_wait {
                self.captions.push((start, length, bytes.into()));
                return self.read_captions(at);
            }
            self.captions.insert(at, (start, length, bytes.into()));
            self.captions_wait = true;
            return Some((start, i64::MAX));
        }
        let before = self.lines.len();
        if let Some(reader) = &mut self.boxed {
            let mut all = Vec::new();
            reader.read(bytes, start, length, &mut all);
            for line in all { self.add_line(&line.text, line.start, line.length, 2) }
        } else { self.add_line(bytes, start, length, key) }
        self.lines[before..].iter()
            .fold(None, |range, line| Some(range.map_or((line.start, line.end), |(from, to): (i64, i64)| (from.min(line.start), to.max(line.end)))))
    }
    /// - `from`: which of them is the first that wasn't read yet.
    fn read_captions(&mut self, from: usize) -> Option<(i64, i64)> {
        let reader = self.boxed.as_mut()?;
        let mut all = Vec::new();
        let since = self.captions.get(from)?.0;
        for at in from..self.captions.len() {
            let (start, length, bytes) = &self.captions[at];
            // After a jump nobody knows what shows.
            if at > 0 && start - self.captions[at - 1].0 > self.captions[at - 1].1.max(0) + 2000 { reader.jump() }
            reader.read(bytes, *start, *length, &mut all);
        }
        // What goes on is there already, for as long as it may stay.
        let open = reader.open();
        let mut from = since;
        if let Some((line, at)) = self.open_line.take() {
            if Some(&line) == open.as_ref() && all.is_empty() { self.open_line = Some((line, at)); return None }
            from = from.min(line.start);
            self.end_line(at);
        }
        if all.is_empty() && open.is_none() && from == since { return None }
        for line in all { from = from.min(line.start); self.add_line(&line.text, line.start, line.length, 2) }
        if let Some(line) = open {
            let at = self.lines.len();
            from = from.min(line.start);
            self.add_line(&line.text, line.start, line.length, 2);
            if self.lines.len() > at { self.open_line = Some((line, at)) }
        }
        Some((from, i64::MAX))
    }
    fn end_line(&mut self, at: usize) {
        self.lines[at].end = self.lines[at].start;
        self.times[at].end = self.times[at].start;
        if !self.joins && let Some(event) = self.ass.event_mut(at) { event.duration = 0 }
    }
    fn limits(ass: &ass::Track) -> Limits { Limits::of(f64::from(ass.raw().across), f64::from(ass.raw().down)) }
    fn add_line(&mut self, bytes: &[u8], start: i64, length: i64, key: u8) {
        // A Matroska file should have UTF-8, but old ones don't always. FFmpeg would leave those lines out.
        let mut made = None;
        if !is_utf8(bytes) {
            self.odd.extend_from_slice(&bytes[..bytes.len().min(4096usize.saturating_sub(self.odd.len()))]);
            made = as_utf8(bytes, &self.odd);
        }
        let Track { decoder, ass, lines, times, spans, is_plain, is_styled, is_quiet, joins, .. } = self;
        let has_fonts = matches!(decoder.codec(), AVCodecID::AV_CODEC_ID_SUBRIP | AVCodecID::AV_CODEC_ID_MOV_TEXT);
        let duration = if length < 0 { 5000 } else { length };
        decoder.lines(made.as_deref().unwrap_or(bytes), start, length, |line| {
            let mut words = if !*is_styled { plain_words(line, key, has_fonts) } else if *is_plain { match only_words(line) { None => return,
                words => words } } else { None };
            if *is_plain && *is_quiet {
                let whole = words.get_or_insert_with(|| line.to_vec());
                if let Some(at) = after_commas(whole, 8) {
                    let mut text = whole.split_off(at);
                    if !only_said(&mut text) { return }
                    whole.extend_from_slice(&text);
                }
            }
            if !*is_plain && let Some(at) = after_commas(line, 8) {
                let name = line.split(|letter| *letter == b',').nth(2).unwrap_or_default();
                let size = ass.styles().iter().find(|style| ass.name(style) == name.strip_prefix(b"*").unwrap_or(name)).or(ass.styles().first())
                    .map_or(0.0, |style| style.size);
                words = tamed(&line[at..], size, Track::limits(ass)).map(|text| [&line[..at], &text].concat());
            }
            let line = words.as_deref().unwrap_or(line);
            if !*joins && !ass.add(line, start, duration) { return }
            let text = after_commas(line, 8).map_or(&b""[..], |at| &line[at..]);
            lines.push(Text { start, end: start + duration, text: text.into() });
            times.push(Times { start, end: start + duration });
            if !*is_plain { spans.push(None) }
        });
    }

    // Look

    fn style_from(look: &Look, style: &mut ass::Style, height: f64) {
        let (scale, look) = (height / 720.0, &look.style);
        let turned = |c: u32| c & 0xFFFF_FF00 | (0xFF - (c & 0xFF));
        style.size = look.size * scale;
        (style.colour, style.second_colour) = (turned(look.colour), turned(look.colour));
        (style.edge_colour, style.back_colour) = (turned(look.edge_colour), turned(look.back_colour));
        style.border_style = match look.around { Around::EdgeAndShadow => 1, Around::Boxes => 3, Around::Box => 4 };
        (style.edge, style.shadow, style.spacing) = (look.edge * scale, look.shadow * scale, look.spacing * scale);
        (style.margin_left, style.margin_right, style.margin_down) = ((look.margin_x * scale) as i32, (look.margin_x * scale) as i32,
            (look.margin_y * scale) as i32);
        (style.scale_x, style.scale_y) = (1.0, 1.0);
        style.alignment = 1 + (look.across.clamp(-1, 1) + 1) + (look.down.clamp(-1, 1) + 2) % 3 * 4;
        (style.blur, style.bold, style.italic) = (look.blur, look.is_bold as i32, look.is_slanted as i32);
    }
    /// More room on one side moves the middle by half of it. Long lines break earlier, so they stay on the picture.
    fn widen(style: &mut ass::Style, by: i32) { if by > 0 { style.margin_left += by } else { style.margin_right -= by } }

    /// Only what stands in the middle at the bottom, which is what people say.
    fn move_styled(&mut self) {
        // As libass does it for files that leave these out.
        let across = self.ass.raw().across;
        let (by, before) = ((2.0 * self.look.style.side * across as f64).round_ties_even() as i32, self.moved);
        if by == before { return }
        let count = if self.dressed.is_some() { self.styles } else { self.ass.styles().len() };
        for at in 0..count { if let Some(style) = self.ass.style_mut(at).filter(|style| style.alignment == 2) {
            if before > 0 { style.margin_left -= before } else { style.margin_right += before }
            Track::widen(style, by);
        } }
        self.moved = by;
    }
    /// Gives each style for speech its second one, once.
    fn find_spoken(&mut self) {
        let known: Vec<SpokenStyle> = self.ass.styles().iter()
            .map(|one| SpokenStyle { name: self.ass.name(one).to_vec(), font: self.ass.font(one).to_vec(), size: one.size,
            is_low: (1..=3).contains(&one.alignment) }).collect();
        let is = spoken::find(&known);
        self.styles = known.len();
        // Lines ask for styles by name, and none may get this one that way.
        self.dressed = Some(known.iter().zip(is).map(|(one, is)| if is { self.ass.add_style(&[b"\x01", &one.name[..]].concat()) } else { None }).collect());
    }
    /// What people say gets the viewer's look and height. Lines that the file puts at the top stay there.
    fn dress_styles(&mut self) {
        let is_on = self.look.force == Force::Spoken;
        if is_on && self.dressed.is_none() { self.find_spoken() }
        if is_on != self.dresses { self.looked = 0 }
        self.dresses = is_on;
        let Some(dressed) = self.dressed.clone().filter(|_| is_on) else { return };
        // The usual place of plain lines, which counts from 96. What they are moved up by is the renderer's part.
        let (down, look) = (self.ass.raw().down as f64, self.look.clone());
        let (size, margin) = (look.style.scale, look.style.margin_y * look.style.scale / 720.0 + (100.0 - look.style.pos.max(96.0)) / 100.0);
        for (from, to) in dressed.iter().enumerate().filter_map(|(from, to)| Some((from, (*to)?))) {
            let from = &self.ass.styles()[from];
            let (alignment, left, right, low, slant) = (from.alignment, from.margin_left, from.margin_right, from.margin_down, from.italic);
            let others = (from.underline, from.strike_out, from.encoding, from.justify);
            self.ass.set_font(to, look.style.font.as_bytes());
            let Some(to) = self.ass.style_mut(to) else { continue };
            (to.underline, to.strike_out, to.encoding, to.justify) = others;
            Track::style_from(&look, to, down);
            to.size *= size; to.edge *= size; to.shadow *= size; to.spacing *= size;
            (to.margin_left, to.margin_right, to.alignment, to.angle) = (left, right, alignment, 0.0);
            to.margin_down = if (1..=3).contains(&alignment) { (margin * down).round_ties_even() as i32 } else { low };
            if slant != 0 { to.italic = slant }             // that means something
        }
    }
    /// Signs and songs keep their own look, also those that share a style with speech.
    fn dress_lines(&mut self) {
        let Some(dressed) = &self.dressed else { return };
        for at in self.looked..self.ass.events().len() {
            let event = &self.ass.events()[at];
            let mut style = event.style as usize;
            if style >= self.styles && let Some(own) = dressed.iter().position(|one| *one == Some(style)) { style = own }
            if self.dresses && let Some(Some(own)) = dressed.get(style) && !spoken::is_not(self.ass.text(event), self.ass.effect(event)) { style = *own }
            if let Some(event) = self.ass.event_mut(at) { event.style = style as i32 }
        }
        self.looked = self.ass.events().len();
    }

    /// The same rules as mpv's sd_ass.c, so a video looks the same in both players.
    fn configure(&mut self) {
        let (look, frame) = (self.look.clone(), self.frame);
        self.find_fonts();
        // libass forgets every letter it has drawn when it is told any of this, so not while a hand moves the lines around. Where they stand is the last step
        // then.
        let mut counts = look.clone();
        if let Some(free) = &mut counts.style.free { (free.x, free.y, free.roof, free.floor, free.wide) = (0.0, 0.0, 0.0, 0.0, 0.0) }
        let counts = Some((counts, frame));
        if self.configured == counts { return }
        self.configured = counts;
        let is_whole = self.is_plain || look.force == Force::All;
        let r = &mut self.renderer;
        r.set_frame((frame.w, frame.h), if self.is_plain { (0, 0) } else { frame.film }, [frame.top, frame.bottom, frame.left, frame.right],
            look.style.uses_bars || look.style.free.is_some());
        // Signs with a place of their own stay there, and what people say goes up by as much as the viewer moved it.
        let moves = self.is_plain || look.is_moved();
        r.set_line_position(if look.style.free.is_some() { 0.0 } else if moves { 100.0 - look.style.pos } else {
            look.style.covered.max(96.0 - look.style.pos) });
        let scale = if is_whole || look.force == Force::Size { look.style.scale } else { 1.0 };
        r.set_font_scale(scale);
        let mut bits = 0;
        if is_whole { bits |= force::FONT_NAME | force::FONT_SIZE_FIELDS | force::COLOURS | force::BORDER | force::SELECTIVE_FONT_SCALE | force::BLUR }
        if look.force == Force::Size { bits |= force::SELECTIVE_FONT_SCALE }
        if self.is_plain { bits |= force::ALIGNMENT }
        let font: CString = ass::text(look.style.font.as_bytes());
        let mut style = empty_style(&font);
        Track::style_from(&look, &mut style, 288.0);
        r.force(bits, &mut style);
        if !self.is_plain { self.move_styled(); self.dress_styles(); return }
        let own = self.ass.raw().default_style.max(0) as usize;
        if own >= self.ass.styles().len() { return }
        // Outlines keep their shape when the picture isn't 4:3, and the margins stay where they were set.
        let down = self.ass.raw().down as f64;
        let across = (down * frame.wide() / frame.high().max(1.0)).max(1.0) as i32;
        self.ass.raw_mut().across = across;
        self.ass.set_font(own, look.style.font.as_bytes());
        let Some(own) = self.ass.style_mut(own) else { return };
        Track::style_from(&look, own, down);
        own.margin_left = (own.margin_left as f64 * (across as f64 / 384.0)).round_ties_even() as i32;
        own.margin_right = own.margin_left;
        own.margin_down = (own.margin_down as f64 * scale).round_ties_even() as i32;
        Track::widen(own, (2.0 * look.style.side * across as f64).round_ties_even() as i32);
        own.encoding = -1;                      // the direction of the text is up to the text
        self.ass.use_unicode();
    }

    // Drawing

    /// Styled lines shown without their styling are one text, first line first. Otherwise they'd stack from the bottom up.
    fn join(&mut self, which: &[usize]) -> bool {
        if self.joined == which { return false }
        self.joined = which.to_vec();
        self.ass.clear();
        let mut taken: Vec<&[u8]> = Vec::new();
        // Signs are drawn in layers, each with the same words.
        for at in which { let text = &self.lines[*at].text[..]; if !taken.contains(&text) { taken.push(text) } }
        if taken.is_empty() { return true }
        // libass wants each of them to have a number that it hasn't seen.
        self.joined_once = self.joined_once % 1_000_000 + 1;
        self.ass.add(&[format!("{},0,Default,,0,0,0,,", self.joined_once).as_bytes(), &taken.join(&b"\\N"[..])].concat(), 0, i32::MAX as i64);
        true
    }
    /// mpv holds a line over a gap this short, so it doesn't flicker.
    fn steady(&self, now: i64) -> i64 {
        let (mut before, mut after) = (i64::MIN, i64::MAX);
        for one in &self.times {
            if one.has(now) { return now }
            if one.end <= now { before = before.max(one.end) }
            if one.start > now { after = after.min(one.start) }
        }
        if before != i64::MIN && after != i64::MAX && after - before <= 210 { before - 1 } else { now }
    }
    /// Which lines show, and from when to when that is so.
    fn shown(&self, now: i64) -> (Vec<usize>, i64, i64) {
        let (mut which, mut from, mut to) = (Vec::new(), i64::MIN, i64::MAX);
        for (at, one) in self.times.iter().enumerate() {
            if one.start >= one.end { continue }
            if one.start > now { to = to.min(one.start) } else if one.end <= now { from = from.max(one.end) } else { which.push(at);
                from = from.max(one.start); to = to.min(one.end) }
        }
        (which, from, to)
    }

    /// What shows at a moment of the subtitle's own.
    pub fn draw(&mut self, now: i64) -> Drawn {
        if self.frame.w <= 0 || self.frame.h <= 0 { return Drawn { from: i64::MIN, to: i64::MAX, ..Drawn::default() } }
        if std::mem::take(&mut self.captions_wait) { self.read_all_captions() }
        let is_fresh = std::mem::take(&mut self.is_fresh);
        if is_fresh { self.configure() }
        self.dress_lines();
        let (mut which, mut from, mut to) = self.shown(now);
        let mut now = now;
        if self.is_plain && self.look.style.closes_gaps && which.is_empty() {
            let held = self.steady(now);
            if held != now { now = held; which = self.shown(now).0 }
        }
        // What moves by itself. Without their styling they don't.
        let mut moves = false;
        if !self.is_plain {
            for at in &which {
                let event = &self.ass.events()[*at];
                let spans = self.spans[*at].get_or_insert_with(|| motion::spans(self.ass.text(event), self.ass.effect(event), event.duration).into());
                if spans.is_empty() { continue }
                let (mut begins, mut ends) = (from - event.start, to - event.start);
                moves |= motion::around(spans, now - event.start, &mut begins, &mut ends);
                (from, to) = (from.max(begins + event.start), to.min(ends + event.start));
            }
        }
        let is_new = self.joins && self.join(&which);
        if self.joins { which = (0..self.ass.events().len()).collect(); now = 0 }
        let parts = if self.look.style.free.is_some() { self.draw_free(&which, now, is_fresh || is_new) } else {
            self.parts[0] = self.render_some(&which, now, None, self.parts[0].clone().as_ref());
            self.parts[1] = None;
            self.parts[0].iter().cloned().collect()
        };
        Drawn { parts, from, to, moves }
    }
    fn read_all_captions(&mut self) {
        if let Some(reader) = &mut self.boxed { reader.jump() }
        self.open_line = None;
        self.ass.clear();
        self.lines.clear();
        self.times.clear();
        self.spans.clear();
        (self.joined, self.looked) = (Vec::new(), 0);
        self.read_captions(0);
    }
    /// Whether older subtitles picked colours that only come out right in the wrong way.
    fn is_old(&self) -> bool { !self.is_plain && self.look.is_old && matches!(self.ass.raw().matrix, ass::MATRIX_DEFAULT | ass::MATRIX_BT601_TV) }

    /// Draws some of the lines alone.
    pub(crate) fn render_some(&mut self, which: &[usize], now: i64, fit: Option<&crate::free::Fitting>, before: Option<&Part>) -> Option<Part> {
        let is_old = self.is_old();
        self.with_images(which, now, fit, |images| Part::of(images, is_old, before))
    }
    pub(crate) fn with_images<R>(&mut self, which: &[usize], now: i64, fit: Option<&crate::free::Fitting>, look: impl FnOnce(&[ass::Image]) -> R) -> R {
        let mut events: Vec<ass::Event> = which.iter().filter_map(|at| self.ass.events().get(*at).copied()).collect();
        let mut texts = Vec::new();
        if let Some(fit) = fit { self.refit(fit, &mut events, &mut texts) }
        let images = self.renderer.render(&mut self.ass, &mut events, now, fit.is_some());
        let answer = look(&images);
        drop(images);
        // libass keeps things with each event, which go back to where they were.
        for (at, event) in which.iter().zip(&events) { if let Some(own) = self.ass.event_mut(*at) { own.render_priv = event.render_priv } }
        answer
    }
}
