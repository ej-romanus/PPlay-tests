//! What is done to the letters of a line before libass gets it. Lines are bytes, because what comes out of files isn't always what it says it is.

use encoding_rs::{Encoding, UTF_16BE, UTF_16LE};

/// What C's `strtod` takes for a number at the start, and how many letters it takes. 0 of them if there is none.
pub(crate) fn number(text: &[u8]) -> (f64, usize) {
    let from = text.iter().take_while(|letter| letter.is_ascii_whitespace()).count();
    let mut at = from;
    let digits = |at: &mut usize| { let begin = *at; while text.get(*at).is_some_and(u8::is_ascii_digit) { *at += 1 } *at - begin };
    if matches!(text.get(at), Some(b'+' | b'-')) { at += 1 }
    let mut count = digits(&mut at);
    if text.get(at) == Some(&b'.') {
        at += 1;
        let after = digits(&mut at);
        if after == 0 && count == 0 { return (0.0, 0) }
        count += after;
    }
    if count == 0 { return (0.0, 0) }
    if matches!(text.get(at), Some(b'e' | b'E')) {
        let mut end = at + 1;
        if matches!(text.get(end), Some(b'+' | b'-')) { end += 1 }
        if digits(&mut end) > 0 { at = end }
    }
    let value = std::str::from_utf8(&text[from..at]).ok().and_then(|number| number.parse().ok()).unwrap_or(0.0);
    (value, at)
}
/// The same for whole numbers.
pub(crate) fn whole(text: &[u8]) -> (i64, usize) {
    let from = text.iter().take_while(|letter| letter.is_ascii_whitespace()).count();
    let mut at = from + matches!(text.get(from), Some(b'+' | b'-')) as usize;
    let begin = at;
    let mut value = 0i64;
    while let Some(digit) = text.get(at).filter(|letter| letter.is_ascii_digit()) { value = value.saturating_mul(10).saturating_add((digit - b'0') as i64);
        at += 1 }
    if at == begin { return (0, 0) }
    (if text[from] == b'-' { -value } else { value }, at)
}
pub(crate) fn find(text: &[u8], what: &[u8]) -> Option<usize> { text.windows(what.len()).position(|part| part == what) }
fn find_from(text: &[u8], from: usize, letter: u8) -> Option<usize> { text.get(from..)?.iter().position(|one| *one == letter).map(|at| at + from) }

/// A letter in UTF-8. Nothing for what is none.
pub(crate) fn put(out: &mut Vec<u8>, letter: u32) {
    if let Some(letter) = char::from_u32(letter) { out.extend_from_slice(letter.encode_utf8(&mut [0; 4]).as_bytes()) }
}

/// Where the text of an event begins, after `count` commas.
pub(crate) fn after_commas(line: &[u8], count: usize) -> Option<usize> {
    let mut at = 0;
    for _ in 0..count { at = find_from(line, at, b',')? + 1 }
    Some(at)
}

/// Everything but the words of one line, "order,layer,style,name,left,right,vertical,effect,text", goes. `None` where no words are left, and for drawings.
pub(crate) fn only_words(line: &[u8]) -> Option<Vec<u8>> {
    let text = &line[after_commas(line, 8)?..];
    let mut out = format!("{},0,Default,,0,0,0,,", whole(line).0 as i32).into_bytes();
    let (mut has_words, mut at) = (false, 0);
    while at < text.len() {
        if text[at] == b'{' && let Some(end) = find_from(text, at, b'}') {
            if text[at..end].windows(3).any(|part| part[0] == b'\\' && part[1] == b'p' && (b'1'..=b'9').contains(&part[2])) { return None }      // a drawing
            at = end + 1;
            continue;
        }
        out.push(text[at]);
        has_words |= text[at] > b' ';
        at += 1;
    }
    has_words.then_some(out)
}

// Only what is said

