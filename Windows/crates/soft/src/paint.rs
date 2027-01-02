//! Puts colours on pixels, band by band, so that several threads work at once and each stays within memory that is near.

use std::sync::Mutex;

use pplay_draw::{Stop, Xf};

use crate::blur;
use crate::cover::Bounds;
use crate::levels::Pixels;
use crate::plan::{Gradient, Kind, Node, Paint, Plan, Together};

/// Pixels that are drawn on: red, green, blue and opacity, multiplied with it.
struct Layer<'a> { bounds: Bounds, pixels: &'a mut [u8] }

impl Layer<'_> {
    fn row(&mut self, y: i32, left: i32, right: i32) -> &mut [u8] {
        let start = ((y - self.bounds.top) as usize * self.bounds.width() + (left - self.bounds.left) as usize) * 4;
        &mut self.pixels[start..start + (right - left) as usize * 4]
    }
}

/// Cuts a long list into parts of whole rows and lets several threads work on them.
/// - `wide`: of one row.
pub(crate) fn in_parts<T: Send>(all: &mut [T], wide: usize, threads: usize, work: impl Fn(usize, &mut [T]) + Sync) {
    let rows = all.len() / wide.max(1);
    if threads <= 1 || rows < 2 { return work(0, all) }
    let tall = rows.div_ceil(threads * 4).max(16);
    let threads = threads.min(rows.div_ceil(tall));
    let parts = Mutex::new(all.chunks_mut(tall * wide).enumerate());
    let run = || while let Some((number, part)) = parts.lock().ok().and_then(|mut parts| parts.next()) { work(number * tall, part) };
    std::thread::scope(|scope| {
        for _ in 1..threads { scope.spawn(run); }
        run();
    });
}

/// Draws everything into pixels that were cleared before.
pub(crate) fn paint(nodes: &mut [Node], plan: &Plan, bounds: Bounds, pixels: &mut [u8], threads: usize) {
    finish(nodes, plan, threads);
    let nodes = &*nodes;
    // A small picture is done before a second thread has begun.
    let threads = if bounds.count() < 100_000 { 1 } else { threads };
    in_parts(pixels, bounds.width() * 4, threads, |first, pixels| {
        let top = bounds.top + first as i32;
        let band = Bounds { top, bottom: top + (pixels.len() / (bounds.width() * 4)) as i32, ..bounds };
        let mut hand = Hand { plan, band, clips: plan.clips.iter().map(|_| None).collect(), covers: Vec::new(), layers: Vec::new(), cut: Vec::new() };
        hand.draw(nodes, &mut Layer { bounds: band, pixels });
    });
}

/// Blurred groups, the innermost first. All others are drawn within each band.
fn finish(nodes: &mut [Node], plan: &Plan, threads: usize) {
    for node in nodes {
        let Node::Group(group) = node else { continue };
        if group.sigma == 0.0 {
            finish(&mut group.items, plan, threads);
            if let Some(mask) = &mut group.mask { finish(mask, plan, threads) }
            continue;
        }
        // Room around it for what the blur carries outwards.
        let reach = blur::reach(group.sigma);
        let around = group.inner.grow(reach);
        let mut pixels = vec![0; around.count() * 4];
        let mut whole = vec![Node::Group(Together {
            items: std::mem::take(&mut group.items), mask: group.mask.take(), inner: group.inner, bounds: group.inner, clips: std::sync::Arc::new([]),
            opacity: 1.0, colorfulness: group.colorfulness, sigma: 0.0, done: None,
        })];
        paint(&mut whole, plan, around, &mut pixels, threads);
        let soft = blur::blur::<4>(&pixels, around.width(), around.height(), group.sigma, threads);
        let mut done = Vec::with_capacity(group.bounds.count() * 4);
        for row in soft.chunks_exact(around.width() * 4).skip((group.bounds.top - around.top) as usize).take(group.bounds.height()) {
            done.extend(row[(group.bounds.left - around.left) as usize * 4..][..group.bounds.width() * 4].iter().map(|value| (value + 0.5) as u8));
        }
        group.done = Some(done);
    }
}

