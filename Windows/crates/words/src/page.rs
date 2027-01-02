//! What is handed to the painter, and how letters get onto it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::ass::Image;

/// All words of one moment.
///
/// Everything is mixed here already: letters, their edges, shadows and boxes, which can be thousands of layers in a film's own signs, lie on one page in the
/// order they belong. So the painter draws a few rectangles from one texture with one way of mixing, and no more of them than there are places with words.
/// What lies apart on the screen gets patches of its own, which keeps the page small: a sign at the top and a line at the bottom don't bring all between them.
///
/// The same page comes again for as long as its dots are the same, also when only the places of its patches change. Compare the `id`.
#[derive(Clone)]
pub struct Sheet {
    pub page: Arc<Page>,
    /// Drawn in order, one over the other. None: nothing to see.
    pub patches: Vec<Patch>,
    /// How bright the page's white is, as a part of what white is for everything else on this screen, in light and not in the page's numbers. Films that aren't
    /// HDR have 1. In nits it is `brightness` times those of the screen's white, such as 203 or what Windows is set to.
    pub brightness: f32,
}
/// A picture of BGRA in sRGB, already multiplied by how much it covers, with `width * 4` bytes a row. Dots are to be mixed as they are, in sRGB, which is what
/// those who make subtitles see as well.
pub struct Page { pub id: u64, pub width: u32, pub height: u32, pub bytes: Vec<u8> }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    /// x, y, wide and high on the page.
    pub from: [u32; 4],
    /// The same on the screen, in its pixels. Words are as large there as on the page and begin at whole pixels. Pictures of a disc can have any size, and have
    /// one more dot on every side on the page than `from` says, the same as their last, so that linear sampling needs no special care at their edges.
    pub to: [f32; 4],
}

static NEXT: AtomicU64 = AtomicU64::new(1);
/// Memory of pages that are gone. A sign that moves would ask the system for some megabytes with every picture of the film otherwise, and give them back from
/// the thread that shows it.
static SPARE: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
const MOST_SPARE: usize = 32 << 20;

impl Page {
    /// A new one, with nothing on it.
    pub(crate) fn clear(width: u32, height: u32) -> Page {
        let size = width as usize * height as usize * 4;
        let mut bytes = {
            let mut spare = SPARE.lock().unwrap_or_else(PoisonError::into_inner);
            let fits = spare.iter().enumerate().filter(|(_, one)| one.capacity() >= size).min_by_key(|(_, one)| one.capacity()).map(|(at, _)| at);
            fits.map(|at| spare.swap_remove(at)).unwrap_or_default()
        };
        bytes.clear();
        bytes.resize(size, 0);
        Page { id: NEXT.fetch_add(1, Ordering::Relaxed), width, height, bytes }
    }
    pub(crate) fn empty() -> Arc<Page> { Arc::new(Page { id: NEXT.fetch_add(1, Ordering::Relaxed), width: 0, height: 0, bytes: Vec::new() }) }
    pub(crate) fn forget_spare() { SPARE.lock().unwrap_or_else(PoisonError::into_inner).clear() }
}
impl Drop for Page {
    fn drop(&mut self) {
        let bytes = std::mem::take(&mut self.bytes);
        if bytes.capacity() < 4096 { return }
        let mut spare = SPARE.lock().unwrap_or_else(PoisonError::into_inner);
        if spare.len() < 8 && spare.iter().map(Vec::capacity).sum::<usize>() + bytes.capacity() <= MOST_SPARE { spare.push(bytes) }
    }
}

/// Some words or pictures of one track, with a page of their own.
#[derive(Clone)]
pub(crate) struct Part { pub page: Arc<Page>, pub patches: Vec<Patch>, /// What is on the page.
    pub print: u64 }

pub(crate) const FIRST_PRINT: u64 = 14695981039346656037;
pub(crate) fn mixed(hash: u64, value: u64) -> u64 { let hash = (hash ^ value).wrapping_mul(0x9E37_79B9_7F4A_7C15); hash ^ hash >> 29 }
pub(crate) fn print_of(mut hash: u64, bytes: &[u8]) -> u64 {
    let (eights, rest) = bytes.as_chunks::<8>();
    for eight in eights { hash = mixed(hash, u64::from_ne_bytes(*eight)) }
    for one in rest { hash = mixed(hash, *one as u64) }
    mixed(hash, bytes.len() as u64)
}

