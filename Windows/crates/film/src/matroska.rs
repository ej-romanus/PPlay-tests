//! What of an MKV is read here, before FFmpeg does and beside it. FFmpeg goes to whatever the file's table of contents names before it says anything about the
//! film, which is a request or two to the far end of the file for nothing but remarks, and it loads all the fonts before the first picture. And some files have
//! an index with holes in it, a wrong one or none, where only the clusters themselves say when they are.

use pplay_reel::{Fault, Seconds};

use crate::store::Reader;

const SEGMENT: u32 = 0x1853_8067;
const CONTENTS: u32 = 0x114D_9B74;
const INFO: u32 = 0x1549_A966;
const TRACKS: u32 = 0x1654_AE6B;
const CLUSTER: u32 = 0x1F43_B675;
const CUES: u32 = 0x1C53_BB6B;
const TAGS: u32 = 0x1254_C367;
const FILES: u32 = 0x1941_A469;
/// So many bytes of fonts are read before the film starts. More comes later.
const MANY_FILES: u64 = 1 << 20;

/// What is known once the first cluster is reached.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Head {
    /// Where the index is, and the first cluster, and since when that runs, in the file's own steps.
    pub cues: Option<u64>, pub cluster: u64, pub start: i64,
    /// Where what comes at a place relative to the film's data really is.
    pub base: u64,
    /// How many billionths of a second a step is.
    pub step: u64,
    /// It says how long it is.
    pub has_length: bool,
    /// Fonts that are left for later: from where, and how many bytes.
    pub files: Option<(u64, u64)>,
    /// What FFmpeg reads as something else.
    pub masks: Vec<(u64, Vec<u8>)>,
}

/// One element of it: its name, where its content begins, and how long that is, unless nobody knew that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Element { pub id: u32, pub body: u64, pub size: Option<u64> }

/// The head of an element.
pub(crate) fn element(bytes: &[u8], at: u64) -> Option<Element> {
    let first = *bytes.first()?;
    let length = first.leading_zeros() as usize + 1;
    if length > 4 || bytes.len() < length { return None }
    let id = bytes[..length].iter().fold(0u32, |all, byte| all << 8 | *byte as u32);
    let (size, count) = number(&bytes[length..])?;
    Some(Element { id, body: at + (length + count) as u64, size })
}
/// A size, and in how many bytes it is written. All ones stand for one that nobody knew.
fn number(bytes: &[u8]) -> Option<(Option<u64>, usize)> {
    let first = *bytes.first()?;
    let length = first.leading_zeros() as usize + 1;
    if length > 8 || bytes.len() < length { return None }
    let value = bytes[1..length].iter().fold(first as u64 & ((1u64 << (8 - length)) - 1), |all, byte| all << 8 | *byte as u64);
    Some(((value != (1u64 << (7 * length)) - 1).then_some(value), length))
}
fn value(bytes: &[u8]) -> u64 { bytes.iter().take(8).fold(0, |all, byte| all << 8 | *byte as u64) }

/// Everything in an element that is there whole: each one's name, where its content begins in `bytes`, and that.
fn inside(bytes: &[u8]) -> impl Iterator<Item = (u32, usize, &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let one = element(bytes.get(at..)?, at as u64)?;
        let (from, size) = (one.body as usize, usize::try_from(one.size?).ok()?);
        let body = bytes.get(from..from.checked_add(size)?)?;
        at = from + size;
        Some((one.id, from, body))
    })
}

fn next(reader: &mut Reader, at: u64) -> Result<Option<Element>, Fault> {
    reader.place(at);
    let mut head = [0; 12];
    let mut come = 0;
    while come < head.len() { match reader.read(&mut head[come..])? { 0 => break, some => come += some } }
    Ok(element(&head[..come], at))
}
fn body(reader: &mut Reader, one: Element, most: u64) -> Result<Option<Vec<u8>>, Fault> {
    let Some(size) = one.size.filter(|size| *size <= most) else { return Ok(None) };
    reader.place(one.body);
    reader.exactly(size as usize)
}

/// What a table of contents names: each thing's name, its place relative to the film's data, and where that name is written.
fn contents(bytes: &[u8], at: u64) -> Vec<(u32, u64, u64)> {
    let mut all = Vec::new();
    for (id, from, entry) in inside(bytes) {
        if id != 0x4DBB { continue }
        let (mut named, mut place) = (None, None);
        for (id, inner, what) in inside(entry) {
            if id == 0x53AB && what.len() == 4 { named = Some((value(what) as u32, at + (from + inner) as u64)) }
            if id == 0x53AC { place = Some(value(what)) }
        }
        if let (Some((named, written)), Some(place)) = (named, place) { all.push((named, place, written)) }
    }
    all
}