/// What one thread needs while it draws one band.
struct Hand<'a> {
    plan: &'a Plan,
    band: Bounds,
    /// How much each clip leaves of the band's pixels, once it was needed.
    clips: Vec<Option<(Bounds, Vec<u8>)>>,
    // Memory that is used again.
    covers: Vec<Vec<u8>>,
    layers: Vec<Vec<u8>>,
    cut: Vec<u8>,
}

impl Hand<'_> {
    fn draw(&mut self, nodes: &[Node], to: &mut Layer) {
        for node in nodes {
            match node {
                Node::Draw { cover, bounds, clips, paint } => {
                    let area = bounds.and(to.bounds);
                    if area.is_empty() { continue }
                    if clips.is_empty() && cover.is_full() {
                        for y in area.top..area.bottom { lay(paint, y, area.left, None, to.row(y, area.left, area.right)) }
                        continue;
                    }
                    let mut covered = self.covers.pop().unwrap_or_default();
                    cover.fill(area, &mut covered);
                    self.clip(clips, area, &mut covered);
                    for (y, covered) in (area.top..area.bottom).zip(covered.chunks_exact(area.width())) {
                        // Nothing at the sides of a round thing needs a look.
                        let Some(first) = covered.iter().position(|value| *value > 0) else { continue };
                        let last = covered.iter().rposition(|value| *value > 0).unwrap_or(first) + 1;
                        let (left, right) = (area.left + first as i32, area.left + last as i32);
                        lay(paint, y, left, Some(&covered[first..last]), to.row(y, left, right));
                    }
                    self.covers.push(covered);
                }
                Node::Letters { letters, bounds, clips, color } => {
                    let all = bounds.and(to.bounds);
                    if all.is_empty() { continue }
                    for letter in letters {
                        let (wide, tall) = (letter.mask.width as i32, letter.mask.height as i32);
                        let area = Bounds::new(letter.x, letter.y, letter.x + wide, letter.y + tall).and(all);
                        if area.is_empty() { continue }
                        let mut cut = std::mem::take(&mut self.cut);
                        cut.clear();
                        if !clips.is_empty() { cut.resize(area.count(), 255); self.clip(clips, area, &mut cut) }
                        for y in area.top..area.bottom {
                            let from = ((y - letter.y) * wide + area.left - letter.x) as usize;
                            let cut = (!clips.is_empty()).then(|| &cut[(y - area.top) as usize * area.width()..][..area.width()]);
                            let row = to.row(y, area.left, area.right);
                            let left = |at: usize| cut.map_or(1.0, |cut| cut[at] as f32 / 255.0);
                            if letter.mask.is_colored {
                                let opacity = color[3] / 255.0;
                                for (at, (to, pixel)) in row.as_chunks_mut().0.iter_mut().zip(letter.mask.data[from * 4..].as_chunks().0).enumerate() { over(to, of(pixel), left(at) * opacity) }
                            } else {
                                for (at, (to, covered)) in row.as_chunks_mut().0.iter_mut().zip(&letter.mask.data[from..]).enumerate() {
                                    if *covered > 0 { over(to, *color, *covered as f32 / 255.0 * left(at)) }
                                }
                            }
                        }
                        self.cut = cut;
                    }
                }
                Node::Group(group) => self.group(group, to),
            }
        }
    }

    fn group(&mut self, group: &Together, to: &mut Layer) {
        let area = group.bounds.and(to.bounds);
        if area.is_empty() { return }
        let mut made = None;
        let (pixels, bounds) = match &group.done {
            Some(done) => (&done[..], group.bounds),
            None => {
                let mut pixels = self.layer(&group.items, area);
                if let Some(mask) = &group.mask {
                    let shown = self.layer(mask, area);
                    for (pixel, mask) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(shown.as_chunks::<4>().0) {
                        if mask[3] < 255 { *pixel = pixel.map(|value| ((value as u32 * mask[3] as u32 + 127) / 255) as u8) }
                    }
                    self.layers.push(shown);
                }
                if group.colorfulness != 1.0 { for pixel in pixels.as_chunks_mut().0 { colorful(pixel, group.colorfulness) } }
                (&made.insert(pixels)[..], area)
            }
        };
        let mut cut = self.covers.pop().unwrap_or_default();
        cut.clear();
        if !group.clips.is_empty() { cut.resize(area.count(), 255); self.clip(&group.clips, area, &mut cut) }
        for y in area.top..area.bottom {
            let from = ((y - bounds.top) as usize * bounds.width() + (area.left - bounds.left) as usize) * 4;
            let row = to.row(y, area.left, area.right);
            let cut = (!group.clips.is_empty()).then(|| &cut[(y - area.top) as usize * area.width()..][..area.width()]);
            for (at, (to, pixel)) in row.as_chunks_mut().0.iter_mut().zip(pixels[from..].as_chunks().0).enumerate() {
                if pixel[3] > 0 { over(to, of(pixel), group.opacity * cut.map_or(1.0, |cut| cut[at] as f32 / 255.0)) }
            }
        }
        self.covers.push(cut);
        self.layers.extend(made);
    }

    fn layer(&mut self, nodes: &[Node], area: Bounds) -> Vec<u8> {
        let mut pixels = self.layers.pop().unwrap_or_default();
        pixels.clear();
        pixels.resize(area.count() * 4, 0);
        self.draw(nodes, &mut Layer { bounds: area, pixels: &mut pixels });
        pixels
    }

    /// Takes away what clips don't leave.
    fn clip(&mut self, clips: &[u32], area: Bounds, covered: &mut [u8]) {
        for number in clips {
            let Some(cover) = &self.plan.clips[*number as usize] else { continue };
            let (bounds, left) = self.clips[*number as usize].get_or_insert_with(|| {
                let bounds = cover.bounds().and(self.band);
                let mut left = Vec::new();
                if !bounds.is_empty() { cover.fill(bounds, &mut left) }
                (bounds, left)
            });
            // What is drawn lies within the bounds of all its clips.
            for (y, covered) in (area.top..area.bottom).zip(covered.chunks_exact_mut(area.width())) {
                let from = (y - bounds.top) as usize * bounds.width() + (area.left - bounds.left) as usize;
                for (covered, left) in covered.iter_mut().zip(&left[from..from + area.width()]) {
                    if *left < 255 { *covered = ((*covered as u32 * *left as u32 + 127) / 255) as u8 }
                }
            }
        }
    }
}

