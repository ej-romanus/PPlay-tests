//! Soft pictures: a Gaussian blur of any width.

use crate::paint::in_parts;

/// How far a blur reaches, in pixels. What lies further away counts for less than a step of a colour.
pub(crate) fn reach(sigma: f64) -> i32 { (sigma * 3.0).ceil() as i32 + 1 }

/// The part of a Gaussian that lies below a value.
pub(crate) fn below(value: f64) -> f64 {
    // Abramowitz and Stegun, 7.1.26: right to seven digits.
    let x = value.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let rest = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429)))) * (-x * x).exp();
    if value >= 0.0 { 1.0 - rest / 2.0 } else { rest / 2.0 }
}

/// Blurs pixels of `C` bytes. Outside of them there is nothing. The result keeps its parts of a byte.
///
/// A wide blur is done on a smaller picture, which nobody can tell from the same at full size, and which takes a fraction of the time.
pub(crate) fn blur<const C: usize>(pixels: &[u8], width: usize, height: usize, sigma: f64, threads: usize) -> Vec<f32> {
    if width == 0 || height == 0 { return Vec::new() }
    let mut by = 1usize;
    while sigma / (by * 2) as f64 >= 4.0 { by *= 2 }
    // Making it smaller and larger again blurs a little too.
    let extra = if by == 1 { 0.0 } else { (by * by) as f64 / 3.0 };
    let sigma = (sigma * sigma - extra).max(0.0).sqrt() / by as f64;
    let (small_width, small_height) = (width.div_ceil(by), height.div_ceil(by));
    let share = 1.0 / (by * by) as f32;
    let mut small = vec![0f32; small_width * small_height * C];
    in_parts(&mut small, small_width * C, threads, |first, rows| {
        for (number, row) in rows.chunks_exact_mut(small_width * C).enumerate() {
            let top = (first + number) * by;
            for line in pixels[top * width * C..((top + by).min(height)) * width * C].chunks_exact(width * C) {
                for (cell, pixels) in row.as_chunks_mut::<C>().0.iter_mut().zip(line.chunks(by * C)) {
                    for pixel in pixels.as_chunks::<C>().0 { for channel in 0..C { cell[channel] += pixel[channel] as f32 } }
                }
            }
            for value in row.iter_mut() { *value *= share }
        }
    });

    let arm = (sigma * 3.0).ceil().max(1.0) as usize;
    // What of the curve lies over each pixel, so that a straight edge comes out as in the closed form.
    let mut kernel: Vec<f32> = (0..=arm).map(|at| (below((at as f64 + 0.5) / sigma.max(1e-3)) - below((at as f64 - 0.5) / sigma.max(1e-3))) as f32).collect();
    let all: f32 = kernel[0] + 2.0 * kernel[1..].iter().sum::<f32>();
    for value in &mut kernel { *value /= all }

    // From side to side, then from top to bottom.
    let mut across = vec![0f32; small.len()];
    in_parts(&mut across, small_width * C, threads, |first, rows| {
        for (number, row) in rows.chunks_exact_mut(small_width * C).enumerate() {
            let line = &small[(first + number) * small_width * C..][..small_width * C];
            add(row, line, kernel[0]);
            for (away, weight) in kernel.iter().enumerate().skip(1).take_while(|(away, _)| *away < small_width) {
                let gap = away * C;
                let rest = line.len() - gap;
                add(&mut row[gap..], &line[..rest], *weight);
                add(&mut row[..rest], &line[gap..], *weight);
            }
        }
    });
    let down = &mut small;
    in_parts(down, small_width * C, threads, |first, rows| {
        for (number, row) in rows.chunks_exact_mut(small_width * C).enumerate() {
            row.fill(0.0);
            let y = (first + number) as isize;
            for away in -(arm as isize)..=arm as isize {
                if y + away < 0 || y + away >= small_height as isize { continue }
                add(row, &across[(y + away) as usize * small_width * C..][..small_width * C], kernel[away.unsigned_abs()]);
            }
        }
    });
    if by == 1 { return small }

    // Larger again, bilinear.
    let mut large = across;
    large.clear();
    large.resize(width * height * C, 0.0);
    let small = &small;
    in_parts(&mut large, width * C, threads, |first, rows| {
        let mut mixed = vec![0f32; small_width * C];
        for (number, row) in rows.chunks_exact_mut(width * C).enumerate() {
            let (one, two, part) = between(first + number, by, small_height);
            let (one, two) = (&small[one * small_width * C..][..small_width * C], &small[two * small_width * C..][..small_width * C]);
            for ((mixed, one), two) in mixed.iter_mut().zip(one).zip(two) { *mixed = one + (two - one) * part }
            for (x, pixel) in row.as_chunks_mut::<C>().0.iter_mut().enumerate() {
                let (one, two, part) = between(x, by, small_width);
                for channel in 0..C { let one = mixed[one * C + channel]; pixel[channel] = one + (mixed[two * C + channel] - one) * part }
            }
        }
    });
    large
}

fn add(to: &mut [f32], from: &[f32], weight: f32) { for (to, from) in to.iter_mut().zip(from) { *to += from * weight } }

/// Which two places of the smaller picture a pixel lies between, and how near to the second.
fn between(at: usize, by: usize, count: usize) -> (usize, usize, f32) {
    let place = ((at as f32 + 0.5) / by as f32 - 0.5).max(0.0);
    let one = (place as usize).min(count - 1);
    (one, (one + 1).min(count - 1), place - one as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against the closed form for a box, for narrow and wide blurs.
    #[test]
    fn it_is_a_gaussian() {
        let (width, height) = (400usize, 300usize);
        let mut pixels = vec![0u8; width * height];
        for y in 120..190 { pixels[y * width + 150..y * width + 260].fill(255) }
        for sigma in [0.5, 1.0, 2.0, 5.0, 6.5, 12.5, 25.0, 31.0] {
            let soft = blur::<1>(&pixels, width, height, sigma, 2);
            let mut most = 0f64;
            for y in 0..height {
                for x in 0..width {
                    let part = |from: f64, to: f64, at: usize| { let at = at as f64 + 0.5; below((to - at) / sigma) - below((from - at) / sigma) };
                    let right = 255.0 * part(150.0, 260.0, x) * part(120.0, 190.0, y);
                    most = most.max((right - soft[y * width + x] as f64).abs());
                }
            }
            println!("{sigma}: {most}");
            assert!(most < 1.0, "{sigma}: {most}");
        }
    }
}
