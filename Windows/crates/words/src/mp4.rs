//! The subtitles that only MP4s and streams have: WebVTT in boxes (wvtt), TTML (stpp) and the captions of American television, CEA-608 (c608). They become
//! plain lines with the few tags that SRT files have, which everything here can show.

use std::collections::BTreeMap;

use crate::letters::{find, named, number, put};

type Bytes = Vec<u8>;

/// Times are in milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line { pub start: i64, pub length: i64, pub text: Bytes }

/// "&amp;" and the like, at `s[i]`. Moves `i` past it.
fn entity(s: &[u8], i: &mut usize, out: &mut Bytes) {
    if let Some(size) = s[*i..].iter().take(12).position(|letter| *letter == b';') {
        let letter = named(&s[*i + 1..*i + size]);
        if (letter >= b' ' as u32 && char::from_u32(letter).is_some()) || letter == b'\n' as u32 { put(out, letter); *i += size + 1; return }
    }
    out.push(b'&');
    *i += 1;
}
/// Without spaces at the ends of its lines, and without empty lines.
fn trimmed(s: &[u8]) -> Bytes {
    let is_blank = |letter: &u8| matches!(letter, b' ' | b'\t' | b'\r');
    let mut out = Bytes::new();
    for line in s.split(|letter| *letter == b'\n') {
        let Some(from) = line.iter().position(|letter| !is_blank(letter)) else { continue };
        let to = line.iter().rposition(|letter| !is_blank(letter)).map_or(line.len(), |at| at + 1);
        if !out.is_empty() { out.push(b'\n') }
        out.extend_from_slice(&line[from..to]);
    }
    out
}
fn is_visible(s: &[u8]) -> bool {
    let mut in_tag = false;
    for letter in s {
        match letter { b'<' => in_tag = true, b'>' if in_tag => in_tag = false, _ => if !in_tag && *letter > b' ' { return true } }
    }
    false
}
/// Where it stands, as on the keys of a phone turned over: 2 is below in the middle, 8 above.
fn placed(key: u8, text: Bytes) -> Bytes { if key == 2 { text } else { [format!("{{\\an{key}}}").as_bytes(), &text].concat() } }

// WebVTT

fn plain_vtt(s: &[u8]) -> Bytes {
    const COLOURS: [(&[u8], &str); 8] = [(b"white", "#ffffff"), (b"lime", "#00ff00"), (b"cyan", "#00ffff"), (b"red", "#ff0000"), (b"yellow", "#ffff00"),
        (b"magenta", "#ff00ff"), (b"blue", "#0000ff"), (b"black", "#000000")];
    let (mut out, mut coloured, mut i) = (Bytes::new(), Vec::new(), 0);
    while i < s.len() {
        if s[i] == b'&' { entity(s, &mut i, &mut out); continue }
        let size = if s[i] == b'<' { s[i..].iter().position(|letter| *letter == b'>') } else { None };
        let Some(size) = size else { out.push(s[i]); i += 1; continue };
        let tag = &s[i + 1..i + size];
        i += size + 1;
        let (closes, tag) = tag.strip_prefix(b"/").map_or((false, tag), |tag| (true, tag));
        let name = tag.split(|letter| matches!(letter, b'.' | b' ' | b'\t' | b'\n')).next().unwrap_or_default();
        if matches!(name, b"i" | b"b" | b"u") { out.extend_from_slice(if closes { b"</" } else { b"<" }); out.extend_from_slice(name); out.push(b'>') }
        if name != b"c" { continue }
        if closes { if coloured.pop() == Some(true) { out.extend_from_slice(b"</font>") } continue }
        let colour = tag.split(|letter| *letter == b'.').skip(1).find_map(|class| COLOURS.iter().find(|(name, _)| *name == class));
        coloured.push(colour.is_some());
        if let Some((_, colour)) = colour { out.extend_from_slice(format!("<font color=\"{colour}\">").as_bytes()) }
    }
    for _ in coloured.iter().filter(|is| **is) { out.extend_from_slice(b"</font>") }
    out
}
pub(crate) fn key_vtt(settings: &[u8]) -> u8 {
    let has = |what: &[u8]| find(settings, what);
    let mut row = 0;                            // 0 below, 3 in the middle, 6 above
    if let Some(at) = has(b"line:") {
        let (line, size) = number(&settings[at + 5..]);
        row = if settings.get(at + 5 + size) == Some(&b'%') { if line < 33.0 { 6 } else if line < 60.0 { 3 } else { 0 } } else if (0.0..6.0)
            .contains(&line) { 6 } else { 0 };
    }
    let mut column = 2;
    if let Some(at) = has(b"position:") {
        let place = number(&settings[at + 9..]).0;
        if (has(b"align:start").is_some() || has(b"align:left").is_some()) && place < 30.0 { column = 1 }
        if (has(b"align:end").is_some() || has(b"align:right").is_some()) && place > 70.0 { column = 3 }
    }
    row + column
}
/// Each box of a few letters and what is in it.
fn boxes<'a>(mut data: &'a [u8], mut each: impl FnMut(&'a [u8], &'a [u8])) {
    while data.len() >= 8 {
        let size = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
        if size < 8 || size > data.len() { return }
        each(&data[4..8], &data[8..size]);
        data = &data[size..];
    }
}
fn read_vtt(data: &[u8], start: i64, length: i64, out: &mut Vec<Line>) {
    boxes(data, |kind, cue| {
        if kind != b"vttc" { return }
        let (mut text, mut settings): (&[u8], &[u8]) = (b"", b"");
        boxes(cue, |kind, inside| match kind { b"payl" => text = inside, b"sttg" => settings = inside, _ => {} });
        let text = trimmed(&plain_vtt(text));
        if is_visible(&text) { out.push(Line { start, length, text: placed(key_vtt(settings), text) }) }
    });
}