/// Written out, because `map` costs more here than all the rest.
#[inline(always)]
fn of(pixel: &[u8; 4]) -> [f32; 4] { [pixel[0] as f32, pixel[1] as f32, pixel[2] as f32, pixel[3] as f32] }

/// One pixel over another.
#[inline(always)]
fn over(to: &mut [u8; 4], color: [f32; 4], covered: f32) {
    let rest = 1.0 - color[3] * covered * (1.0 / 255.0);
    for channel in 0..4 { to[channel] = (color[channel] * covered + to[channel] as f32 * rest + 0.5) as u8 }
}

/// Saturation as the web's standard and Core Animation count it.
fn colorful(pixel: &mut [u8; 4], by: f32) {
    let [r, g, b, a] = of(pixel);
    let gray = 0.213 * r + 0.715 * g + 0.072 * b;
    for (to, from) in pixel.iter_mut().zip([r, g, b]) { *to = (gray + (from - gray) * by).clamp(0.0, a).round() as u8 }
}

/// Paints a part of one row.
fn lay(paint: &Paint, y: i32, left: i32, covered: Option<&[u8]>, row: &mut [u8]) {
    let row = row.as_chunks_mut::<4>().0;
    match paint {
        Paint::Solid(color) => match covered {
            None if color[3] >= 255.0 => row.fill(color.map(|value| (value + 0.5) as u8)),
            None => for to in row { over(to, *color, 1.0) },
            Some(covered) => for (to, covered) in row.iter_mut().zip(covered) { if *covered > 0 { over(to, *color, *covered as f32 * (1.0 / 255.0)) } },
        },
        Paint::Hole => for (at, to) in row.iter_mut().enumerate() {
            let rest = 255 - covered.map_or(255, |covered| covered[at]) as u32;
            *to = to.map(|value| ((value as u32 * rest + 127) / 255) as u8);
        },
        Paint::Gradient(gradient) => lay_gradient(gradient, y, left, covered, row),
        Paint::Picture { picture, levels, level, map, opacity, tint } => {
            let pixels = levels.get(picture, *level);
            let map = if *level == 0 { *map } else {
                Xf::scaled(pixels.width as f64 / picture.width as f64, pixels.height as f64 / picture.height as f64).then_in(*map)
            };
            match tint {
                Some(tint) => lay_picture(pixels, map, y, left, covered, row, |to, pixel, covered| over(to, *tint, pixel[3] * (1.0 / 255.0) * covered)),
                None => lay_picture(pixels, map, y, left, covered, row, |to, pixel, covered| over(to, pixel, covered * opacity)),
            }
        }
        Paint::Letter { mask, map, opacity } => {
            let pixels = Pixels { width: mask.width as usize, height: mask.height as usize, pixels: &mask.data };
            lay_picture(pixels, *map, y, left, covered, row, |to, pixel, covered| over(to, pixel, covered * opacity));
        }
    }
}