/// The letter at a place, and how many bytes it takes.
fn letter_at(text: &[u8], at: usize) -> (u32, usize) {
    let first = text.get(at).copied().unwrap_or(0) as u32;
    let more = if first < 0x80 { 0 } else if first >> 5 == 6 { 1 } else if first >> 4 == 14 { 2 } else if first >> 3 == 30 { 3 } else { 0 };
    let (mut letter, mut size) = (if more > 0 { first & (0x3F >> more) } else { first }, 1);
    while size <= more && text.get(at + size).is_some_and(|byte| byte >> 6 == 2) { letter = letter << 6 | (text[at + size] & 0x3F) as u32; size += 1 }
    (letter, size)
}
fn is_capital(letter: u32) -> bool {
    matches!(letter, 0x41..=0x5A | 0xC0..=0xD6 | 0xD8..=0xDE | 0x386..=0x38F | 0x391..=0x3AB | 0x400..=0x42F) || (0x100..0x180).contains(&letter)
        && letter & 1 == 0
}
/// Neither a letter nor a digit, in any language.
fn is_sign(letter: u32) -> bool {
    letter < 0x30 || (0x3A..0x41).contains(&letter) || (0x5B..0x61).contains(&letter) || (0x7B..0xC0).contains(&letter)
        || (0x2000..0x2070).contains(&letter) || is_music(letter) || (0x3000..=0x3003).contains(&letter)
}
fn is_music(letter: u32) -> bool { (0x2669..=0x266C).contains(&letter) }
fn is_dash(letter: u32) -> bool { letter == b'-' as u32 || (0x2010..=0x2015).contains(&letter) }

const SPACE: u32 = b' ' as u32;

#[derive(Clone, Copy, PartialEq)]
enum Is { Shown, Tag, Break, Gone }