// TTML

#[derive(PartialEq)]
enum Kind { Open, Close, Text, End }

/// Just enough XML. Names lose what comes before their colon.
struct Markup<'a> { s: &'a [u8], at: usize, kind: Kind, name: Bytes, text: Bytes, has: BTreeMap<Bytes, Bytes>, is_empty: bool }
impl<'a> Markup<'a> {
    fn new(s: &'a [u8]) -> Markup<'a> { Markup { s, at: 0, kind: Kind::End, name: Bytes::new(), text: Bytes::new(), has: BTreeMap::new(), is_empty: false } }
    fn now(&self) -> u8 { self.s.get(self.at).copied().unwrap_or(0) }
    fn is_left(&self) -> bool { self.at < self.s.len() }
    fn skip(&mut self, end: &[u8]) { self.at = find(&self.s[self.at..], end).map_or(self.s.len(), |at| self.at + at + end.len()) }
    fn blanks(&mut self) { while self.is_left() && self.now() <= b' ' { self.at += 1 } }
    fn word(&mut self) -> Bytes {
        let from = self.at;
        while self.is_left() && self.now() > b' ' && !b"=/>\"'".contains(&self.now()) { self.at += 1 }
        self.s[from..self.at].rsplit(|letter| *letter == b':').next().unwrap_or_default().to_vec()
    }
    fn until(&mut self, ends: impl Fn(u8) -> bool) -> Bytes {
        let mut value = Bytes::new();
        while self.is_left() && !ends(self.now()) {
            if self.now() == b'&' { entity(self.s, &mut self.at, &mut value) } else { value.push(self.now()); self.at += 1 }
        }
        value
    }
    fn next(&mut self) -> bool {
        self.has.clear();
        self.text.clear();
        self.is_empty = false;
        while self.is_left() {
            if self.now() != b'<' { self.text = self.until(|letter| letter == b'<'); self.kind = Kind::Text; return true }
            let rest = &self.s[self.at..];
            if rest.starts_with(b"<!--") { self.skip(b"-->"); continue }
            if rest.starts_with(b"<![CDATA[") {
                let from = self.at + 9;
                let to = find(&self.s[from..], b"]]>").map_or(self.s.len(), |at| from + at);
                self.at = (to + 3).min(self.s.len());
                self.text = self.s[from..to].to_vec();
                self.kind = Kind::Text;
                return true;
            }
            if rest.starts_with(b"<?") { self.skip(b"?>"); continue }
            if rest.starts_with(b"<!") { self.skip(b">"); continue }
            self.at += 1;
            let closes = self.now() == b'/';
            self.at += closes as usize;
            self.name = self.word();
            while self.is_left() && self.now() != b'>' {
                if self.now() == b'/' { self.is_empty = true; self.at += 1; continue }
                if self.now() <= b' ' { self.at += 1; continue }
                let before = self.at;
                let key = self.word();
                self.blanks();
                if self.now() == b'=' {
                    self.at += 1;
                    self.blanks();
                    let quote = self.now();
                    if quote == b'"' || quote == b'\'' {
                        self.at += 1;
                        let value = self.until(|letter| letter == quote);
                        self.at += 1;
                        self.has.insert(key, value);
                    }
                }
                if self.at == before { self.at += 1 }
            }
            self.at = (self.at + 1).min(self.s.len());
            self.kind = if closes { Kind::Close } else { Kind::Open };
            return true;
        }
        self.kind = Kind::End;
        false
    }
    fn get(&self, key: &str) -> &[u8] { self.has.get(key.as_bytes()).map_or(b"", Vec::as_slice) }
}

/// What styles, regions and elements say. Empty for what they don't.
#[derive(Clone, Default)]
struct Look { style: Bytes, weight: Bytes, line: Bytes, colour: Bytes, align: Bytes, display: Bytes, origin: Bytes, extent: Bytes, region: Bytes }
impl Look {
    fn over(&mut self, other: &Look) {
        for (mine, theirs) in [(&mut self.style, &other.style), (&mut self.weight, &other.weight), (&mut self.line, &other.line),
            (&mut self.colour, &other.colour), (&mut self.align, &other.align),
            (&mut self.display, &other.display), (&mut self.origin, &other.origin), (&mut self.extent, &other.extent),
                (&mut self.region, &other.region)] { if !theirs.is_empty() { mine.clone_from(theirs) } }
    }
}

struct Ttml { rate: f64, ticks: f64, cells: [f64; 2], size: [f64; 2], styles: BTreeMap<Bytes, Look>, regions: BTreeMap<Bytes, Look> }
impl Default for Ttml { fn default() -> Ttml { Ttml { rate: 30.0, ticks: 1.0, cells: [32.0, 15.0], size: [0.0, 0.0], styles: BTreeMap::new(),
    regions: BTreeMap::new() } } }

struct Level { name: Bytes, look: Look, from: f64, to: f64, keeps: bool, closes: Bytes }
struct Said { from: f64, to: f64, text: Bytes }

/// Two numbers with the same letters behind both, above 0.
fn two(s: &[u8], unit: &[u8]) -> Option<[f64; 2]> {
    let (a, size) = number(s);
    let rest = s[size..].strip_prefix(unit)?;
    let (b, second) = number(rest);
    (size > 0 && second > 0 && a > 0.0 && b > 0.0).then_some([a, b])
}

impl Ttml {
    fn own(&self, m: &Markup) -> Look {
        let mut look = Look::default();
        for name in m.get("style").split(|letter| *letter == b' ') { if let Some(known) = self.styles.get(name) { look.over(known) } }
        let part = |name| m.get(name).to_vec();
        look.over(&Look { style: part("fontStyle"), weight: part("fontWeight"), line: part("textDecoration"), colour: part("color"),
            align: part("textAlign"), display: part("displayAlign"),
            origin: part("origin"), extent: part("extent"), region: part("region") });
        look
    }
    /// In seconds.
    fn time(&self, s: &[u8]) -> Option<f64> {
        let (mut part, mut count, mut at) = ([0.0; 4], 0, 0);
        while count < 4 {
            let (value, size) = number(&s[at..]);
            if size == 0 { return None }
            part[count] = value;
            count += 1;
            at += size;
            if s.get(at) != Some(&b':') { break }
            at += 1;
        }
        Some(match count {
            3 | 4 => part[0] * 3600.0 + part[1] * 60.0 + part[2] + part[3] / self.rate,
            2 => part[0] * 60.0 + part[1],
            _ => part[0] * match &s[at..] { b"h" => 3600.0, b"m" => 60.0, b"ms" => 0.001, b"f" => 1.0 / self.rate, b"t" => 1.0 / self.ticks, _ => 1.0 },
        }).filter(|time| *time >= 0.0)
    }
    /// Two lengths as parts of the picture.
    fn pair(&self, mut s: &[u8]) -> Option<(f64, f64)> {
        let mut all = [0.0; 2];
        for (i, value) in all.iter_mut().enumerate() {
            let (length, size) = number(s);
            if size == 0 { return None }
            let rest = &s[size..];
            let (share, unit) = if rest.starts_with(b"%") { (100.0, 1) } else if rest.starts_with(b"px") {
                if self.size[i] <= 0.0 { return None } (self.size[i], 2) }
                else if rest.starts_with(b"c") { (self.cells[i], 1) } else if rest.starts_with(b"rw")
                    || rest.starts_with(b"rh") { (100.0, 2) } else { return None };
            *value = length / share;
            s = &rest[unit..];
        }
        Some((all[0], all[1]))
    }
    fn key(&self, look: &Look) -> u8 {
        let origin = self.pair(&look.origin);
        let (x, y) = origin.unwrap_or((0.0, 0.0));
        let (w, h) = self.pair(&look.extent).unwrap_or(if origin.is_some() { (1.0 - x, 1.0 - y) } else { (1.0, 1.0) });
        if origin.is_none() && look.display.is_empty() { return 2 }
        let height = match &look.display[..] { b"after" => y + h, b"center" => y + h / 2.0, _ => y };
        let row = if height < 0.4 { 6 } else if height < 0.62 { 3 } else { 0 };
        // Beside the middle only if the whole field is.
        let stands = |a: &[u8], b: &[u8]| look.align == a || look.align == b;
        row + if w < 0.6 && x + w < 0.6 && stands(b"left", b"start") { 1 } else if w < 0.6 && x > 0.4 && stands(b"right", b"end") { 3 } else { 2 }
    }
    fn colour(s: &[u8]) -> Bytes {
        if s.len() >= 7 && s[0] == b'#' { return s[..7].to_vec() }
        if s == b"transparent" { return Bytes::new() }
        if s.starts_with(b"rgb") {
            let Some(at) = s.iter().position(|letter| *letter == b'(') else { return Bytes::new() };
            let mut parts = s[at + 1..].split(|letter| *letter == b',').map(number);
            let (Some((r, 1..)), Some((g, 1..)), Some((b, 1..))) = (parts.next(), parts.next(), parts.next()) else { return Bytes::new() };
            return format!("#{:02x}{:02x}{:02x}", r as i64 & 255, g as i64 & 255, b as i64 & 255).into_bytes();
        }
        s.to_vec()
    }