/// Left, top, right, bottom.
type Area = [i32; 4];
fn size(a: &Area) -> i64 { (a[2] - a[0]) as i64 * (a[3] - a[1]) as i64 }
fn both(a: &Area, b: &Area) -> Area { [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])] }
fn touch(a: &Area, b: &Area) -> bool { a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3] }

/// Few areas that don't touch, with all of the images inside. Two become one where that leaves little empty.
fn areas(images: &[Image]) -> Vec<Area> {
    const MOST: usize = 12;
    let mut all: Vec<Area> = Vec::with_capacity(MOST + 1);
    for one in images {
        let mut area = [one.x, one.y, one.x + one.w as i32, one.y + one.h as i32];
        // Most lie inside of one that is there.
        if all.iter().any(|a| a[0] <= area[0] && a[1] <= area[1] && a[2] >= area[2] && a[3] >= area[3]) { continue }
        while let Some(at) = all.iter().position(|a| touch(a, &area)
            || size(&both(a, &area)) <= size(a) + size(&area) + 20_000) { area = both(&all.swap_remove(at), &area) }
        all.push(area);
        if all.len() > MOST {
            let mut best = (i64::MAX, 0, 1);
            for a in 0..all.len() { for b in a + 1..all.len() { best = best.min((size(&both(&all[a], &all[b])) - size(&all[a]) - size(&all[b]), a, b)) } }
            let other = all.swap_remove(best.2);
            let mut area = both(&all.swap_remove(best.1), &other);
            while let Some(at) = all.iter().position(|a| touch(a, &area)) { area = both(&all.swap_remove(at), &area) }
            all.push(area);
        }
    }
    all.sort_unstable_by_key(|a| (a[1], a[0]));
    all
}

/// Finds room for rectangles on one page. Gives its size, and where each of them begins.
pub(crate) fn shelves(sizes: &[(u32, u32)]) -> ((u32, u32), Vec<(u32, u32)>) {
    let widest = sizes.iter().map(|size| size.0).max().unwrap_or(0);
    let wide = widest.max((sizes.iter().map(|size| size.0 as f64 * size.1 as f64).sum::<f64>().sqrt() * 1.1) as u32);
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|at| std::cmp::Reverse(sizes[*at].1));
    let (mut places, mut x, mut y, mut high, mut right) = (vec![(0, 0); sizes.len()], 0, 0, 0, 0);
    for at in order {
        let (w, h) = sizes[at];
        if x > 0 && x + w > wide { y += high; (x, high) = (0, 0) }
        places[at] = (x, y);
        (x, high) = (x + w, high.max(h));
        right = right.max(x);
    }
    ((right, y + high), places)
}

/// Old styled subtitles were made for players that mixed up two ways of storing colour, and picked theirs to come out right there. mpv does the same.
pub(crate) fn corrected(c: u32) -> u32 {
    let (r, g, b) = ((c >> 24) as f64, (c >> 16 & 0xFF) as f64, (c >> 8 & 0xFF) as f64);
    let y = 0.299 * r + 0.587 * g + 0.114 * b;
    let (u, v) = ((b - y) / 1.772, (r - y) / 1.402);
    [y + 1.5748 * v, y - 0.1873 * u - 0.4681 * v, y + 1.8556 * u].iter().enumerate()
        .fold(c & 0xFF, |out, (i, value)| out | (value.clamp(0.0, 255.0).round_ties_even() as u32) << (24 - 8 * i))
}

/// Two numbers of a dot at once, each times `k` and by 255, rounded.
#[inline(always)]
fn part(two: u32, k: u32) -> u32 { let t = two * k + 0x80_0080; (t + (t >> 8 & 0xFF_00FF)) >> 8 & 0xFF_00FF }

/// Lays some letters of one colour over a row of dots.
fn lay(to: &mut [[u8; 4]], from: &[u8], colour: u32, covers: u32) {
    // Blue and red, and green with what it covers, which is all of it.
    let (blue_red, green) = (colour >> 8 & 0xFF | colour >> 24 << 16, colour >> 16 & 0xFF | 0xFF_0000);
    let one = |to: &mut [u8; 4], dot: u8| {
        let k = { let t = dot as u32 * covers + 128; (t + (t >> 8)) >> 8 };
        let was = u32::from_le_bytes(*to);
        let (low, high) = (part(blue_red, k) + part(was & 0xFF_00FF, 255 - k), part(green, k) + part(was >> 8 & 0xFF_00FF, 255 - k));
        *to = (low | high << 8).to_le_bytes();
    };
    let ((to, last), (from, rest)) = (to.as_chunks_mut::<16>(), from.as_chunks::<16>());
    for (to, from) in to.iter_mut().zip(from) {
        // Most of a letter's room is empty, or full.
        match u128::from_ne_bytes(*from) {
            0 => {}
            u128::MAX if covers == 255 => to.fill((blue_red | green << 8).to_le_bytes()),
            _ => for (to, dot) in to.iter_mut().zip(from) { one(to, *dot) },
        }
    }
    for (to, dot) in last.iter_mut().zip(rest) { one(to, *dot) }
}