/// Takes out of a text what is only for those who can't hear it: "[door creaks]", "(sighs)", "ANNA:", and signs for music without words. Breaks are `\N`, and
/// what stands in {} stays. Says whether there is anything left.
pub fn only_said(text: &mut Vec<u8>) -> bool {
    let n = text.len();
    let mut is = vec![Is::Shown; n + 1];
    let mut i = 0;
    while i < n {
        if text[i] == b'\\' && i + 1 < n {
            if matches!(text[i + 1], b'N' | b'n') { (is[i], is[i + 1]) = (Is::Break, Is::Break) }
            i += 1;
        } else if text[i] == b'{' && let Some(end) = find_from(text, i, b'}') {
            is[i..=end].fill(Is::Tag);
            i = end;
        }
        i += 1;
    }
    let mut has_changed = false;
    i = 0;
    while i < n {
        if is[i] != Is::Shown { i += 1; continue }
        // Japanese has wide ones.
        let (open, size) = letter_at(text, i);
        let close = match open { 0x5B => 0x5D, 0x28 => 0x29, 0xFF08 => 0xFF09, 0xFF3B => 0xFF3D, _ => { i += size; continue } };
        let (mut depth, mut end, mut step, mut is_small, mut words, mut letters) = (0, i, 1, 0, 0, 0);
        while end < n {
            step = 1;
            if is[end] == Is::Shown {
                let (letter, size) = letter_at(text, end);
                step = size;
                letters += 1;
                if letter == open { depth += 1 } else {
                    if letter == close { depth -= 1; if depth == 0 { break } }
                    if (0x61..=0x7A).contains(&letter) || letter >= 0x80 { is_small = 1 }
                }
                if letter == SPACE { words += is_small; is_small = 0 }
            } else if is[end] == Is::Break { words += is_small; is_small = 0 }
            end += step;
        }
        if end >= n { i += size; continue }                // it never ends
        // A longer one is something that somebody says. Those with wide ones have no spaces between their words.
        if (open == 0x28 && words + is_small > 4) || (open == 0xFF08 && letters > 22) { i = end + step; continue }
        for one in &mut is[i..end + step] { if *one != Is::Tag { *one = Is::Gone } }
        has_changed = true;
        i = end + step;
    }
    // One line after another. A dash says that somebody else speaks.
    let (mut spoken, mut dashes, mut before, mut alone) = (0, 0, 0, None);
    let mut names = Vec::new();
    let mut from = 0;
    while from <= n {
        let to = (from..n).find(|at| is[*at] == Is::Break).unwrap_or(n);
        let mut was_touched = is[from..to].contains(&Is::Gone);
        let skip = |is: &[Is], text: &[u8], mut at: usize| { while at < to && (is[at] != Is::Shown || text[at] == b' ') { at += 1 } at };
        let (mut at, mut start, mut dash) = (skip(&is, text, from), from, None);
        if at < to && let (letter, size) = letter_at(text, at) && is_dash(letter) {
            dash = Some((at, size));
            start = at + size;
            at = skip(&is, text, start);
        }
        // A name in capitals, and not "AT 10:30". Many languages have none, and there it could be anything.
        let (mut name, mut letters, mut seen, mut i) = (0, 0, 0, at);
        while i < to && seen < 32 {
            if is[i] != Is::Shown { i += 1; continue }
            let (letter, size) = letter_at(text, i);
            seen += 1;
            if letter == b':' as u32 {
                let next = (i + 1..to).find(|at| is[*at] == Is::Shown);
                if letters > 1 && !next.is_some_and(|next| text[next].is_ascii_digit()) { name = i + 1 }
                break;
            }
            if is_capital(letter) { letters += 1 } else if !is_sign(letter) && !(0x30..=0x39).contains(&letter) { break }
            i += size;
        }
        for one in at..name { if is[one] == Is::Shown { is[one] = Is::Gone; was_touched = true } }
        // What is left, without the spaces that have nothing between them any more.
        let (mut end, mut has_words, mut has_music, mut last) = (None, false, false, if dash.is_none() { SPACE } else { b'-' as u32 });
        let mut i = start;
        while i < to {
            if is[i] != Is::Shown { i += 1; continue }
            let (letter, size) = letter_at(text, i);
            if was_touched && letter == SPACE && last == SPACE { is[i] = Is::Gone; i += size; continue }
            last = letter;
            if letter != SPACE {
                if is_music(letter) || letter == b'#' as u32 { has_music = true } else if !was_touched || !is_sign(letter) { has_words = true }
                end = Some(i + size);
            }
            i += size;
        }
        before += dash.is_some() as i32;
        // Music that has words is a song.
        if !has_words && (has_music || was_touched || end.is_none()) {
            for one in &mut is[from..to] { if *one != Is::Tag { *one = Is::Gone } }
            has_changed = true;
        } else {
            if was_touched { for one in &mut is[end.unwrap_or(from).min(to)..to] { if *one == Is::Shown { *one = Is::Gone } } }
            if spoken > 0 { is[from - 2..from].fill(Is::Break) }
            if let Some(dash) = dash { alone = (spoken == 0).then_some(dash); dashes += 1 }
            else if name > 0 && names.len() < 8 && is[at] == Is::Gone && is[at + 1] == Is::Gone { names.push(at) }
            spoken += 1;
        }
        has_changed |= was_touched;
        if to < n { is[to..to + 2].fill(Is::Gone) }
        from = to + 2;
    }
    // Whoever is left alone needs no dash, and two who lost their names do.
    if dashes == 1 && before > 1 && let Some((alone, size)) = alone {
        let mut i = alone;
        while i < n && (i < alone + size || is[i] != Is::Shown || text[i] == b' ') { if is[i] == Is::Shown { is[i] = Is::Gone } i += 1 }
    }
    if names.len() > 1 { for at in names { text[at..at + 2].copy_from_slice(b"- "); is[at..at + 2].fill(Is::Shown) } }
    if has_changed { let mut place = 0; text.retain(|_| { place += 1; is[place - 1] != Is::Gone }) }
    spoken > 0
}

// Plain lines

