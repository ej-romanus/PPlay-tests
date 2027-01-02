//! Subtitles that are pictures: of Blu-rays (PGS), DVDs (VobSub) and broadcasts (DVB). They are decoded when they are due, and can build on the ones before.

use std::collections::HashSet;
use std::sync::Arc;

use pplay_reel::ff::{CodecId, Packet, Parameters, ffi::AVCodecID};

use crate::decode::{Decoder, Picture};
use crate::free::Room;
use crate::look::{Force, Look};
use crate::page::{Page, Part, Patch, mixed, print_of, shelves};
use crate::track::{Drawn, Frame};

/// Hardly any film has this much. What is dropped only comes back when the track is chosen again.
const MOST: usize = 128 << 20;

struct Stored { start: i64, length: i64, packet: Packet }

pub(crate) struct Pictures {
    codec: CodecId,
    decoder: Decoder,
    /// The second of two, which always has the viewer's size.
    is_plain: bool,
    stored: Vec<Stored>, held: usize, known: HashSet<u64>,
    /// Which one shows, and until when.
    shown: Option<usize>, until: i64,
    pictures: Vec<Picture>,
    /// The pictures as they are drawn, with the scale that they were made for and which patch is whose.
    part: Option<(f64, Part)>,
    look: Look, frame: Frame, film: (i32, i32),
}

impl Pictures {
    pub fn open(codec: CodecId, setup: Option<&Parameters>, is_plain: bool, look: &Look) -> Option<Pictures> {
        Some(Pictures { codec, decoder: Decoder::new(codec, setup)?, is_plain, stored: Vec::new(), held: 0, known: HashSet::new(), shown: None, until: 0,
            pictures: Vec::new(), part: None, look: look.clone(),
            frame: Frame::default(), film: (0, 0) })
    }
    pub fn set_look(&mut self, look: &Look) {
        if self.look.style.is_grey != look.style.is_grey { self.shown = None }
        if self.look.style.softness != look.style.softness { self.part = None }
        self.look = look.clone();
    }
    pub fn set_frame(&mut self, frame: Frame) { self.frame = frame; self.film = frame.film }

    /// Says from when to when something may look different now.
    /// - `length`: in milliseconds like the start. Below 0 if nobody knows, and then it stays until the next one.
    pub fn add(&mut self, packet: &Packet, start: i64, length: i64) -> Option<(i64, i64)> {
        let bytes = packet.bytes();
        if bytes.is_empty() || !self.known.insert(print_of(mixed(start as u64, 0), bytes)) { return None }
        let mut at = self.stored.partition_point(|one| one.start <= start);
        self.held += bytes.len();
        self.stored.insert(at, Stored { start, length, packet: packet.clone() });
        if self.shown.is_some_and(|shown| at <= shown) { self.shown = None }        // what follows may build on it
        while self.held > MOST && self.stored.len() > 1 {
            let is_first = if self.shown.is_some_and(|shown| shown <= self.stored.len() / 2) { false } else { at > 0 };
            let gone = self.stored.remove(if is_first { 0 } else { self.stored.len() - 1 });
            self.held -= gone.packet.bytes().len();
            self.known.remove(&print_of(mixed(gone.start as u64, 0), gone.packet.bytes()));
            if is_first { at -= 1; self.shown = self.shown.and_then(|shown| shown.checked_sub(1)) } else if self.shown == Some(self.stored.len()) {
                self.shown = None }
        }
        Some((start, self.stored.get(at + 1).map_or(i64::MAX, |next| next.start)))
    }

    /// Blu-ray subtitles say where decoding can begin: the first segment's state is an epoch or acquisition point.
    fn can_begin(&self, at: usize) -> bool {
        if self.codec != AVCodecID::AV_CODEC_ID_HDMV_PGS_SUBTITLE { return self.codec == AVCodecID::AV_CODEC_ID_DVD_SUBTITLE }
        matches!(self.stored[at].packet.bytes(), [0x16, _, _, _, _, _, _, _, _, _, state, ..] if state & 0xC0 != 0)
    }
    fn decode(&mut self, at: usize, wants: bool) {
        let one = &self.stored[at];
        // Most don't say how long they stay. After a skip the one that ends them can be missing, so they get a minute, as in mpv.
        if wants { self.pictures.clear(); self.part = None; self.until = one.start + if one.length > 0 { one.length } else { 60_000 } }
        let Some((pictures, stays)) = self.decoder.pictures(&one.packet, one.start, wants, self.look.style.is_grey) else { return };
        if !wants { return }
        if one.length <= 0 && let Some(stays) = stays { self.until = one.start + stays }
        self.pictures = pictures;
    }