/// Reads up to the first cluster, without the fonts if they are large. Nothing for a file that isn't like others, which FFmpeg may look at by itself.
pub(crate) fn look(reader: &mut Reader) -> Result<Option<Head>, Fault> {
    let Some(Element { id: 0x1A45_DFA3, body: at, size: Some(size) }) = next(reader, 0)? else { return Ok(None) };
    let Some(segment) = next(reader, at.saturating_add(size))?.filter(|one| one.id == SEGMENT) else { return Ok(None) };
    let mut head = Head { base: segment.body, step: 1_000_000, ..Head::default() };
    let (mut at, mut named, mut has_tracks) = (segment.body, Vec::new(), false);
    for _ in 0..200 {
        let Some(one) = next(reader, at)? else { return Ok(None) };
        if one.id == CLUSTER {
            head.cluster = at;
            break;
        }
        let Some(size) = one.size else { return Ok(None) };
        match one.id {
            CONTENTS => if let Some(bytes) = body(reader, one, 1 << 20)? { named.extend(contents(&bytes, one.body)) },
            INFO => if let Some(bytes) = body(reader, one, 1 << 20)? {
                for (id, _, what) in inside(&bytes) {
                    if id == 0x2A_D7B1 && value(what) > 0 { head.step = value(what) }
                    if id == 0x4489 { head.has_length = match what.len() { 4 => f32::from_bits(value(what) as u32) > 0.0,
                        8 => f64::from_bits(value(what)) > 0.0, _ => false } }
                }
            },
            TRACKS => has_tracks = true,
            CUES => head.cues = Some(at),
            // A name that means nothing, so that it is passed over.
            FILES if size > MANY_FILES => {
                head.files = Some((one.body, size));
                head.masks.push((at, vec![0x19, 0x41, 0xA4, 0x00]));
            }
            _ => {}
        }
        at = one.body.saturating_add(size);
    }
    if head.cluster == 0 || !has_tracks { return Ok(None) }
    // Some have a second table at the end, which lists the index.
    if head.cues.is_none() && !named.iter().any(|(id, ..)| *id == CUES)
        && let Some((_, place, written)) = named.iter().find(|(id, place, _)| *id == CONTENTS && head.base.saturating_add(*place) > head.cluster).copied()
        && let Ok(Some(one)) = next(reader, head.base + place) && one.id == CONTENTS && let Ok(Some(bytes)) = body(reader, one, 4 << 20) {
        let more = contents(&bytes, one.body);
        if !more.iter().any(|(id, place, _)| ![CUES, TAGS, CLUSTER].contains(id) && head.base.saturating_add(*place) > head.cluster) {
            head.masks.push((written, CLUSTER.to_be_bytes().to_vec())) }
        named.extend(more);
    }
    for (id, place, written) in named {
        let place = head.base.saturating_add(place);
        if id == CUES && head.cues.is_none() { head.cues = Some(place) }
        // FFmpeg doesn't go to what is named a cluster. Those in front are read on the way.
        if matches!(id, CUES | TAGS) && place > head.cluster || id == FILES && head.files.is_some() {
            head.masks.push((written, CLUSTER.to_be_bytes().to_vec())) }
    }
    let first = next(reader, head.cluster)?.map_or(head.cluster, |one| one.body);
    reader.place(first);
    if let Ok(Some(bytes)) = reader.exactly(64) { head.start = time(&bytes).unwrap_or(0) }
    Ok(Some(head))
}

/// The time of a cluster, from the first bytes of its content. A checksum and the like can come before it.
fn time(bytes: &[u8]) -> Option<i64> { inside(bytes).find(|(id, ..)| *id == 0xE7).map(|(_, _, what)| value(what) as i64) }

/// Where the index says that pictures start which need no others: in the file's own steps, and where the cluster of each is. Nothing if there is none to be
/// read.
/// - `track`: the pictures' number. If none of it is listed, all count.
pub(crate) fn index(reader: &mut Reader, head: &Head, track: u64) -> Result<Vec<(i64, u64)>, Fault> {
    let Some(at) = head.cues else { return Ok(Vec::new()) };
    let Some(one) = next(reader, at)?.filter(|one| one.id == CUES) else { return Ok(Vec::new()) };
    let Some(bytes) = body(reader, one, 64 << 20)? else { return Ok(Vec::new()) };
    Ok(listed(&bytes, head.base, track))
}
fn listed(bytes: &[u8], base: u64, track: u64) -> Vec<(i64, u64)> {
    let (mut own, mut all) = (Vec::new(), Vec::new());
    for (id, _, point) in inside(bytes) {
        if id != 0xBB { continue }
        let mut when = None;
        for (id, _, what) in inside(point) {
            if id == 0xB3 { when = i64::try_from(value(what)).ok() }
            let (0xB7, Some(when)) = (id, when) else { continue };
            let (mut number, mut place) = (0, None);
            for (id, _, what) in inside(what) { match id { 0xF7 => number = value(what), 0xF1 => place = base.checked_add(value(what)), _ => {} } }
            let Some(place) = place else { continue };
            if number == track { own.push((when, place)) } else { all.push((when, place)) }
        }
    }
    let mut found = if own.is_empty() { all } else { own };
    found.sort_unstable();
    found.dedup_by_key(|(when, _)| *when);
    found
}