impl Part {
    /// Puts what libass made onto one page. `None` if there is nothing to see.
    /// - `before`: what was there last time. Its page stays if the same is on it.
    pub fn of(images: &[Image], is_old: bool, before: Option<&Part>) -> Option<Part> {
        if images.is_empty() { return None }
        let areas = areas(images);
        let sizes: Vec<(u32, u32)> = areas.iter().map(|a| ((a[2] - a[0]) as u32, (a[3] - a[1]) as u32)).collect();
        let ((width, height), places) = shelves(&sizes);
        let inside = |image: &Image| areas.iter().position(|a| a[0] <= image.x && a[1] <= image.y && a[2] >= image.x + image.w as i32
            && a[3] >= image.y + image.h as i32).unwrap_or(0);
        let on_page = |image: &Image| { let at = inside(image);
            ((places[at].0 as i32 + image.x - areas[at][0]) as usize, (places[at].1 as i32 + image.y - areas[at][1]) as usize) };
        let colour = |image: &Image| if is_old { corrected(image.colour) } else { image.colour };
        // libass makes a new picture of a box around letters every time, with the same in it, and addresses come again with something else in them. So the dots
        // themselves are compared. Reading them costs a small part of what mixing them does.
        let mut print = mixed(mixed(FIRST_PRINT, width as u64), height as u64);
        for one in images {
            let (x, y) = on_page(one);
            print = mixed(mixed(print, (x as u64) << 32 | y as u64), (one.w as u64) << 32 | colour(one) as u64);
            for row in one.dots.chunks(one.stride) { print = print_of(print, &row[..one.w.min(row.len())]) }
        }
        let patches = areas.iter().zip(&sizes).zip(&places).map(|((a, size), place)| Patch { from: [place.0, place.1, size.0, size.1],
            to: [a[0] as f32, a[1] as f32, size.0 as f32, size.1 as f32] }).collect();
        if let Some(before) = before.filter(|before| before.print == print
            && (before.page.width, before.page.height) == (width, height)) { return Some(Part { page: before.page.clone(), patches, print }) }
        let mut page = Page::clear(width, height);
        let dots = page.bytes.as_chunks_mut::<4>().0;
        for one in images {
            let ((x, y), colour) = (on_page(one), colour(one));
            for (row, from) in one.dots.chunks(one.stride).take(one.h).enumerate() {
                let at = (y + row) * width as usize + x;
                lay(&mut dots[at..at + one.w], &from[..one.w], colour, 255 - (colour & 0xFF));
            }
        }
        Some(Part { page: Arc::new(page), patches, print })
    }
    pub fn move_by(&mut self, x: f32, y: f32) { for patch in &mut self.patches { patch.to[0] += x; patch.to[1] += y } }
    /// Left, top, right, bottom of all on the screen.
    pub fn bounds(&self) -> [f32; 4] {
        self.patches.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b,
            p| [b[0].min(p.to[0]), b[1].min(p.to[1]), b[2].max(p.to[0] + p.to[2]), b[3].max(p.to[1] + p.to[3])])
    }
}

