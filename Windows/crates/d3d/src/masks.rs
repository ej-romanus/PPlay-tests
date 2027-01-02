//! Letters, outlines and small pictures as pixels, made once and then kept in an atlas. When many are missing at once, such as all letters of a
//! new page, several threads make them together while the window's thread waits for the last.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use pplay_draw::text::FontFile;
use pplay_draw::{Cap, Join, Line, Path, Picture};
use pplay_text::glyph;

/// Pixels, and where their upper left one is from the foot of the letter or the origin of the outline. `top` counts up.
pub struct Mask { pub left: i32, pub top: i32, pub width: u32, pub height: u32, pub data: Vec<u8>, pub is_colored: bool }

/// A font that may go to another thread.
pub struct Strike { id: u64, data: Arc<dyn AsRef<[u8]> + Send + Sync>, index: u32, coords: Box<[i16]>, pub size: f32, bolder: f32, leans: f32 }

impl Strike {
    /// - `size`, `bolder`: in pixels.
    pub fn new(font: &FontFile, size: f32, bolder: f32, leans: f32) -> Strike {
        Strike { id: font.id, data: font.data.clone(), index: font.index, coords: (*font.coords).into(), size, bolder, leans }
    }
    fn font(&self) -> FontFile { FontFile { id: self.id, data: self.data.clone(), index: self.index, coords: Rc::from(&*self.coords) } }
}

/// Something that has to be made.
pub enum Job {
    /// - `shift`: how far it is right of a whole pixel, in quarters.
    /// - `is_outline`: it is larger than letters in an atlas usually are. Then the two bits above `shift` say how far it is below one.
    Letter { strike: Arc<Strike>, glyph: u32, shift: u8, is_outline: bool },
    /// Already as large as on the screen.
    Outline { path: tiny_skia::Path, even_odd: bool },
    /// - `level`: how often it is halved first.
    /// - `is_shape`: only its opacity is kept.
    Picture { picture: Picture, level: u32, is_shape: bool },
}

impl Job {
    fn make(&self) -> Option<Mask> {
        match self {
            Job::Letter { strike, glyph, shift, is_outline } => {
                let font = strike.font();
                if *is_outline {
                    let path = glyph::outline(&font, *glyph, strike.size, strike.bolder, strike.leans)?;
                    return fill(&path.skia(pplay_draw::Xf::moved((shift & 3) as f64 / 4.0, (shift >> 2) as f64 / 4.0))?, path.even_odd);
                }
                let mask = glyph::raster(&font, *glyph, strike.size, *shift, strike.bolder, strike.leans)?;
                Some(Mask { left: mask.left, top: mask.top, width: mask.width, height: mask.height, data: mask.data, is_colored: mask.is_colored })
            }
            Job::Outline { path, even_odd } => fill(path, *even_odd),
            Job::Picture { picture, level, is_shape } => {
                let (mut width, mut height) = (picture.width, picture.height);
                let mut smaller: Option<Vec<u8>> = None;
                for _ in 0..*level {
                    let next = halved(smaller.as_deref().unwrap_or(&picture.pixels), width, height);
                    (width, height) = ((width / 2).max(1), (height / 2).max(1));
                    smaller = Some(next);
                }
                let data = match (smaller, is_shape) {
                    (all, true) => all.as_deref().unwrap_or(&picture.pixels).chunks_exact(4).map(|pixel| pixel[3]).collect(),
                    (Some(all), false) => all,
                    (None, false) => picture.pixels.clone(),
                };
                Some(Mask { left: 0, top: 0, width, height, data, is_colored: !is_shape })
            }
        }
    }
}

/// The outline of a path or of a line along it, as large as on the screen.
/// - `way`: from the path's points to pixels.
pub fn outline(path: &Path, line: Option<&Line>, way: pplay_draw::Xf) -> Option<(tiny_skia::Path, bool)> {
    let Some(line) = line else { return Some((path.skia(way)?, path.even_odd)) };
    if line.width.is_nan() || line.width <= 0.0 { return None }
    let fine = way.scale() as f32;
    let mut skia = path.skia(pplay_draw::Xf::ID)?;
    if let Some((dash, from)) = &line.dash {
        // Skia wants pairs. An odd number of lengths goes round twice, as in Core Graphics.
        let times = if dash.len() % 2 == 1 { 2 } else { 1 };
        let all = dash.iter().cycle().take(dash.len() * times).map(|length| *length as f32).collect();
        if let Some(dash) = tiny_skia::StrokeDash::new(all, *from as f32) { skia = skia.dash(&dash, fine)? }
    }
    let stroke = tiny_skia::Stroke {
        width: line.width as f32,
        // As in SwiftUI.
        miter_limit: 10.0,
        line_cap: match line.cap { Cap::Butt => tiny_skia::LineCap::Butt, Cap::Round => tiny_skia::LineCap::Round, Cap::Square => tiny_skia::LineCap::Square },
        line_join: match line.join {
            Join::Miter => tiny_skia::LineJoin::Miter,
            Join::Round => tiny_skia::LineJoin::Round,
            Join::Bevel => tiny_skia::LineJoin::Bevel,
        },
        dash: None,
    };
    let to = tiny_skia::Transform::from_row(way.a as f32, way.b as f32, way.c as f32, way.d as f32, way.e as f32, way.f as f32);
    Some((skia.stroke(&stroke, fine)?.transform(to)?, false))
}