fn lay_gradient(gradient: &Gradient, y: i32, left: i32, covered: Option<&[u8]>, row: &mut [[u8; 4]]) {
    let map = gradient.map;
    let (x, y) = (left as f64 + 0.5, y as f64 + 0.5);
    let start = pplay_draw::point(map.a * x + map.c * y + map.e, map.b * x + map.d * y + map.f);
    let covered = |at: usize| covered.map_or(1.0, |covered| covered[at] as f32 * (1.0 / 255.0));
    match gradient.kind {
        Kind::Linear { across, down, from } => {
            let first = start.x * across + start.y * down + from;
            let step = map.a * across + map.b * down;
            if step.abs() * (row.len() as f64) < 1e-6 {
                let color = gradient.color(first as f32);
                for (at, to) in row.iter_mut().enumerate() { over(to, color, covered(at)) }
                return;
            }
            for (at, to) in row.iter_mut().enumerate() { over(to, gradient.color((first + step * at as f64) as f32), covered(at)) }
        }
        Kind::Radial { center, from, to: end } => for (at, to) in row.iter_mut().enumerate() {
            let away = (start.x + map.a * at as f64 - center.x).hypot(start.y + map.b * at as f64 - center.y);
            let part = if end == from { if away < from { 0.0 } else { 1.0 } } else { (away - from) / (end - from) };
            over(to, gradient.color(part as f32), covered(at));
        },
        Kind::Angular { center } => for (at, to) in row.iter_mut().enumerate() {
            let (dx, dy) = ((start.x + map.a * at as f64 - center.x) as f32, (start.y + map.b * at as f64 - center.y) as f32);
            let turn = dy.atan2(dx) * (0.5 / std::f32::consts::PI);
            over(to, gradient.color(if turn < 0.0 { turn + 1.0 } else { turn }), covered(at));
        },
    }
}