    pub fn draw(&mut self, now: i64) -> Drawn {
        let next = self.stored.partition_point(|one| one.start <= now);
        let ends = self.stored.get(next).map_or(i64::MAX, |one| one.start);
        let Some(at) = next.checked_sub(1) else { return Drawn { parts: Vec::new(), from: i64::MIN, to: ends, moves: false } };
        if self.shown != Some(at) {
            let from = match self.shown {
                Some(shown) if at > shown && at - shown <= 16 => shown + 1,
                _ => {
                    let mut from = at;
                    while from > 0 && at - from < 96 && !self.can_begin(from) { from -= 1 }
                    self.decoder.clear();
                    from
                }
            };
            for one in from..=at { self.decode(one, one == at) }
            self.shown = Some(at);
        }
        if now >= self.until { return Drawn { parts: Vec::new(), from: self.until.max(self.stored[at].start), to: ends, moves: false } }
        let parts = if self.pictures.is_empty() || self.frame.w <= 0 || self.frame.h <= 0 { Vec::new() } else { vec![self.placed()] };
        Drawn { parts, from: self.stored[at].start, to: ends.min(self.until), moves: false }
    }

    fn placed(&mut self) -> Part {
        let is_disc = self.codec == AVCodecID::AV_CODEC_ID_HDMV_PGS_SUBTITLE;
        let size = self.decoder.size();
        let (mut across, mut down) = (if size.0 > 0 { size.0 } else { self.film.0 }, if size.1 > 0 { size.1 } else { self.film.1 });
        if across <= 0 || down <= 0 { (across, down) = if is_disc { (1920, 1080) } else { (720, 576) } }
        let (frame, style) = (self.frame, &self.look.style);
        let (wide, high, h) = (frame.wide(), frame.high(), frame.h as f64);
        let y_scale = high / down as f64;
        let x_scale = if is_disc { y_scale } else { wide / across as f64 };
        let left = frame.left as f64 + (wide - across as f64 * x_scale) / 2.0;
        let grow = if self.is_plain || self.look.force != Force::No { style.scale } else { 1.0 };
        let half = down / 2;
        let mut places: Vec<[f64; 4]> = self.pictures.iter().map(|p| {
            let (w, h) = (p.w as f64 * x_scale * grow, p.h as f64 * y_scale * grow);
            [left + (p.x as f64 + p.w as f64 / 2.0) * x_scale - w / 2.0, frame.top as f64 + (p.y as f64 + p.h as f64 / 2.0) * y_scale - h / 2.0, w, h]
        }).collect();
        let on_screen = |y: f64, high: f64| y.min(h - high).max(0.0);
        // What is at the top is no speech.
        let (speech, others): (Vec<usize>, Vec<usize>) = (0..places.len()).partition(|at| self.pictures[*at].y >= half);
        for at in others { places[at][1] = on_screen(places[at][1], places[at][3]) }
        match &style.free {
            None => {
                // 96 is where nobody moved them
                let lift = if self.is_plain || self.look.is_moved() { 100.0 - style.pos } else { (96.0 - style.pos).max(0.0) } / 100.0 * h;
                for at in speech { places[at][1] = on_screen(places[at][1] - lift, places[at][3]) }
            }
            // Pictures can't break into more lines. They stay on the screen, and get smaller where they are too large for it.
            Some(free) if !speech.is_empty() => {
                let b = speech.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b,
                    at| { let p = places[*at]; [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0] + p[2]), b[3].max(p[1] + p[3])] });
                if b[2] > b[0] && b[3] > b[1] {
                    let line = (0.072 * high * style.scale).max(0.01);
                    let room = Room::of(&frame, &self.look, free, line);
                    let small = (room.widest / (b[2] - b[0])).min(line.max(room.bottom - room.top) / (b[3] - b[1])).min(1.0);
                    let (wide, high) = ((b[2] - b[0]) * small, (b[3] - b[1]) * small);
                    let (x, y) = ((room.middle_of(&frame, free, wide) - wide / 2.0).round_ties_even(), room.top_of(&frame, &self.look, free, high)
                        .round_ties_even());
                    for at in speech { let p = &mut places[at]; *p = [x + (p[0] - b[0]) * small, y + (p[1] - b[1]) * small, p[2] * small, p[3] * small] }
                }
            }
            Some(_) => {}
        }
        // How much softer and how much smaller the page has to be depends on how large they are drawn.
        let scale = places[0][3] / self.pictures[0].h as f64;
        let halves = (0..4).take_while(|n| scale * f64::from(1 << n) < 0.5).count();
        let key = if style.softness > 0.0 { scale } else { halves as f64 };
        if self.part.as_ref().is_none_or(|part| part.0 != key) {
            self.part = Some((key, Pictures::laid(&self.pictures, style.softness / scale.max(0.01), halves))) }
        let mut part = self.part.as_ref().map(|part| part.1.clone()).unwrap_or_else(|| Part { page: Page::empty(), patches: Vec::new(), print: 0 });
        for (patch, place) in part.patches.iter_mut().zip(&places) { patch.to = place.map(|value| value as f32) }
        part
    }

    /// All of them on one page, each with one more dot on every side, which is the same as its last.
    fn laid(pictures: &[Picture], softness: f64, halves: usize) -> Part {
        let made: Vec<(usize, usize, Vec<[u8; 4]>)> = pictures.iter().map(|one| {
            let (mut w, mut h, mut dots) = (one.w as usize, one.h as usize, one.dots.as_chunks::<4>().0.to_vec());
            // Three small averages look like the soft edge mpv gives them.
            if softness > 0.0 { let size = ((softness * 1.2).round().max(1.0) as usize) | 1; if size > 1 { dots = tent(&dots, w, h, size / 2); } }
            // Drawn much smaller, a dot would only see a few of those that it stands for.
            for _ in 0..halves { if w < 2 || h < 2 { break } (w, h, dots) = halved(&dots, w, h) }
            (w, h, dots)
        }).collect();
        let ((width, height), places) = shelves(&made.iter().map(|one| (one.0 as u32 + 2, one.1 as u32 + 2)).collect::<Vec<_>>());
        let mut page = Page::clear(width, height);
        let all = page.bytes.as_chunks_mut::<4>().0;
        for ((w, h, dots), (x, y)) in made.iter().zip(&places) {
            for row in 0..h + 2 {
                let from = &dots[row.saturating_sub(1).min(h - 1) * w..][..*w];
                let to = &mut all[(*y as usize + row) * width as usize + *x as usize..][..w + 2];
                (to[0], to[w + 1]) = (from[0], from[w - 1]);
                to[1..=*w].copy_from_slice(from);
            }
        }
        let patches = made.iter().zip(places).map(|((w, h, _), (x, y))| Patch { from: [x + 1, y + 1, *w as u32, *h as u32], to: [0.0; 4] }).collect();
        Part { page: Arc::new(page), patches, print: 0 }
    }
}