/// Lays the parts of a moment together. Most have one, which costs nothing.
pub(crate) fn together(parts: &[&Part]) -> Option<(Arc<Page>, Vec<Patch>)> {
    match parts {
        [] => return None,
        [one] => return Some((one.page.clone(), one.patches.clone())),
        _ => {}
    }
    let ((width, height), places) = shelves(&parts.iter().map(|part| (part.page.width, part.page.height)).collect::<Vec<_>>());
    let mut page = Page::clear(width, height);
    let mut patches = Vec::with_capacity(parts.iter().map(|part| part.patches.len()).sum());
    for (part, (x, y)) in parts.iter().zip(&places) {
        let row = part.page.width as usize * 4;
        if row > 0 {
            for (at, from) in part.page.bytes.chunks_exact(row).enumerate() {
                let to = ((*y as usize + at) * width as usize + *x as usize) * 4;
                page.bytes[to..to + row].copy_from_slice(from);
            }
        }
        patches.extend(part.patches.iter().map(|patch| Patch { from: [patch.from[0] + x, patch.from[1] + y, patch.from[2], patch.from[3]], to: patch.to }));
    }
    Some((Arc::new(page), patches))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(x: i32, y: i32, w: usize, h: usize, colour: u32, dots: &[u8]) -> Image<'_> { Image { x, y, w, h, stride: w, colour, dots } }

    #[test]
    fn letters_are_mixed_as_one_over_the_other() {
        // Every strength over every other, as the exact quotients say.
        for (colour, covers) in [(0xFF804000u32, 255u32), (0x0A64C880, 127), (0xFFFFFF01, 254)] {
            for dot in 0..=255u8 {
                let mut to = [[10, 20, 30, 40]; 17];
                lay(&mut to, &[dot; 17], colour, covers);
                let k = (dot as f64 * covers as f64 / 255.0).round();
                for (at, c) in [colour >> 8 & 255, colour >> 16 & 255, colour >> 24, 255].into_iter().enumerate() {
                    let wanted = c as f64 * k / 255.0 + [10.0, 20.0, 30.0, 40.0][at] * (255.0 - k) / 255.0;
                    for one in &to { assert!((one[at] as f64 - wanted).abs() <= 1.0, "{dot} {at} {} {wanted}", one[at]) }
                }
                assert!(to.iter().all(|one| one == &to[16]));
            }
        }
    }

    #[test]
    fn what_lies_apart_gets_patches_of_its_own() {
        let dots = vec![255; 200 * 100];
        let images = [image(100, 50, 200, 100, 0xFFFFFF00, &dots), image(150, 60, 200, 100, 0xFF000000, &dots), image(900, 1800, 200, 100, 0x00FF0000, &dots)];
        let part = Part::of(&images, false, None).unwrap();
        assert_eq!(part.patches.iter().map(|patch| patch.to).collect::<Vec<_>>(), [[100.0, 50.0, 250.0, 110.0], [900.0, 1800.0, 200.0, 100.0]]);
        assert!((part.page.width * part.page.height) < 80_000, "{} {}", part.page.width, part.page.height);
        // The second over the first.
        let dot = |patch: usize, x: u32, y: u32| { let from = part.patches[patch].from;
            let at = ((from[1] + y) * part.page.width + from[0] + x) as usize * 4; part.page.bytes[at..at + 4].to_vec() };
        assert_eq!((dot(0, 10, 50), dot(0, 100, 50), dot(0, 249, 0), dot(1, 0, 0)), (vec![255; 4], vec![0, 0, 255, 255], vec![0; 4], vec![0, 255, 0, 255]));
        // Moved, its page stays.
        let moved = [image(105, 150, 200, 100, 0xFFFFFF00, &dots), image(155, 160, 200, 100, 0xFF000000, &dots), image(900, 1700, 200, 100, 0x00FF0000, &dots)];
        let next = Part::of(&moved, false, Some(&part)).unwrap();
        assert!(Arc::ptr_eq(&next.page, &part.page) && next.patches[0].to[0] == 105.0);
        assert!(!Arc::ptr_eq(&Part::of(&images[..2], false, Some(&part)).unwrap().page, &part.page));
        // With another beside it, all is on one page.
        let (page, patches) = together(&[&part, &next]).unwrap();
        assert_eq!(patches.len(), 4);
        for (patch, own) in patches.iter().zip(part.patches.iter().chain(&next.patches)) {
            for (x, y) in [(0, 0), (own.from[2] - 1, own.from[3] - 1), (own.from[2] / 2, own.from[3] / 2)] {
                let at = |page: &Page, from: [u32; 4]| { let at = ((from[1] + y) * page.width + from[0] + x) as usize * 4; page.bytes[at..at + 4].to_vec() };
                assert_eq!(at(&page, patch.from), at(&part.page, own.from));
            }
        }
    }

    #[test]
    fn many_signs_stay_few_patches() {
        let dots = vec![255; 400];
        let images: Vec<Image> = (0..400).map(|n| image(n % 20 * 180, n / 20 * 100, 20, 20, 0xFFFFFF00, &dots)).collect();
        let all = areas(&images);
        assert!(all.len() <= 12 && images.iter().all(|i| all.iter().any(|a| a[0] <= i.x && a[1] <= i.y && a[2] >= i.x + 20 && a[3] >= i.y + 20)));
        for (at, a) in all.iter().enumerate() { assert!(!all[at + 1..].iter().any(|b| touch(a, b))) }
    }
}