/// Where WebVTT's settings put a line: 8 above, 5 in the middle, or 2. The same as `mp4::key_vtt`, without the sides.
pub(crate) fn place_of(settings: &[u8]) -> u8 {
    let Some(at) = find(settings, b"line:") else { return 2 };
    let (line, size) = number(&settings[at + 5..]);
    if size == 0 { return 2 }
    if settings.get(at + 5 + size) == Some(&b'%') { if line < 33.0 { 8 } else if line < 60.0 { 5 } else { 2 } }
        else if (0.0..6.0).contains(&line) { 8 } else { 2 }
}

/// What "amp", "#39" or "#x201C" stands for, or 0.
pub(crate) fn named(name: &[u8]) -> u32 {
    if let Some(code) = name.strip_prefix(b"#") {
        let (digits, base) = match code.first() { Some(b'x' | b'X') => (&code[1..], 16), _ => (code, 10) };
        let size = digits.iter().take_while(|digit| (**digit as char).is_digit(base)).count();
        return std::str::from_utf8(&digits[..size]).ok().and_then(|digits| u32::from_str_radix(digits, base).ok()).unwrap_or(0);
    }
    match name { b"amp" => b'&' as u32, b"lt" => b'<' as u32, b"gt" => b'>' as u32, b"quot" => b'"' as u32, b"apos" => b'\'' as u32, b"nbsp" => 0xA0,
        b"lrm" => 0x200E, b"rlm" => 0x200F, _ => 0 }
}

/// "&amp;" and the like become the letters they stand for. Neither of FFmpeg's readers for plain lines knows all of them.
fn without_entities(text: &[u8], out: &mut Vec<u8>) {
    let mut at = 0;
    while at < text.len() {
        let end = if text[at] == b'&' { find_from(text, at, b';').filter(|end| (3..10).contains(&(end - at))) } else { None };
        let letter = end.map_or(0, |end| named(&text[at + 1..end]));
        // These would be marks, and what is no letter stays as it was written.
        if letter < SPACE || char::from_u32(letter).is_none() || matches!(letter, 0x7B | 0x7D | 0x5C) { out.push(text[at]); at += 1; continue }
        put(out, letter);
        at = end.unwrap_or(at) + 1;
    }
}

/// The viewer's font and size count, also when a line of an SRT asks for its own. Everything else in the braces stays.
fn without_fonts(text: &[u8]) -> Vec<u8> {
    let (mut out, mut at) = (Vec::with_capacity(text.len()), 0);
    while at < text.len() {
        let end = if text[at..].starts_with(b"{\\") { find_from(text, at, b'}') } else { None };
        let Some(end) = end else { out.push(text[at]); at += 1; continue };
        let open = out.len();
        out.push(b'{');
        at += 1;
        while at < end {
            let is_font = text[at..].starts_with(b"\\fn");
            if is_font || text[at..].starts_with(b"\\fs") && !matches!(text.get(at + 3), Some(b'c' | b'p')) {
                at += 3;
                while at < end && text[at] != b'\\' && (is_font || text[at] != b')') { at += 1 }
            } else { out.push(text[at]); at += 1 }
        }
        at += 1;
        if out.len() == open + 1 { out.truncate(open) } else { out.push(b'}') }
    }
    out
}

/// A plain line as FFmpeg gives it, with its place in front of the words.
/// - `has_fonts`: whether it can name fonts, as SRT does.
pub(crate) fn plain_words(line: &[u8], key: u8, has_fonts: bool) -> Option<Vec<u8>> {
    let begin = after_commas(line, 8)?;
    let mut out = Vec::with_capacity(line.len() + 8);
    out.extend_from_slice(&line[..begin]);
    if key != 2 { out.extend_from_slice(&[b'{', b'\\', b'a', b'n', b'0' + key, b'}']) }
    if has_fonts { without_entities(&without_fonts(&line[begin..]), &mut out) } else { without_entities(&line[begin..], &mut out) }
    Some(out)
}