/// Each dot with those around it, the nearer the more.
fn tent(dots: &[[u8; 4]], w: usize, h: usize, reach: usize) -> Vec<[u8; 4]> {
    let all = ((reach + 1) * (reach + 1)) as u32;
    let along = |from: &[[u8; 4]], count: usize, step: usize, lines: usize, next: usize| {
        let mut to = vec![[0; 4]; from.len()];
        for line in 0..lines { for at in 0..count {
            let mut sum = [all / 2; 4];
            for n in 0..=2 * reach {
                let (near, weight) = ((at + n).saturating_sub(reach).min(count - 1), (reach + 1 - n.abs_diff(reach)) as u32);
                for (sum, value) in sum.iter_mut().zip(from[line * next + near * step]) { *sum += value as u32 * weight }
            }
            to[line * next + at * step] = sum.map(|sum| (sum / all) as u8);
        } }
        to
    };
    along(&along(dots, w, 1, h, w), h, w, w, 1)
}
fn halved(dots: &[[u8; 4]], w: usize, h: usize) -> (usize, usize, Vec<[u8; 4]>) {
    let (wide, high) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = Vec::with_capacity(wide * high);
    for y in 0..high { for x in 0..wide {
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| dots[(y * 2 + b).min(h - 1) * w + (x * 2 + a).min(w - 1)]);
        out.push(std::array::from_fn(|at| ((four.iter().map(|dot| dot[at] as u32).sum::<u32>() + 2) / 4) as u8));
    } }
    (wide, high, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn softer_and_smaller() {
        let mut dots = vec![[0; 4]; 25];
        dots[12] = [255; 4];
        let soft = tent(&dots, 5, 5, 1);
        assert_eq!((soft[12][0], soft[11][0], soft[6][0], soft[10][0]), (64, 32, 16, 0));
        assert_eq!(tent(&vec![[200; 4]; 25], 5, 5, 3), vec![[200; 4]; 25]);
        let (w, h, half) = halved(&[[0; 4], [100; 4], [200; 4], [100; 4], [100; 4], [200; 4]], 3, 2);
        assert_eq!((w, h, half), (2, 1, vec![[75; 4], [200; 4]]));
    }
}