/// Skia looks at sixteen places of a pixel. Small ones are drawn larger first, for edges as smooth as the ones of shapes.
fn fill(path: &tiny_skia::Path, even_odd: bool) -> Option<Mask> {
    let bounds = path.bounds();
    let (left, top) = (bounds.left().floor(), bounds.top().floor());
    let (width, height) = ((bounds.right().ceil() - left) as u32, (bounds.bottom().ceil() - top) as u32);
    if width == 0 || height == 0 || width > 16384 || height > 16384 { return None }
    let fine: u32 = match width * height { 0..=4096 => 4, 4097..=262_144 => 2, _ => 1 };
    let mut mask = tiny_skia::Mask::new(width * fine, height * fine)?;
    let by = fine as f32;
    let rule = if even_odd { tiny_skia::FillRule::EvenOdd } else { tiny_skia::FillRule::Winding };
    mask.fill_path(path, rule, true, tiny_skia::Transform::from_row(by, 0.0, 0.0, by, -left * by, -top * by));
    let data = if fine == 1 { mask.take() } else {
        let (wide, fine) = ((width * fine) as usize, fine as usize);
        let mut data = vec![0u8; (width * height) as usize];
        let share = (fine * fine) as u32;
        for (line, rows) in data.chunks_exact_mut(width as usize).zip(mask.data().chunks_exact(wide * fine)) {
            let mut sums = [0u32; 4096];
            // Lines longer than the room for sums are done part by part.
            for (part, line) in line.chunks_mut(sums.len()).enumerate() {
                let sums = &mut sums[..line.len()];
                sums.fill(0);
                for row in rows.chunks_exact(wide) {
                    for (sum, pixels) in sums.iter_mut().zip(row[part * 4096 * fine..].chunks_exact(fine)) {
                        *sum += pixels.iter().map(|value| *value as u32).sum::<u32>()
                    }
                }
                for (to, sum) in line.iter_mut().zip(sums) { *to = ((*sum + share / 2) / share) as u8 }
            }
        }
        data
    };
    Some(Mask { left: left as i32, top: -(top as i32), width, height, data, is_colored: false })
}

/// A picture half as large. Every new pixel is the mean of exactly the part of the old picture that it covers, also where a side is odd.
pub fn halved(pixels: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let (new_width, new_height) = ((width / 2).max(1), (height / 2).max(1));
    let mut all = vec![0u8; new_width * new_height * 4];
    if width.is_multiple_of(2) && height.is_multiple_of(2) {
        for (line, rows) in all.chunks_exact_mut(new_width * 4).zip(pixels.chunks_exact(width * 8)) {
            let (upper, lower) = rows.split_at(width * 4);
            for ((to, upper), lower) in line.as_chunks_mut::<4>().0.iter_mut().zip(upper.as_chunks::<8>().0).zip(lower.as_chunks::<8>().0) {
                for channel in 0..4 {
                    to[channel] = ((upper[channel] as u16 + upper[channel + 4] as u16 + lower[channel] as u16 + lower[channel + 4] as u16 + 2) / 4) as u8;
                }
            }
        }
        return all;
    }
    let (columns, rows) = (shares(width, new_width), shares(height, new_height));
    let mut sums = vec![0u32; width * 4];
    for (line, (top, down)) in all.chunks_exact_mut(new_width * 4).zip(rows) {
        // First from top to bottom, then from side to side. The shares are in 256 parts.
        sums.fill(0);
        for (row, share) in down.iter().enumerate().filter(|(_, share)| **share > 0) {
            for (sum, pixel) in sums.iter_mut().zip(&pixels[(top + row) * width * 4..][..width * 4]) { *sum += *pixel as u32 * share }
        }
        for (to, (left, across)) in line.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
            for channel in 0..4 {
                let sum: u32 =
                    across.iter().enumerate().filter(|(_, share)| **share > 0).map(|(column, share)| sums[(left + column) * 4 + channel] * share).sum();
                to[channel] = ((sum + 32768) >> 16) as u8;
            }
        }
    }
    all
}

/// For each new pixel the first old one, and how much it and the next two count, 256 in all.
fn shares(from: usize, to: usize) -> Vec<(usize, [u32; 3])> {
    let by = from as f64 / to as f64;
    (0..to).map(|number| {
        let (start, end) = (number as f64 * by, (number + 1) as f64 * by);
        let first = (start + 1e-9) as usize;
        let share = |at: usize| if at >= from { 0 } else { ((end.min((at + 1) as f64) - start.max(at as f64)).max(0.0) / by * 256.0).round() as u32 };
        let (one, two) = (share(first), share(first + 1));
        let three = 256u32.saturating_sub(one + two).min(if first + 2 < from { 256 } else { 0 });
        (first, [one, 256 - one - three, three])
    }).collect()
}