/// What somebody would read of an event's text: no marks, no drawings, and real breaks.
pub fn read_aloud(text: &[u8]) -> String {
    let (mut out, mut at, mut draws) = (Vec::with_capacity(text.len()), 0, false);
    while at < text.len() {
        if text[at] == b'{' && let Some(end) = find_from(text, at, b'}') {
            for part in text[at..end].windows(3) { if part[0] == b'\\' && part[1] == b'p' && part[2].is_ascii_digit() { draws = part[2] != b'0' } }
            at = end + 1;
            continue;
        }
        let code = if text[at] == b'\\' { text.get(at + 1) } else { None };
        match code {
            Some(b'N' | b'n') => { out.push(b'\n'); at += 2 }
            Some(b'h') => { out.push(b' '); at += 2 }
            _ => { if !draws { out.push(text[at]) } at += 1 }
        }
    }
    String::from_utf8_lossy(&out).lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
}

// Which letters a file has

/// Whether it can be UTF-8. A letter that is cut off at the end doesn't count against it.
pub(crate) fn is_utf8(text: &[u8]) -> bool { std::str::from_utf8(text).map_or_else(|error| error.error_len().is_none(), |_| true) }

/// Some programs write UTF-16 without the mark at its beginning. Its digits and spaces are half zeros, which no other text has.
fn wide_order(text: &[u8]) -> Option<&'static Encoding> {
    let seen = &text[..text.len().min(4096)];
    if seen.len() < 16 { return None }
    let mut zeros = [0; 2];
    for (place, byte) in seen.iter().enumerate() { zeros[place & 1] += (*byte == 0) as usize }
    if zeros[0] > seen.len() / 8 && zeros[0] > 4 * zeros[1] { return Some(UTF_16BE) }
    (zeros[1] > seen.len() / 8 && zeros[1] > 4 * zeros[0]).then_some(UTF_16LE)
}

/// The same text in UTF-8, or `None` if it is that already.
/// - `sample`: tells which letters it has. It can be more than the text itself.
pub(crate) fn as_utf8(text: &[u8], sample: &[u8]) -> Option<Vec<u8>> {
    let from = if text.starts_with(&[0xFF, 0xFE]) { UTF_16LE } else if text.starts_with(&[0xFE, 0xFF]) { UTF_16BE }
        else if let Some(wide) = wide_order(text) { wide }
        else if is_utf8(text) { return None } else {
            // What Firefox uses for the same. The Apple app has uchardet.
            let mut guess = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
            guess.feed(&sample[..sample.len().min(1 << 20)], true);
            guess.guess(None, chardetng::Utf8Detection::Deny)
        };
    let (made, has_faults) = from.decode_without_bom_handling(text);
    // One damaged letter shouldn't lose the rest.
    Some(if has_faults { made.replace('\u{FFFD}', "?") } else { made.into_owned() }.into_bytes())
}

// Files that FFmpeg's readers don't take

/// A time as people and programs write it: "00:01:02,500", "1:02.5" or "00:01:02:500". In milliseconds, and how many letters it takes.
fn loose_time(text: &[u8]) -> Option<(i64, usize)> {
    let mut at = text.iter().take_while(|letter| matches!(letter, b' ' | b'\t')).count();
    let (mut part, mut parts, mut has_dot) = ([0i64; 4], 0, false);
    while parts < 4 {
        if !text.get(at).is_some_and(u8::is_ascii_digit) { return None }
        let (value, digits) = whole(&text[at..]);
        part[parts] = value;
        parts += 1;
        at += digits;
        if has_dot || parts == 4 { for _ in digits..3 { part[parts - 1] *= 10 } has_dot = true; break }
        match text.get(at) { Some(b',' | b'.') => has_dot = true, Some(b':') => {}, _ => break }
        at += 1;
    }
    let count = parts - has_dot as usize;
    if count < 2 { return None }
    let mut time = 0;
    for value in &part[..count] { if *value > 99999 { return None } time = time * 60 + value }
    Some((time * 1000 + if has_dot { part[parts - 1].min(999) } else { 0 }, at))
}