impl Gradient {
    /// From 0 to 255, multiplied with its opacity.
    #[inline]
    fn color(&self, at: f32) -> [f32; 4] {
        let stops = &self.stops[..];
        let last = stops[stops.len() - 1];
        let color = if at < stops[0].at { stops[0].color } else if at >= last.at { last.color } else {
            // At least the first lies before it, and the last behind.
            let next = stops.iter().position(|stop| stop.at > at).unwrap_or(stops.len() - 1).max(1);
            let (Stop { color: one, at: from }, Stop { color: two, at: to }) = (stops[next - 1], stops[next]);
            one.mix(two, if to > from { (at - from) / (to - from) } else { 1.0 })
        };
        let all = color.a * self.opacity * 255.0;
        [color.r * all, color.g * all, color.b * all, all]
    }
}

/// - `map`: from the screen's pixels to the picture's.
#[inline(always)]
fn lay_picture(from: Pixels, map: Xf, y: i32, left: i32, covered: Option<&[u8]>, row: &mut [[u8; 4]], put: impl Fn(&mut [u8; 4], [f32; 4], f32)) {
    let pixels = from.pixels.as_chunks::<4>().0;
    let (wide, tall) = (from.width as i32 - 1, from.height as i32 - 1);
    let (x, y) = (left as f64 + 0.5, y as f64 + 0.5);
    // Half a pixel back: a pixel's colour is the one at its middle.
    let (u, v) = (map.a * x + map.c * y + map.e - 0.5, map.b * x + map.d * y + map.f - 0.5);
    let line = |v: i32| &pixels[v.clamp(0, tall) as usize * from.width..][..from.width];
    let covered = |at: usize| covered.map_or(1.0, |covered| covered[at] as f32 * (1.0 / 255.0));
    if map.b == 0.0 {
        let (top, part) = whole(v);
        let (one, two) = (line(top), line(top.saturating_add(1)));
        if (map.a - 1.0).abs() < 1e-7 && part == 0.0 && whole(u).1 == 0.0 {
            // One to one.
            let first = whole(u).0;
            for (at, to) in row.iter_mut().enumerate() { put(to, of(&one[(first + at as i32).clamp(0, wide) as usize]), covered(at)) }
            return;
        }
        for (at, to) in row.iter_mut().enumerate() {
            let (u, across) = whole(u + map.a * at as f64);
            let (a, b) = (u.clamp(0, wide) as usize, u.saturating_add(1).clamp(0, wide) as usize);
            put(to, between(&one[a], &one[b], &two[a], &two[b], across, part), covered(at));
        }
        return;
    }
    for (at, to) in row.iter_mut().enumerate() {
        let ((u, across), (v, part)) = (whole(u + map.a * at as f64), whole(v + map.b * at as f64));
        let (a, b) = (u.clamp(0, wide) as usize, u.saturating_add(1).clamp(0, wide) as usize);
        let (one, two) = (line(v), line(v.saturating_add(1)));
        put(to, between(&one[a], &one[b], &two[a], &two[b], across, part), covered(at));
    }
}

/// The whole pixel before a place, and how far it is to the next.
#[inline(always)]
fn whole(at: f64) -> (i32, f32) {
    // Rounded down by hand: the processor's own way isn't on every one, and then it is a call.
    let near = at + 1e-4;
    let first = near as i32;
    let first = if (first as f64) > near { first - 1 } else { first };
    let part = (at - first as f64) as f32;
    (first, if part < 1e-4 { 0.0 } else { part })
}

#[inline(always)]
fn between(a: &[u8; 4], b: &[u8; 4], c: &[u8; 4], d: &[u8; 4], across: f32, down: f32) -> [f32; 4] {
    let (a, b, c, d) = (of(a), of(b), of(c), of(d));
    let (one, two, three, four) = ((1.0 - across) * (1.0 - down), across * (1.0 - down), (1.0 - across) * down, across * down);
    let mix = |at: usize| a[at] * one + b[at] * two + c[at] * three + d[at] * four;
    [mix(0), mix(1), mix(2), mix(3)]
}