/// The first cluster from a place on, if one comes before another place: where it is, and its time in the file's own steps.
pub(crate) fn cluster(reader: &mut Reader, from: u64, until: u64) -> Result<Option<(u64, i64)>, Fault> {
    const LOOK: usize = 64 << 10;
    let (mut held, mut start, mut looked) = (Vec::<u8>::new(), from, 0);
    let mut part = vec![0; LOOK];
    while start + looked as u64 <= until && start - from < 64 << 20 {
        reader.place(start + held.len() as u64);
        let count = reader.read(&mut part)?;
        held.extend_from_slice(&part[..count]);
        while let Some(found) = held[looked..].windows(4).position(|four| four == CLUSTER.to_be_bytes()).map(|found| found + looked) {
            let at = start + found as u64;
            if at >= until { return Ok(None) }
            if held.len() - found < 76 && count > 0 { break }
            looked = found + 1;
            let Some(one) = element(&held[found..], at) else { continue };
            if let Some(time) = held.get((one.body - start) as usize..).and_then(|left| time(&left[..left.len().min(64)])) { return Ok(Some((at, time))) }
        }
        if count == 0 { return Ok(None) }
        looked = looked.max(held.len().saturating_sub(76));
        // Only the end of it is still needed.
        if looked > 1 << 20 { held.drain(..looked); start += looked as u64; looked = 0 }
    }
    Ok(None)
}

/// How long a film is that doesn't say so, going by the last thing in it. In the file's own steps.
pub(crate) fn ending(reader: &mut Reader, size: u64) -> Result<Option<i64>, Fault> {
    let mut back = 2 << 20;
    loop {
        let (mut at, mut last) = (size.saturating_sub(back), None);
        while let Some((found, time)) = cluster(reader, at, size)? { last = last.max(Some(time)); at = found + 4 }
        if last.is_some() || back >= size || back > 256 << 20 { return Ok(last) }
        back *= 6;
    }
}

/// The fonts of an element that was passed over.
pub(crate) fn files(reader: &mut Reader, at: u64, size: u64) -> Result<Vec<crate::Font>, Fault> {
    let (mut at, end, mut all) = (at, at.saturating_add(size), Vec::new());
    while at < end {
        let Some(one) = next(reader, at)? else { break };
        let Some(size) = one.size else { break };
        // Each of them has its name and its kind first.
        if one.id == 0x61A7 {
            let (mut inner, stop, mut name, mut kind) = (one.body, one.body.saturating_add(size), String::new(), String::new());
            while inner < stop {
                let Some(part) = next(reader, inner)? else { break };
                let Some(size) = part.size else { break };
                let text = |bytes: Option<Vec<u8>>| String::from_utf8_lossy(&bytes.unwrap_or_default()).trim_end_matches('\0').to_owned();
                match part.id {
                    0x466E => name = text(body(reader, part, 4096)?),
                    0x4660 => kind = text(body(reader, part, 4096)?),
                    0x465C if crate::describe::is_font(&name, &kind) => if let Some(data) = body(reader, part, 64 << 20)? {
                        all.push(crate::Font { name: name.clone(), data: data.into() }) },
                    _ => {}
                }
                inner = part.body.saturating_add(size);
            }
        }
        at = one.body.saturating_add(size);
    }
    Ok(all)
}

/// How many seconds so many of the file's own steps are.
pub(crate) fn seconds(steps: i64, step: u64) -> Seconds { steps as f64 * step as f64 / 1e9 }

#[test]
fn elements() {
    assert_eq!(element(&[0x1F, 0x43, 0xB6, 0x75, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], 100), Some(Element { id: CLUSTER, body: 112, size: None }));
    assert_eq!(element(&[0xE7, 0x82, 1, 2], 0), Some(Element { id: 0xE7, body: 2, size: Some(2) }));
    assert_eq!(element(&[0xE7, 0x40], 0), None);
    assert_eq!(element(&[0x00, 0x40], 0), None);
    assert_eq!(time(&[0xBF, 0x84, 1, 2, 3, 4, 0xE7, 0x82, 1, 2]), Some(258));
    // Two places for the pictures, out of order and one twice, and one for the sound.
    let point = |when: u8, track: u8, at: u8| vec![0xBB, 0x8B, 0xB3, 0x81, when, 0xB7, 0x86, 0xF7, 0x81, track, 0xF1, 0x81, at];
    let all = [point(50, 1, 90), point(10, 1, 20), point(10, 1, 20), point(0, 2, 5)].concat();
    assert_eq!(listed(&all, 1000, 1), [(10, 1020), (50, 1090)]);
    assert_eq!(listed(&all, 1000, 2), [(0, 1005)]);
    assert_eq!(listed(&all[..30], 1000, 1), [(10, 1020), (50, 1090)]);
    assert!(listed(&[0xBB, 0xFF, 0xFF], 0, 1).is_empty());
}