/// What FFmpeg's readers don't take, as an SRT: those without numbers or with odd times, MicroDVD ("{25}{50}Hello|there", in pictures) and MPL2
/// ("[10][20]Hello|there", in tenths of a second). `None` when there is nothing like that.
pub(crate) fn as_srt(text: &[u8]) -> Option<Vec<u8>> {
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let text = &text[..text.iter().position(|letter| *letter == 0).unwrap_or(text.len())];
    let mut out = Vec::with_capacity(text.len() + text.len() / 4);
    let (mut rate, mut count, mut is_open) = (24000.0 / 1001.0, 0, false);
    let mut digits: Option<&[u8]> = None;       // a line of nothing else is the next one's number, or something that is said
    let times = |out: &mut Vec<u8>, count: &mut i32, start: i64, end: i64| {
        *count += 1;
        let clock = |t: i64| format!("{:02}:{:02}:{:02},{:03}", t / 3_600_000, t / 60_000 % 60, t / 1000 % 60, t % 1000);
        out.extend_from_slice(format!("\n\n{count}\n{} --> {}", clock(start), clock(end)).as_bytes());
    };
    let mut rest = Some(text);
    while let Some(now) = rest {
        let size = now.iter().position(|letter| matches!(letter, b'\r' | b'\n')).unwrap_or(now.len());
        let line = &now[..size];
        rest = (size < now.len()).then(|| &now[size + if now[size..].starts_with(b"\r\n") { 2 } else { 1 }..]);
        if let Some(arrow) = find(line, b"-->") && let (Some((start, _)), Some((end, _))) = (loose_time(line), loose_time(&line[arrow + 3..])) {
            times(&mut out, &mut count, start, end);
            (is_open, digits) = (true, None);
            continue;
        }
        let mark = match line.first() { Some(b'{') => b'}', Some(b'[') => b']', _ => 0 };
        if mark != 0 && !is_open {
            let (first, size) = whole(&line[1..]);
            let mut at = 1 + size;
            if size == 0 || line.get(at) != Some(&mark) || line.get(at + 1) != line.first() || first < 0 { continue }
            at += 2;
            let (last, size) = whole(&line[at..]);
            at += size;
            if line.get(at) != Some(&mark) || last < 0 { continue }
            at += 1;
            // The first line can say how many pictures a second there are.
            if mark == b'}' && first <= 1 && last <= 1 && size > 0 { let said = number(&line[at..]).0;
                if (10.0..=120.0).contains(&said) { rate = said } continue }
            let each = if mark == b'}' { 1000.0 / rate } else { 100.0 };
            let start = (first as f64 * each).round() as i64;
            times(&mut out, &mut count, start, if size == 0 { start + 3000 } else { (last as f64 * each).round() as i64 });
            for mut part in line[at..].split(|letter| *letter == b'|') {
                // "{y:i}" and the like
                while part.len() > 2 && part[0] == b'{' && part[2] == b':' && let Some(end) = find_from(part, 0, b'}') { part = &part[end + 1..] }
                match part.strip_prefix(b"/") {
                    Some(part) if mark == b']' => { out.extend_from_slice(b"\n<i>"); out.extend_from_slice(part); out.extend_from_slice(b"</i>") }
                    _ => { out.push(b'\n'); out.extend_from_slice(part) }
                }
            }
        } else if is_open {
            if let Some(digits) = digits { out.push(b'\n'); out.extend_from_slice(digits) }
            digits = (!line.is_empty() && line.iter().all(|letter| letter.is_ascii_digit() || *letter == b' ')).then_some(line);
            if !line.is_empty() && digits.is_none() { out.push(b'\n'); out.extend_from_slice(line) }
        }
    }
    if let Some(digits) = digits { out.push(b'\n'); out.extend_from_slice(digits) }
    if count == 0 { return None }
    out.extend_from_slice(b"\n\n");
    Some(out)
}