/// Threads that make masks. They begin when they are first needed, and sleep in between.
#[derive(Default)]
pub struct Crew { team: Option<Team> }

struct Team { work: Arc<(Mutex<VecDeque<Work>>, Condvar)>, done: Receiver<Done> }
type Work = Option<(usize, Vec<Job>)>;
type Done = (usize, Vec<Option<Mask>>);

/// So few are made faster than another thread wakes up.
const FEW: usize = 12;
const AT_ONCE: usize = 6;

impl Crew {
    /// Makes everything, in the same order.
    pub fn make(&mut self, mut jobs: Vec<Job>) -> Vec<Option<Mask>> {
        if jobs.len() <= FEW { return jobs.iter().map(Job::make).collect() }
        let team = self.team.get_or_insert_with(Team::new);
        let mut all: Vec<Option<Mask>> = Vec::with_capacity(jobs.len());
        all.resize_with(jobs.len(), || None);
        let mut waiting = 0;
        {
            let mut work = lock(&team.work.0);
            while !jobs.is_empty() {
                let first = jobs.len().saturating_sub(AT_ONCE);
                work.push_back(Some((first, jobs.split_off(first))));
                waiting += 1;
            }
        }
        team.work.1.notify_all();
        let mut put = |(first, masks): Done| for (place, mask) in all[first..].iter_mut().zip(masks) { *place = mask };
        // This thread helps until nothing is left to begin.
        loop {
            let next = lock(&team.work.0).pop_front();
            let Some(Some((first, jobs))) = next else { break };
            put((first, jobs.iter().map(Job::make).collect()));
            waiting -= 1;
        }
        for _ in 0..waiting { match team.done.recv() { Ok(done) => put(done), Err(_) => break } }
        all
    }
}

fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { of.lock().unwrap_or_else(|broken| broken.into_inner()) }

impl Team {
    fn new() -> Team {
        let work = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
        let (send, done) = channel();
        let count = std::thread::available_parallelism().map_or(1, |count| count.get().saturating_sub(1)).clamp(1, 3);
        for _ in 0..count {
            let (work, send) = (work.clone(), send.clone());
            // Without a thread the window's own does it all.
            let _ = std::thread::Builder::new().name("PPlay masks".into()).spawn(move || Team::run(&work, &send));
        }
        Team { work, done }
    }

    fn run(work: &(Mutex<VecDeque<Work>>, Condvar), send: &Sender<Done>) {
        loop {
            let next = {
                let mut all = lock(&work.0);
                loop { match all.pop_front() { Some(next) => break next, None => all = work.1.wait(all).unwrap_or_else(|broken| broken.into_inner()) } }
            };
            let Some((first, jobs)) = next else { return };
            // A letter that can't be drawn isn't seen. Nobody may wait for it forever.
            let masks = jobs.iter().map(|job| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job.make())).unwrap_or(None)).collect();
            if send.send((first, masks)).is_err() { return }
        }
    }
}

impl Drop for Team {
    fn drop(&mut self) {
        let mut work = lock(&self.work.0);
        work.clear();
        for _ in 0..3 { work.push_back(None) }
        drop(work);
        self.work.1.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pplay_draw::{Xf, rect};

    #[test]
    fn halves_keep_the_mean() {
        for (width, height) in [(7u32, 5u32), (8, 6), (125, 3), (1, 9), (2, 1)] {
            let pixels: Vec<u8> = (0..width * height).flat_map(|at| [(at * 7) as u8, 100, 255 - (at * 7) as u8, 255]).collect();
            let mean = |pixels: &[u8]| pixels.chunks(4).map(|pixel| pixel[0] as f64).sum::<f64>() / (pixels.len() / 4) as f64;
            let half = halved(&pixels, width, height);
            assert_eq!(half.len() as u32, (width / 2).max(1) * (height / 2).max(1) * 4);
            assert!((mean(&pixels) - mean(&half)).abs() < 1.0, "{width} by {height}: {} {}", mean(&pixels), mean(&half));
            assert!(half.chunks(4).all(|pixel| pixel[1] == 100 && pixel[3] == 255), "{width} by {height}");
        }
    }

    #[test]
    fn a_crew_keeps_the_order() {
        let job = |side: f64| {
            let (path, even_odd) = outline(Path::new().rect(rect(3.0, -2.0, side, side)), None, Xf::ID).unwrap();
            Job::Outline { path, even_odd }
        };
        let mut crew = Crew::default();
        for count in [3, 100, 41] {
            let masks = crew.make((1..=count).map(|side| job(side as f64)).collect());
            for (number, mask) in masks.iter().enumerate() {
                let mask = mask.as_ref().unwrap();
                assert_eq!((mask.left, mask.top, mask.width, mask.height), (3, 2, number as u32 + 1, number as u32 + 1));
                assert!(mask.data.iter().all(|value| *value == 255));
            }
        }
    }
}
