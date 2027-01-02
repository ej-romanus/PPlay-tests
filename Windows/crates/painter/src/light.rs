//! Light and the numbers that stand for it: the curves of films and screens, and from one set of colours to another.

use pplay_reel::{Matrix, Primaries};

/// Nits shown as the white of an ordinary film, as in BT.2408.
pub const WHITE: f32 = 203.0;
pub type Three = [[f64; 3]; 3];

/// Nits to the number from 0 to 1 that stands for them in PQ.
pub fn pq(nits: f64) -> f64 {
    let y = (nits.max(0.0) / 10000.0).powf(0.1593017578125);
    ((0.8359375 + 18.8515625 * y) / (1.0 + 18.6875 * y)).powf(78.84375)
}
pub fn nits(code: f64) -> f64 {
    let p = code.clamp(0.0, 1.0).powf(1.0 / 78.84375);
    10000.0 * ((p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p)).powf(1.0 / 0.1593017578125)
}

pub const ONE: Three = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
pub fn times(a: &Three, b: &Three) -> Three { std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum())) }
pub fn apply(a: &Three, v: [f64; 3]) -> [f64; 3] { a.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2]) }
pub fn scaled(a: &Three, by: f64) -> Three { a.map(|row| row.map(|value| value * by)) }
pub fn inverse(m: &Three) -> Three {
    let part = |r: usize, c: usize| {
        let at = |i: usize, j: usize| m[(r + i) % 3][(c + j) % 3];
        at(1, 1) * at(2, 2) - at(1, 2) * at(2, 1)
    };
    let all = (0..3).map(|c| m[0][c] * part(0, c)).sum::<f64>();
    std::array::from_fn(|i| std::array::from_fn(|j| part(j, i) / all))
}

/// Where red, green, blue and white lie, as H.273 has them.
fn places(of: Primaries) -> [[f64; 2]; 4] {
    const DAY: [f64; 2] = [0.3127, 0.3290];
    const C: [f64; 2] = [0.310, 0.316];
    match of {
        Primaries::Bt709 => [[0.64, 0.33], [0.30, 0.60], [0.15, 0.06], DAY],
        Primaries::Bt470M => [[0.67, 0.33], [0.21, 0.71], [0.14, 0.08], C],
        Primaries::Bt601_625 => [[0.64, 0.33], [0.29, 0.60], [0.15, 0.06], DAY],
        Primaries::Bt601_525 => [[0.630, 0.340], [0.310, 0.595], [0.155, 0.070], DAY],
        Primaries::Film => [[0.681, 0.319], [0.243, 0.692], [0.145, 0.049], C],
        Primaries::Bt2020 => [[0.708, 0.292], [0.170, 0.797], [0.131, 0.046], DAY],
        Primaries::DciP3 => [[0.680, 0.320], [0.265, 0.690], [0.150, 0.060], [0.314, 0.351]],
        Primaries::DisplayP3 => [[0.680, 0.320], [0.265, 0.690], [0.150, 0.060], DAY],
    }
}
fn whole(place: [f64; 2]) -> [f64; 3] { [place[0] / place[1], 1.0, (1.0 - place[0] - place[1]) / place[1]] }
fn to_xyz(of: Primaries) -> Three {
    let [r, g, b, white] = places(of).map(whole);
    let columns: Three = std::array::from_fn(|i| [r[i], g[i], b[i]]);
    let much = apply(&inverse(&columns), white);
    std::array::from_fn(|i| std::array::from_fn(|j| columns[i][j] * much[j]))
}
/// Light in one set of colours to light in another. White stays white (Bradford's way).
pub fn between(from: Primaries, to: Primaries) -> Three {
    if from == to { return ONE }
    const EYE: Three = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]];
    let (here, there) = (apply(&EYE, whole(places(from)[3])), apply(&EYE, whole(places(to)[3])));
    let bend: Three = std::array::from_fn(|i| std::array::from_fn(|j| if i == j { there[i] / here[i] } else { 0.0 }));
    let white = times(&inverse(&EYE), &times(&bend, &EYE));
    times(&inverse(&to_xyz(to)), &times(&white, &to_xyz(from)))
}
/// How much red, green and blue count for how bright something is.
pub fn shares(of: Primaries) -> [f64; 3] { to_xyz(of)[1] }

/// Red and blue's part of the light that a film was stored with.
fn parts(of: Matrix) -> (f64, f64) {
    match of {
        Matrix::Bt601 => (0.299, 0.114),
        Matrix::Fcc => (0.30, 0.11),
        Matrix::Smpte240 => (0.212, 0.087),
        Matrix::Bt2020 | Matrix::Bt2020Constant => (0.2627, 0.0593),
        _ => (0.2126, 0.0722),
    }
}
/// From light (0 to 1) and blue and red (-0.5 to 0.5) to red, green and blue, which are still bent as the film has them. For ICtCp it is the eye's three kinds of light.
pub fn unmixed(of: Matrix, is_hlg: bool) -> Three {
    match of {
        // The planes come as green, blue and red.
        Matrix::Rgb => [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        // The first colour is green's, the second orange's.
        Matrix::YCgCo => [[1.0, -1.0, 1.0], [1.0, 1.0, 0.0], [1.0, -1.0, -1.0]],
        Matrix::ICtCp => inverse(&if is_hlg { ICTCP_HLG } else { ICTCP }),
        Matrix::Dolby => ONE,
        _ => {
            let (kr, kb) = parts(of);
            let kg = 1.0 - kr - kb;
            let (red, blue) = (2.0 * (1.0 - kr), 2.0 * (1.0 - kb));
            [[1.0, 0.0, red], [1.0, -blue * kb / kg, -red * kr / kg], [1.0, blue, 0.0]]
        }
    }
}
/// BT.2020 to the eye's three kinds of light, and those, bent with PQ, to how bright and which colour (BT.2100).
pub const TO_EYE: Three = [[1688.0 / 4096.0, 2146.0 / 4096.0, 262.0 / 4096.0], [683.0 / 4096.0, 2951.0 / 4096.0, 462.0 / 4096.0], [99.0 / 4096.0, 309.0 / 4096.0, 3688.0 / 4096.0]];
pub const ICTCP: Three = [[0.5, 0.5, 0.0], [6610.0 / 4096.0, -13613.0 / 4096.0, 7003.0 / 4096.0], [17933.0 / 4096.0, -17390.0 / 4096.0, -543.0 / 4096.0]];
pub const ICTCP_HLG: Three = [[0.5, 0.5, 0.0], [3625.0 / 4096.0, -7465.0 / 4096.0, 3840.0 / 4096.0], [9500.0 / 4096.0, -9212.0 / 4096.0, -288.0 / 4096.0]];
