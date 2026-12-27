//! Which speakers play an object. Each has a place in the room, and an object is shared among those around it so that it
//! is as loud everywhere: first between floor and ceiling, then front and back, then left and right.
pub const OUT: usize = 12;
/// In the order of Apple's layout Atmos_7_1_4, which has the side speakers before the rear ones.
pub type Gains = [f32; OUT];
const L: usize = 0;
const R: usize = 1;
const C: usize = 2;
const LFE: usize = 3;
const LS: usize = 4;
const RS: usize = 5;
const LB: usize = 6;
const RB: usize = 7;
const LTF: usize = 8;
const RTF: usize = 9;
const LTR: usize = 10;
const RTR: usize = 11;

/// Rows from front to back, each with its speakers from left to right. Everything goes from -1 to 1.
type Row = (f32, &'static [(f32, usize)]);
const FLOOR: [Row; 3] = [(1., &[(-1., L), (0., C), (1., R)]), (0., &[(-1., LS), (1., RS)]), (-1., &[(-1., LB), (1., RB)])];
const CEILING: [Row; 2] = [(0.5, &[(-0.5, LTF), (0.5, RTF)]), (-0.5, &[(-0.5, LTR), (0.5, RTR)])];

pub struct Spot {
    /// Left to right and back to front from -1 to 1, floor to ceiling from 0 to 1.
    pub at: [f32; 3],
    pub size: [f32; 3],
    /// Beyond the walls, from the middle of the room.
    pub distance: Option<f32>,
    pub zones: u8,
    pub high: bool,
    pub snap: bool,
}

/// How much of it the first and the second get, at t from one to the other.
fn share(t: f32) -> (f32, f32) {
    let (s, c) = (t.clamp(0., 1.) * std::f32::consts::FRAC_PI_2).sin_cos();
    (c, s)
}

/// Speakers some objects have to stay out of.
fn allowed(zones: u8, high: bool, speaker: usize) -> bool {
    if speaker >= LTF {
        return high;
    }
    match zones {
        1 => speaker != LB && speaker != RB,
        2 => speaker != LS && speaker != RS,
        3 => matches!(speaker, C | LB | RB),
        4 => speaker <= C,
        5 => speaker > LFE,
        _ => true,
    }
}

fn along(speakers: &[(f32, usize)], x: f32, gain: f32, out: &mut Gains) {
    let next = speakers.iter().position(|s| s.0 >= x).unwrap_or(speakers.len());
    if next == 0 || next == speakers.len() {
        out[speakers[next.min(speakers.len() - 1)].1] += gain;
        return;
    }
    let (a, b) = (speakers[next - 1], speakers[next]);
    let (first, second) = share((x - a.0) / (b.0 - a.0));
    out[a.1] += gain * first;
    out[b.1] += gain * second;
}

/// The speakers of those rows that an object may use.
fn open(rows: &[Row], spot: &Spot) -> Vec<(f32, Vec<(f32, usize)>)> {
    rows.iter()
        .map(|r| (r.0, r.1.iter().copied().filter(|s| allowed(spot.zones, spot.high, s.1)).collect::<Vec<_>>()))
        .filter(|r| !r.1.is_empty())
        .collect()
}

fn plane(rows: &[(f32, Vec<(f32, usize)>)], x: f32, y: f32, gain: f32, out: &mut Gains) {
    let next = rows.iter().position(|r| r.0 <= y).unwrap_or(rows.len());
    if next == 0 || next == rows.len() {
        along(&rows[next.min(rows.len() - 1)].1, x, gain, out);
    } else {
        let (a, b) = (&rows[next - 1], &rows[next]);
        let (first, second) = share((a.0 - y) / (a.0 - b.0));
        along(&a.1, x, gain * first, out);
        along(&b.1, x, gain * second, out);
    }
}

pub fn object(spot: &Spot) -> Gains {
    let mut at = [spot.at[0].clamp(-1., 1.), spot.at[1].clamp(-1., 1.), spot.at[2].clamp(0., 1.)];
    if let Some(far) = spot.distance {
        // Out along the same line, as far as the wall.
        let most = at.iter().fold(0f32, |m, v| m.max(v.abs()));
        if most > 0. {
            let by = far.min(1. / most).max(1.);
            at.iter_mut().for_each(|v| *v *= by);
        }
    }
    if spot.snap {
        let mut nearest = (f32::MAX, C);
        for (z, rows) in [(0., &FLOOR[..]), (1., &CEILING[..])] {
            for (y, speakers) in rows {
                for &(x, n) in speakers.iter().filter(|s| allowed(spot.zones, spot.high, s.1)) {
                    let d = (x - at[0]).powi(2) + (y - at[1]).powi(2) + (z - at[2]).powi(2);
                    if d < nearest.0 {
                        nearest = (d, n);
                    }
                }
            }
        }
        let mut out = [0.; OUT];
        out[nearest.1] = 1.;
        return out;
    }
    let (floor, ceiling) = (open(&FLOOR, spot), open(&CEILING, spot));
    let point = |at: [f32; 3]| {
        let mut out = [0.; OUT];
        let (low, high) = share(if spot.high { at[2] } else { 0. });
        if high > 0. {
            plane(&ceiling, at[0], at[1], high, &mut out);
        }
        plane(&floor, at[0], at[1], low, &mut out);
        out
    };
    if spot.size.iter().all(|&s| s < 0.01) {
        return point(at);
    }
    // A large object is as many small ones, together as loud as one.
    let mut power = [0f32; OUT];
    for i in 0..125 {
        let to = |k: i32| (k - 2) as f32 / 2.;
        let p = point([
            (at[0] + to(i % 5) * spot.size[0]).clamp(-1., 1.),
            (at[1] + to(i / 5 % 5) * spot.size[1]).clamp(-1., 1.),
            (at[2] + to(i / 25) * spot.size[2] / 2.).clamp(0., 1.),
        ]);
        for c in 0..OUT {
            power[c] += p[c] * p[c] / 125.;
        }
    }
    power.map(f32::sqrt)
}

/// Sound made for one speaker. The labels are Dolby's, in its order.
pub fn bed(label: usize) -> Gains {
    const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let to: &[(usize, f32)] = match label {
        0 => &[(L, 1.)],
        1 => &[(R, 1.)],
        2 => &[(C, 1.)],
        3 | 16 => &[(LFE, 1.)],
        4 => &[(LS, 1.)],
        5 => &[(RS, 1.)],
        6 => &[(LB, 1.)],
        7 => &[(RB, 1.)],
        8 => &[(LTF, 1.)],
        9 => &[(RTF, 1.)],
        10 => &[(LTF, HALF), (LTR, HALF)],
        11 => &[(RTF, HALF), (RTR, HALF)],
        12 => &[(LTR, 1.)],
        13 => &[(RTR, 1.)],
        14 => &[(L, HALF), (LS, HALF)],
        15 => &[(R, HALF), (RS, HALF)],
        _ => &[],
    };
    let mut out = [0.; OUT];
    to.iter().for_each(|&(n, g)| out[n] = g);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(x: f32, y: f32, z: f32) -> Spot {
        Spot { at: [x, y, z], size: [0.; 3], distance: None, zones: 0, high: true, snap: false }
    }
    fn only(g: Gains, n: usize) {
        for (i, v) in g.iter().enumerate() {
            assert!((v - if i == n { 1. } else { 0. }).abs() < 1e-3, "speaker {i} has {v}, for {n}: {g:?}");
        }
    }
    #[test]
    fn corners_are_speakers() {
        only(object(&at(-1., 1., 0.)), L);
        only(object(&at(0., 1., 0.)), C);
        only(object(&at(1., 0., 0.)), RS);
        only(object(&at(-1., -1., 0.)), LB);
        only(object(&at(-1., 1., 1.)), LTF);
        only(object(&at(1., 1., 1.)), RTF);
        only(object(&at(-0.5, -0.5, 1.)), LTR);
        only(object(&at(1., -1., 1.)), RTR);
    }
    #[test]
    fn as_loud_everywhere() {
        for i in 0..9261 {
            let v = |k: i32| k as f32 / 10. - 1.;
            for size in [0., 0.3, 1.] {
                for zones in 0..6 {
                    let mut s = at(v(i % 21), v(i / 21 % 21), v(i / 441));
                    s.size = [size; 3];
                    s.zones = zones;
                    s.high = i % 2 == 0;
                    if size > 0. && i % 37 != 0 { continue; }
                    let g = object(&s);
                    let power: f32 = g.iter().map(|v| v * v).sum();
                    assert!((power - 1.).abs() < 1e-3, "{:?} size {size} zones {zones}: {power}", s.at);
                    assert_eq!(g[LFE], 0.);
                    assert!(s.high || g[LTF..].iter().all(|&v| v == 0.));
                }
            }
        }
    }
    #[test]
    fn moves_without_a_jump() {
        let mut last = object(&at(-1., 0.3, 0.));
        for k in 1..=400 {
            let t = k as f32 / 400.;
            let g = object(&at(t * 2. - 1., 0.3 - t, t));
            assert!(g.iter().zip(last).all(|(a, b)| (a - b).abs() < 0.03));
            last = g;
        }
    }
    #[test]
    fn overhead_is_overhead() {
        let g = object(&at(0., 0., 1.));
        assert!(g[LTF..].iter().all(|&v| (v - 0.5).abs() < 1e-3) && g[..LTF].iter().all(|&v| v < 1e-3));
        let far = object(&Spot { distance: Some(f32::INFINITY), ..at(0., 0.2, 0.1) });
        // Straight ahead at the wall, halfway up.
        assert!((far[C] - 0.5f32.sqrt()).abs() < 1e-3 && (far[LTF] - 0.5).abs() < 1e-3 && (far[RTF] - 0.5).abs() < 1e-3);
        only(object(&Spot { snap: true, ..at(-0.4, 0.4, 0.9) }), LTF);
    }
    #[test]
    fn beds_go_to_their_speakers() {
        for label in 0..17 {
            assert!((bed(label).iter().map(|v| v * v).sum::<f32>() - 1.).abs() < 1e-3);
        }
        only(bed(4), LS);
        only(bed(6), LB);
    }
}
