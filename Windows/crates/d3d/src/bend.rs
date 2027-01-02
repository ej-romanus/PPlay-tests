//! Apple's round corners as a table of distances, so that a pixel shader can draw them as exactly as parts of a circle.

use pplay_draw::{Corners, Path, Step, rect};

/// How many places there are from the corner along each edge, 1.6 radii in all.
pub const SIDE: usize = 64;
/// From corners that have only half of the side as room, and so are parts of a circle, to ones with room for all of the curve.
pub const DEPTH: usize = 9;
pub const REACH: f64 = 1.6;

/// For each place how far it is outside of the corner, in radii, as halves: along one edge, then along the other, then how much room there is.
pub fn table() -> Vec<u16> {
    let mut all = vec![0u16; SIDE * SIDE * DEPTH];
    for (depth, layer) in all.chunks_exact_mut(SIDE * SIDE).enumerate() {
        let line = outline(1.0 + 0.528665 * depth as f64 / (DEPTH - 1) as f64);
        // The same on both sides of the diagonal.
        for y in 0..SIDE {
            for x in 0..=y {
                let to = |at: usize| at as f64 / (SIDE - 1) as f64 * REACH;
                let value = half(away(&line, to(x), to(y)) as f32);
                layer[y * SIDE + x] = value;
                layer[x * SIDE + y] = value;
            }
        }
    }
    all
}

/// The upper left corner of a box with a radius of 1, as straight pieces from the left edge to the upper one, both edges drawn on.
/// - `half`: half of the box's shorter side.
fn outline(half: f64) -> Vec<(f64, f64)> {
    let mut path = Path::new();
    path.rounded(rect(0.0, 0.0, half * 2.0, half * 2.0), Corners { top_leading: 1.0, ..Corners::NONE });
    let mut line = vec![(0.0, 10.0)];
    let mut now = pplay_draw::Point::ZERO;
    for step in &path.steps {
        match *step {
            Step::Move(to) | Step::Line(to) => now = to,
            Step::Cubic(one, two, to) => {
                if line.len() == 1 { line.push((now.x, now.y)) }
                for number in 1..=32 {
                    let t = number as f64 / 32.0;
                    let s = 1.0 - t;
                    let (a, b, c, d) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
                    line.push((a * now.x + b * one.x + c * two.x + d * to.x, a * now.y + b * one.y + c * two.y + d * to.y));
                }
                now = to;
            }
            Step::Quad(..) | Step::Close => {}
        }
    }
    line.push((10.0, 0.0));
    line
}

fn away(line: &[(f64, f64)], x: f64, y: f64) -> f64 {
    let (mut least, mut is_outside) = (f64::INFINITY, false);
    for piece in line.windows(2) {
        let ((ax, ay), (bx, by)) = (piece[0], piece[1]);
        let (dx, dy, px, py) = (bx - ax, by - ay, x - ax, y - ay);
        let long = dx * dx + dy * dy;
        if long <= 0.0 { continue }
        let part = ((px * dx + py * dy) / long).clamp(0.0, 1.0);
        let gap = (px - dx * part).powi(2) + (py - dy * part).powi(2);
        // The line goes from the lower left to the upper right, so what is outside lies to its left.
        if gap < least { (least, is_outside) = (gap, dx * py - dy * px < 0.0) }
    }
    if is_outside { least.sqrt() } else { -least.sqrt() }
}

/// A number of 16 bits, as graphics cards have them. Too small ones become 0, too large ones the largest.
pub fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 16) as u16 & 0x8000;
    let size = bits & 0x7fff_ffff;
    if size >= 0x477f_f000 { return sign | 0x7bff }
    if size < 0x3880_0000 { return sign }
    // Rounded to the nearest.
    sign | ((size - 0x3800_0000 + 0x1000) >> 13) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn back(value: u16) -> f64 {
        let (sign, power, part) = (if value & 0x8000 != 0 { -1.0 } else { 1.0 }, (value >> 10 & 31) as i32, (value & 1023) as f64);
        if power == 0 { return 0.0 }
        sign * (1.0 + part / 1024.0) * 2f64.powi(power - 15)
    }

    #[test]
    fn halves() {
        for value in [0.0, 1.0, -1.0, 0.5, 100.25, -0.33, 65000.0, 1e9, 1e-9] {
            let got = back(half(value));
            assert!((got - value.clamp(-65504.0, 65504.0) as f64).abs() <= (value.abs() as f64 * 0.0005).max(1e-4), "{value} {got}");
        }
    }

    /// What the shader makes of the table lies on the outline that `Path::rounded` draws.
    #[test]
    fn corners_are_where_the_outline_is() {
        let table = table();
        let at = |x: usize, y: usize, z: usize| back(table[(z * SIDE + y) * SIDE + x]);
        for (radius, side) in [(8.0, 200.0), (24.0, 300.0), (24.0, 60.0), (30.0, 60.0), (160.0, 1000.0)] {
            let corners = Corners { top_leading: radius, ..Corners::NONE };
            let mut path = Path::new();
            path.rounded(rect(0.0, 0.0, side, side), corners);
            let depth = ((side / 2.0 / radius - 1.0) / 0.528665).clamp(0.0, 1.0) * (DEPTH - 1) as f64;
            let mut now = pplay_draw::Point::ZERO;
            let mut most = 0f64;
            for step in &path.steps {
                if let Step::Cubic(one, two, to) = *step {
                    for number in 0..=20 {
                        let (t, s) = (number as f64 / 20.0, 1.0 - number as f64 / 20.0);
                        let mix = |a: f64, b: f64, c: f64, d: f64| s * s * s * a + 3.0 * s * s * t * b + 3.0 * s * t * t * c + t * t * t * d;
                        let to_cell = |value: f64| (value / radius / REACH * (SIDE - 1) as f64).min((SIDE - 1) as f64);
                        let (x, y) = (to_cell(mix(now.x, one.x, two.x, to.x)), to_cell(mix(now.y, one.y, two.y, to.y)));
                        let (i, j, k) = ((x as usize).min(SIDE - 2), (y as usize).min(SIDE - 2), (depth as usize).min(DEPTH - 2));
                        let (u, v, w) = (x - i as f64, y - j as f64, depth - k as f64);
                        let layer = |k: usize| {
                            (at(i, j, k) * (1.0 - u) + at(i + 1, j, k) * u) * (1.0 - v) + (at(i, j + 1, k) * (1.0 - u) + at(i + 1, j + 1, k) * u) * v
                        };
                        most = most.max(((layer(k) * (1.0 - w) + layer(k + 1) * w) * radius).abs());
                    }
                    now = to;
                } else if let Step::Move(to) | Step::Line(to) = *step { now = to }
            }
            println!("radius {radius} in {side}: {most:.3} pixels");
            assert!(most < 0.25, "radius {radius} in {side}: {most}");
        }
    }
}