    fn read(mut self, s: &[u8], start: i64, length: i64, out: &mut Vec<Line>) {
        let (mut levels, mut said): (Vec<Level>, Vec<Said>) = (Vec::new(), Vec::new());
        // The paragraph that is being read.
        struct Paragraph { text: Bytes, from: f64, to: f64, look: Look }
        let mut p = Paragraph { text: Bytes::new(), from: 0.0, to: -1.0, look: Look::default() };
        let (mut inside, mut region_inside, mut region) = (0, 0, Bytes::new());
        fn close(all: &Ttml, levels: &mut Vec<Level>, p: &mut Paragraph, inside: &mut i32, region_inside: &mut i32, said: &mut Vec<Said>) {
            let Some(level) = levels.pop() else { return };
            p.text.extend_from_slice(&level.closes);
            if level.name == b"region" && *region_inside > 0 { *region_inside -= 1 }
            if level.name != b"p" || *inside == 0 { return }
            *inside -= 1;
            if *inside > 0 { return }
            let mut look = Look::default();
            if let Some(known) = all.regions.get(&p.look.region) { look.over(known) } else if p.look.region.is_empty() && all.regions.len() == 1
                && let Some(only) = all.regions.values().next() { look.over(only) }
            look.over(&p.look);
            let line = trimmed(&p.text);
            if is_visible(&line) { said.push(Said { from: p.from, to: p.to, text: placed(all.key(&look), line) }) }
        }
        let mut m = Markup::new(s);
        while m.next() {
            if m.kind == Kind::Text {
                if inside == 0 { continue }
                let keeps = levels.last().is_some_and(|level| level.keeps);
                for mut letter in m.text.iter().copied() {
                    if !keeps && matches!(letter, b'\n' | b'\r' | b'\t') { letter = b' ' }
                    if !keeps && letter == b' ' && matches!(p.text.last(), None | Some(b' ' | b'\n')) { continue }
                    if letter != b'\r' { p.text.push(letter) }
                }
                continue;
            }
            if m.kind == Kind::Close {
                // Whatever was left open ends here too. A name that nobody opened is nothing.
                if let Some(at) = levels.iter().rposition(|level| level.name == m.name) {
                    while levels.len() > at { close(&self, &mut levels, &mut p, &mut inside, &mut region_inside, &mut said) }
                }
                continue;
            }
            if levels.len() > 60 { return }
            let mut level = Level { name: m.name.clone(), look: self.own(&m), from: 0.0, to: 0.0, closes: Bytes::new(),
                keeps: if m.get("space").is_empty() { levels.last().is_some_and(|level| level.keeps) } else { m.get("space") == b"preserve" } };
            if m.name == b"tt" {
                if let Some(cells) = two(m.get("cellResolution"), b"") { self.cells = cells }
                let rate = number(m.get("frameRate")).0;
                if rate > 0.0 { self.rate = rate }
                if let Some([up, under]) = two(m.get("frameRateMultiplier"), b"") { self.rate *= up / under }
                let ticks = number(m.get("tickRate")).0;
                if ticks > 0.0 { self.ticks = ticks } else if !m.get("frameRate").is_empty() { self.ticks = self.rate }
                if let Some(size) = two(m.get("extent"), b"px") { self.size = size }
            }
            if m.name == b"style" {
                if region_inside > 0 { self.regions.entry(region.clone()).or_default().over(&level.look) } else if !m.get("id")
                    .is_empty() { self.styles.insert(m.get("id").to_vec(), level.look.clone()); }
            }
            if m.name == b"region" { region = m.get("id").to_vec(); self.regions.insert(region.clone(), level.look.clone()); region_inside += 1 }
            // Times count from where the element around them begins.
            let (base, last) = levels.last().map_or((0.0, -1.0), |level| (level.from, level.to));
            level.from = base + self.time(m.get("begin")).unwrap_or(0.0);
            level.to = if let Some(to) = self.time(m.get("end")) { base + to } else if let Some(lasts) = self.time(m.get("dur")) {
                level.from + lasts } else { last };
            if last >= 0.0 && level.to > last { level.to = last }
            if m.name == b"p" {
                inside += 1;
                if inside == 1 {
                    p = Paragraph { text: Bytes::new(), from: level.from, to: level.to, look: Look::default() };
                    for one in &levels { p.look.over(&one.look) }
                    p.look.over(&level.look);
                }
            }
            if inside > 0 && m.name == b"br" { p.text.push(b'\n') }
            if inside > 0 && (m.name == b"p" || m.name == b"span") {
                let look = if m.name == b"p" { &p.look } else { &level.look };
                let mut wraps = Vec::new();
                let colour = Ttml::colour(&look.colour);
                if !colour.is_empty() && !colour.eq_ignore_ascii_case(b"white")
                    && !colour.eq_ignore_ascii_case(b"#ffffff") { wraps.push(([b"<font color=\"", &colour[..], b"\">"].concat(), &b"</font>"[..])) }
                if matches!(&look.style[..], b"italic" | b"oblique") { wraps.push((b"<i>".to_vec(), b"</i>")) }
                if look.weight == b"bold" { wraps.push((b"<b>".to_vec(), b"</b>")) }
                if look.line == b"underline" { wraps.push((b"<u>".to_vec(), b"</u>")) }
                for (open, end) in wraps { p.text.extend_from_slice(&open); level.closes = [end, &level.closes].concat() }
            }
            levels.push(level);
            if m.is_empty { close(&self, &mut levels, &mut p, &mut inside, &mut region_inside, &mut said) }
        }
        while !levels.is_empty() { close(&self, &mut levels, &mut p, &mut inside, &mut region_inside, &mut said) }
        // Some count from the start of the film and some from the start of the sample. The times themselves tell.
        let (at, most) = (start as f64 / 1000.0, length.max(0) as f64 / 1000.0);
        let (first, end) = said.iter().fold((1e12f64, 0.0f64), |(first, end), one| (first.min(one.from), end.max(one.to)));
        let own = if at > 0.0 && first < at - 1.0 && (most <= 0.0 || end <= most + 1.0) { at } else { 0.0 };
        for one in said {
            let (mut from, mut to) = (one.from + own, if one.to < 0.0 { at + if most > 0.0 { most } else { 5.0 } } else { one.to + own });
            // The next sample says the rest of a line that goes on.
            if most > 0.0 { from = from.max(at); to = to.min(at + most) }
            if to - from > 0.01 { out.push(Line { start: (from * 1000.0).round() as i64, length: ((to - from) * 1000.0).round() as i64, text: one.text }) }
        }
    }
}

// CEA-608

#[derive(Clone, Copy, Default)]
struct Dot { letter: u16, is_slanted: bool }
type Page = [[Dot; 32]; 15];
#[derive(Clone, Copy, PartialEq)]
enum Mode { None, Pop, Roll, Paint }

/// How long words stay that nothing takes away, in milliseconds.
const STAYS: i64 = 16000;

struct Captions {
    shown: Box<Page>, hidden: Box<Page>, mode: Mode,
    row: usize, column: usize, rows: usize, last: Option<(u8, u8)>, service: Option<u8>, now: Option<u8>, is_slanted: bool,
    since: i64, first: i64, text: Bytes,        // when these words began, here and at all
}
impl Captions {
    fn new() -> Captions {
        Captions { shown: Box::default(), hidden: Box::default(), mode: Mode::None, row: 14, column: 0, rows: 2, last: None, service: None, now: None,
            is_slanted: false, since: 0, first: 0, text: Bytes::new() }
    }
    fn page(&mut self) -> &mut Page { if self.mode == Mode::Pop { &mut self.hidden } else { &mut self.shown } }
    fn put(&mut self, letter: u16) {
        if self.mode == Mode::None { return }
        let (row, column, is_slanted) = (self.row, self.column, self.is_slanted);
        self.page()[row][column] = Dot { letter, is_slanted };
        if column < 31 { self.column += 1 }
    }
    fn words(page: &Page) -> Bytes {
        let (mut out, mut lowest, mut highest) = (Bytes::new(), None, 15);
        for (y, dots) in page.iter().enumerate() {
            let (mut row, mut slants, mut is_seen) = (Bytes::new(), false, false);
            for dot in dots {
                let is_blank = dot.letter == 0 || dot.letter == b' ' as u16;
                if !is_blank && dot.is_slanted != slants { row.extend_from_slice(if slants { b"</i>" } else { b"<i>" }); slants = !slants }
                put(&mut row, if is_blank { b' ' as u32 } else { dot.letter as u32 });
                is_seen |= !is_blank;
            }
            if !is_seen { continue }
            if slants { row.extend_from_slice(b"</i>") }
            while let Some(end) = find(&row, b" </i>") { row.remove(end); }
            // The code that changes the look of a word takes a place of its own.
            while let Some(two) = find(&row, b"  ") { row.remove(two); }
            out.extend_from_slice(&row);
            out.push(b'\n');
            lowest = Some(y);
            if highest == 15 { highest = y }
        }
        let Some(lowest) = lowest else { return Bytes::new() };
        placed(if lowest < 6 { 8 } else if highest > 4 && lowest < 10 { 5 } else { 2 }, trimmed(&out))
    }
    fn look(&mut self, now: i64, out: &mut Vec<Line>) {
        let next = Captions::words(&self.shown);
        if next == self.text { return }
        // Words that come one letter at a time would be a line for each.
        if self.mode != Mode::Pop && !self.text.is_empty() && now - self.since < 250 && next.len() > self.text.len() { self.text = next; return }
        self.say(now, out);
        self.text = next;
        (self.since, self.first) = (now, now);
    }
    /// Words that nothing takes away go by themselves, as on a television.
    fn say(&self, until: i64, out: &mut Vec<Line>) {
        let until = until.min(self.first + STAYS);
        if !self.text.is_empty() && until > self.since { out.push(Line { start: self.since, length: until - self.since, text: self.text.clone() }) }
    }
    fn control(&mut self, a: u8, b: u8) {
        if a == 0x17 && (0x21..=0x23).contains(&b) { self.column = (self.column + b as usize - 0x20).min(31); return }
        if (a == 0x14 || a == 0x15) && (0x20..=0x2F).contains(&b) {
            let (row, column) = (self.row, self.column);
            match b {
                0x20 => self.mode = Mode::Pop,
                0x21 => if column > 0 { self.column -= 1; self.page()[row][column - 1] = Dot::default() },
                0x24 => self.page()[row][column..].fill(Dot::default()),
                0x25..=0x27 => {
                    if self.mode != Mode::Roll { *self.shown = Page::default(); *self.hidden = Page::default(); self.row = 14 }
                    (self.mode, self.rows, self.column) = (Mode::Roll, b as usize - 0x23, 0);
                }
                0x29 => self.mode = Mode::Paint,
                0x2C => *self.shown = Page::default(),
                0x2D => if self.mode == Mode::Roll {
                    for y in 0..row { self.shown[y] = if y + self.rows > row { self.shown[y + 1] } else { Default::default() } }
                    self.shown[row] = Default::default();
                    self.column = 0;
                },
                0x2E => *self.hidden = Page::default(),
                0x2F => { std::mem::swap(&mut self.shown, &mut self.hidden); self.mode = Mode::Pop }
                _ => {}
            }
            return;
        }
        if b >= 0x40 {                          // a place, and how the words there look
            const ROWS: [i8; 16] = [10, -1, 0, 1, 2, 3, 11, 12, 13, 14, 4, 5, 6, 7, 8, 9];
            let Ok(row) = usize::try_from(ROWS[((a & 7) * 2 + (b >> 5 & 1)) as usize]) else { return };
            if self.mode == Mode::Roll && row != self.row {        // the lines there move along
                let mut moved = Page::default();
                for i in 0..self.rows { if row >= i && self.row >= i { moved[row - i] = self.shown[self.row - i] } }
                *self.shown = moved;
            }
            self.row = row;
            let how = (b >> 1 & 15) as usize;
            self.is_slanted = how == 7;
            self.column = if how >= 8 { (how - 8) * 4 } else { 0 };
            return;
        }
        if a == 0x11 && b < 0x30 { self.is_slanted = b >> 1 & 7 == 7; self.put(b' ' as u16); return }
        const SPECIAL: [u16; 16] = [0xAE, 0xB0, 0xBD, 0xBF, 0x2122, 0xA2, 0xA3, 0x266A, 0xE0, 0x20, 0xE8, 0xE2, 0xEA, 0xEE, 0xF4, 0xFB];
        if a == 0x11 { self.put(SPECIAL[(b & 15) as usize]); return }
        const MORE: [[u16; 32]; 2] = [
            [0xC1, 0xC9, 0xD3, 0xDA, 0xDC, 0xFC, 0x2018, 0xA1, 0x2A, 0x27, 0x2014, 0xA9, 0x2120, 0x2022, 0x201C, 0x201D, 0xC0, 0xC2, 0xC7, 0xC8, 0xCA, 0xCB,
                0xEB, 0xCE, 0xCF, 0xEF, 0xD4, 0xD9, 0xF9, 0xDB, 0xAB, 0xBB],
            [0xC3, 0xE3, 0xCD, 0xCC, 0xEC, 0xD2, 0xF2, 0xD5, 0xF5, 0x7B, 0x7D, 0x5C, 0x5E, 0x5F, 0x7C, 0x7E, 0xC4, 0xE4, 0xD6, 0xF6, 0xDF, 0xA5, 0xA4, 0xA6,
                0xC5, 0xE5, 0xD8, 0xF8, 0x250C, 0x2510, 0x2514, 0x2518]];
        if a == 0x12 || a == 0x13 {             // stands in for the letter before it
            self.column = self.column.saturating_sub(1);
            self.put(MORE[a as usize - 0x12][(b & 31) as usize]);
        }
    }
    fn pair(&mut self, field: u8, a: u8, b: u8, now: i64, out: &mut Vec<Line>) {
        let (a, b) = (a & 127, b & 127);
        if a == 0 && b == 0 { return }
        if (0x10..0x20).contains(&a) {
            let service = field * 2 + (a >> 3 & 1);
            // The film's first service is the one to show, and every command comes twice.
            let wanted = *self.service.get_or_insert(service);
            self.now = Some(service);
            if service != wanted { return }
            if self.last.take() == Some((a, b)) { return }
            self.last = Some((a, b));
            self.control(a & !8, b);
        } else if a >= 0x20 {
            if self.now != self.service || self.now.is_none_or(|now| now / 2 != field) { return }
            self.last = None;
            for letter in [a, b] {
                if letter >= 0x20 {
                    self.put(match letter { 0x2A => 0xE1, 0x5C => 0xE9, 0x5E => 0xED, 0x5F => 0xF3, 0x60 => 0xFA, 0x7B => 0xE7, 0x7C => 0xF7, 0x7D => 0xD1,
                        0x7E => 0xF1, 0x7F => 0x2588, _ => letter as u16 })
                }
            }
        } else { return }
        self.look(now, out);
    }
    /// Boxes as an MP4 has them, or threes of a kind and two letters, which is what FFmpeg makes of those.
    fn read(&mut self, data: &[u8], start: i64, out: &mut Vec<Line>) {
        if data.len() >= 3 && data[0] & 0xF8 == 0xF8 {
            for three in data.chunks_exact(3) { if three[0] & 4 != 0 && three[0] & 3 < 2 { self.pair(three[0] & 1, three[1], three[2], start, out) } }
            return;
        }
        boxes(data, |kind, inside| {
            if kind != b"cdat" && kind != b"cdt2" { return }
            for two in inside.chunks_exact(2) { self.pair((kind == b"cdt2") as u8, two[0], two[1], start, out) }
        });
    }
}

/// How one of these is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Boxed { WebVtt, Ttml, Captions }

/// One track, in the order of the film.
pub(crate) struct Reader { kind: Boxed, captions: Captions }
impl Reader {
    pub fn new(kind: Boxed) -> Reader { Reader { kind, captions: Captions::new() } }
    /// Whether what it says depends on what it read before.
    pub fn goes_on(&self) -> bool { self.kind == Boxed::Captions }
    pub fn read(&mut self, data: &[u8], start: i64, length: i64, out: &mut Vec<Line>) {
        match self.kind { Boxed::WebVtt => read_vtt(data, start, length, out), Boxed::Ttml => Ttml::default().read(data, start, length, out),
            Boxed::Captions => self.captions.read(data, start, out) }
    }
    /// What captions show from some moment on, for as long as nothing takes it away. Their lines only come out of `read` once it is known how long they stay.
    pub fn open(&self) -> Option<Line> {
        let c = &self.captions;
        (!c.text.is_empty()).then(|| Line { start: c.since, length: c.first + STAYS - c.since, text: c.text.clone() })
    }
    /// The film goes on somewhere else, where nobody knows what shows.
    pub fn jump(&mut self) { self.captions = Captions { service: self.captions.service, ..Captions::new() } }
}

/// The lines of a TTML file.
pub(crate) fn read_ttml(data: &[u8]) -> Vec<Line> {
    let mut out = Vec::new();
    Ttml::default().read(data, 0, 0, &mut out);
    out
}
/// Whether a file is TTML: XML whose first element is `tt`.
pub(crate) fn is_ttml(data: &[u8]) -> bool {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let Some(first) = data.iter().position(|letter| !letter.is_ascii_whitespace()) else { return false };
    if data[first] != b'<' { return false }
    let mut m = Markup::new(&data[..data.len().min(65536)]);
    while m.next() { if m.kind == Kind::Open { return m.name == b"tt" } }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(kind: Boxed, data: &[u8], start: i64, length: i64) -> Vec<(i64, i64, String)> {
        let mut out = Vec::new();
        Reader::new(kind).read(data, start, length, &mut out);
        out.into_iter().map(|line| (line.start, line.length, String::from_utf8(line.text).unwrap())).collect()
    }
    fn make_box(kind: &str, inside: &[u8]) -> Bytes { [&(inside.len() as u32 + 8).to_be_bytes()[..], kind.as_bytes(), inside].concat() }

    #[test]
    fn web_subtitles_in_boxes() {
        let cue = |settings: &str, text: &str| make_box("vttc", &[make_box("sttg", settings.as_bytes()), make_box("payl", text.as_bytes())].concat());
        let data = [cue("line:10%", "<v Anna>Tom &amp; <i>Jerry</i>"), cue("", "<c.yellow.bg_black>Yes</c> <c>no</c>\n \nmore"),
            cue("line:80% position:10% align:start", "low"), make_box("vtte", b"")].concat();
        assert_eq!(said(Boxed::WebVtt, &data, 1000, 2000), [(1000, 2000, "{\\an8}Tom & <i>Jerry</i>".into()),
            (1000, 2000, "<font color=\"#ffff00\">Yes</font> no\nmore".into()), (1000, 2000, "{\\an1}low".into())]);
    }

    #[test]
    fn markup() {
        let film = br##"<?xml version="1.0"?><tt xmlns:tts="x" ttp:frameRate="25" tts:extent="1280px 720px"><head><styling><style xml:id="s1" tts:fontStyle="italic"/></styling>
            <layout><region xml:id="top" tts:origin="10% 5%" tts:extent="80% 20%"/><region xml:id="low" tts:origin="10% 80%" tts:extent="80% 15%" tts:displayAlign="after"/></layout></head>
            <body><div><!-- a <p> --><p begin="00:00:01.500" end="00:00:02:12" region="low">Hello<br/>  <span style="s1">there</span>
              </p><p begin="3s" dur="500ms" region="top"><span tts:color="#FF0000FF">Up</span> &#x201C;here&#x201D;</p><p begin="75f" end="4s"> </p></div></body></tt>"##;
        assert_eq!(said(Boxed::Ttml, film, 0, 0), [(1500, 980, "Hello\n<i>there</i>".into()),
            (3000, 500, "{\\an8}<font color=\"#FF0000\">Up</font> \u{201C}here\u{201D}".into())]);
        // Counted from the start of the sample, which lasts two seconds.
        assert_eq!(said(Boxed::Ttml, b"<tt><body><p begin='0.5s' end='1s'>One</p></body></tt>", 60000, 2000), [(60500, 500, "One".into())]);
        // The one of the tests of `HiddenSubtitleTests`.
        assert_eq!(said(Boxed::Ttml,
            b"<tt><layout><region xml:id=\"Default\" tts:origin=\"3% 0%\" tts:extent=\"97% 97%\" tts:displayAlign=\"after\" tts:textAlign=\"center\"/></layout><body><div><p\n begin=\"00:00:00.500\"\n end=\"00:00:01.500\"><span region=\"Default\">Hi</span></p></div></body></tt>", 0, 1500),
            [(500, 1000, "Hi".into())]);
        assert!(is_ttml(film) && !is_ttml(b"<html><tt>") && !is_ttml(b"1\n00:00 --> 00:01\n<tt>"));
        for cut in 0..film.len() { said(Boxed::Ttml, &film[..cut], 0, 0); }
    }

    #[test]
    fn captions_of_american_television() {
        let mut reader = Reader::new(Boxed::Captions);
        let (mut out, pairs) = (Vec::new(), |all: &[[u8; 2]]| make_box("cdat", &all.concat()));
        // Written beside what shows, and then shown at once. Every command comes twice.
        reader.read(&pairs(&[[0x14, 0x20], [0x14, 0x20], [0x14, 0x70], [0x14, 0x70], *b"He", *b"y!"]), 1000, 0, &mut out);
        assert!(out.is_empty() && reader.open().is_none());
        reader.read(&pairs(&[[0x14, 0x2F], [0x14, 0x2F]]), 2000, 0, &mut out);
        assert_eq!(reader.open(), Some(Line { start: 2000, length: 16000, text: b"Hey!".to_vec() }));
        reader.read(&pairs(&[[0x14, 0x2C], [0x14, 0x2C]]), 3500, 0, &mut out);
        assert_eq!((&out[..], reader.open()), (&[Line { start: 2000, length: 1500, text: b"Hey!".to_vec() }][..], None));
        // Rolling up: the line before goes up by one. As FFmpeg gives them, with what is wrong by parity.
        out.clear();
        let threes = |all: &[[u8; 2]]| all.iter().flat_map(|two| [0xFC, two[0] | 0x80, two[1] | 0x80]).collect::<Bytes>();
        reader.read(&threes(&[[0x14, 0x25], *b"On", *b"e "]), 5000, 0, &mut out);
        reader.read(&threes(&[[0x14, 0x2D], *b"Tw", *b"o "]), 6000, 0, &mut out);
        assert_eq!(reader.open().map(|line| line.text), Some(b"One\nTwo".to_vec()));
        reader.jump();
        assert_eq!(reader.open(), None);
    }
}
