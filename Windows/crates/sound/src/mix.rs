//! From the film's speakers to those that are there. What has no speaker of its own goes to the nearest ones, as loud as it was; whatever that adds up to is
//! held down by a [`Limiter`], so that talk isn't quieter than it has to be.

use pplay_reel::Place::{self, *};

use crate::shape::{Limiter, MOST};

const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;  // half the power, three decibels less

/// Where the sound of a speaker goes, best first. The first way counts for which all speakers are there.
fn ways(place: Place) -> &'static [&'static [(Place, f32)]] {
    match place {
        Left => &[&[(Left, 1.0)], &[(Centre, HALF)]],
        Right => &[&[(Right, 1.0)], &[(Centre, HALF)]],
        Centre => &[&[(Centre, 1.0)], &[(Left, HALF), (Right, HALF)]],
        // Small speakers can't do anything with it. Somebody who wants it has "Mix to stereo".
        Low => &[&[(Low, 1.0)]],
        LeftOfCentre => &[&[(LeftOfCentre, 1.0)], &[(Left, HALF), (Centre, HALF)], &[(Left, 1.0)], &[(Centre, HALF)]],
        RightOfCentre => &[&[(RightOfCentre, 1.0)], &[(Right, HALF), (Centre, HALF)], &[(Right, 1.0)], &[(Centre, HALF)]],
        SideLeft => &[&[(SideLeft, 1.0)], &[(BackLeft, 1.0)], &[(Left, HALF)], &[(Centre, 0.5)]],
        SideRight => &[&[(SideRight, 1.0)], &[(BackRight, 1.0)], &[(Right, HALF)], &[(Centre, 0.5)]],
        BackLeft => &[&[(BackLeft, 1.0)], &[(SideLeft, 1.0)], &[(Left, HALF)], &[(Centre, 0.5)]],
        BackRight => &[&[(BackRight, 1.0)], &[(SideRight, 1.0)], &[(Right, HALF)], &[(Centre, 0.5)]],
        BackCentre => &[
            &[(BackCentre, 1.0)],
            &[(BackLeft, HALF), (BackRight, HALF)],
            &[(SideLeft, HALF), (SideRight, HALF)],
            &[(Left, 0.5), (Right, 0.5)],
            &[(Centre, HALF)],
        ],
        TopFrontLeft => &[&[(TopFrontLeft, 1.0)], &[(TopSideLeft, 1.0)], &[(Left, HALF)], &[(Centre, 0.5)]],
        TopFrontRight => &[&[(TopFrontRight, 1.0)], &[(TopSideRight, 1.0)], &[(Right, HALF)], &[(Centre, 0.5)]],
        TopBackLeft => &[&[(TopBackLeft, 1.0)], &[(TopSideLeft, 1.0)], &[(BackLeft, HALF)], &[(SideLeft, HALF)], &[(Left, 0.5)], &[(Centre, 0.35)]],
        TopBackRight => &[&[(TopBackRight, 1.0)], &[(TopSideRight, 1.0)], &[(BackRight, HALF)], &[(SideRight, HALF)], &[(Right, 0.5)], &[(Centre, 0.35)]],
        TopSideLeft => {
            &[&[(TopSideLeft, 1.0)], &[(TopFrontLeft, HALF), (TopBackLeft, HALF)], &[(SideLeft, HALF)], &[(BackLeft, HALF)], &[(Left, 0.5)], &[(Centre, 0.35)]]
        }
        TopSideRight => &[
            &[(TopSideRight, 1.0)],
            &[(TopFrontRight, HALF), (TopBackRight, HALF)],
            &[(SideRight, HALF)],
            &[(BackRight, HALF)],
            &[(Right, 0.5)],
            &[(Centre, 0.35)],
        ],
        TopCentre => &[
            &[(TopCentre, 1.0)],
            &[(TopFrontLeft, 0.5), (TopFrontRight, 0.5), (TopBackLeft, 0.5), (TopBackRight, 0.5)],
            &[(TopSideLeft, HALF), (TopSideRight, HALF)],
            &[(Left, 0.5), (Right, 0.5)],
            &[(Centre, 0.5)],
        ],
        TopFrontCentre => &[&[(TopFrontCentre, 1.0)], &[(TopFrontLeft, HALF), (TopFrontRight, HALF)], &[(Centre, HALF)], &[(Left, 0.5), (Right, 0.5)]],
        TopBackCentre => &[
            &[(TopBackCentre, 1.0)],
            &[(TopBackLeft, HALF), (TopBackRight, HALF)],
            &[(BackLeft, 0.5), (BackRight, 0.5)],
            &[(SideLeft, 0.5), (SideRight, 0.5)],
            &[(Left, 0.35), (Right, 0.35)],
            &[(Centre, 0.5)],
        ],
        Other => &[&[(Left, HALF), (Right, HALF)], &[(Centre, HALF)]],
    }
}

pub struct Mix {
    wide: usize, out: usize,
    /// For each of the film's speakers the parts of it that go to each of those that are there.
    parts: Vec<f32>,
    is_same: bool,
    limiter: Option<Limiter>,
}
impl Mix {
    pub fn new(from: &[Place], to: &[Place], rate: u32) -> Mix {
        let (wide, out) = (from.len().min(MOST), to.len().min(MOST));
        let mut parts = vec![0f32; wide * out];
        let index = |place: Place| to.iter().position(|p| *p == place);
        // Five speakers have theirs beside the viewer, whatever the film calls them. Only those of seven are behind.
        let is_beside = from.contains(&Centre) && !from.contains(&SideLeft) && from.contains(&BackLeft) && index(SideLeft).is_some();
        for (k, &place) in from.iter().take(wide).enumerate() {
            let row = &mut parts[k * out..][..out];
            // One for all goes to both sides in full.
            if wide == 1 && index(Centre).is_none() && out > 1 { row[0] = 1.0; row[1] = 1.0; continue }
            let place = match place { BackLeft if is_beside => SideLeft, BackRight if is_beside => SideRight, place => place };
            if let Some(way) = ways(place).iter().find(|way| way.iter().all(|(p, _)| index(*p).is_some())) {
                for &(p, gain) in *way {
                    // With both pairs of the film in one of the device, the one that isn't at home there is softer.
                    let gain = if gain == 1.0 && p != place && from.contains(&p) { HALF } else { gain };
                    if let Some(at) = index(p) { row[at] += gain }
                }
            } else if place != Low && out > 0 {
                row[if out > 1 { k % 2 } else { 0 }] = HALF;
            }
        }
        let is_same = wide == out && (0..wide).all(|k| (0..out).all(|o| parts[k * out + o] == if k == o { 1.0 } else { 0.0 }));
        let most = (0..out).map(|o| (0..wide).map(|k| parts[k * out + o]).sum::<f32>()).fold(0.0, f32::max);
        Mix { wide, out, parts, is_same, limiter: (most > 1.001).then(|| Limiter::new(rate, out)) }
    }
    pub fn is_same(&self) -> bool { self.is_same }
    /// Frames that what comes out is behind what goes in.
    pub fn behind(&self, rate: u32) -> usize { if self.limiter.is_some() { Limiter::behind(rate) } else { 0 } }
    /// How much of speaker `from` goes to speaker `to`.
    pub fn part(&self, from: usize, to: usize) -> f32 { self.parts[from * self.out + to] }
    /// Adds as many frames to `to` as there are in `x`.
    pub fn run(&mut self, x: &[f32], to: &mut Vec<f32>) {
        if self.wide == 0 || self.out == 0 { return }
        if self.is_same { return to.extend_from_slice(x) }
        let start = to.len();
        to.resize(start + x.len() / self.wide * self.out, 0.0);
        for (x, to) in x.chunks_exact(self.wide).zip(to[start..].chunks_exact_mut(self.out)) {
            let mut sums = [0f32; MOST];
            for (v, parts) in x.iter().zip(self.parts.chunks_exact(self.out)) { for (sum, part) in sums.iter_mut().zip(parts) { *sum += v * part } }
            match &mut self.limiter {
                None => to.copy_from_slice(&sums[..self.out]),
                Some(limiter) => {
                    let mut wide = [0f64; MOST];
                    for (wide, sum) in wide.iter_mut().zip(&sums[..self.out]) { *wide = *sum as f64 }
                    limiter.run(&wide[..self.out], true, to);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIVE: [Place; 6] = [Left, Right, Centre, Low, BackLeft, BackRight];
    const SEVEN: [Place; 8] = [Left, Right, Centre, Low, BackLeft, BackRight, SideLeft, SideRight];
    const HIGH: [Place; 12] = [Left, Right, Centre, Low, SideLeft, SideRight, BackLeft, BackRight, TopFrontLeft, TopFrontRight, TopBackLeft, TopBackRight];
    fn row(mix: &Mix, from: usize) -> Vec<f32> { (0..mix.out).map(|to| mix.part(from, to)).collect() }

    #[test]
    fn every_speaker_keeps_its_own() {
        for places in [&FIVE[..], &SEVEN[..], &HIGH[..], &[Left, Right]] { assert!(Mix::new(places, places, 48000).is_same()) }
    }
    #[test]
    fn everything_but_the_bass_goes_to_two() {
        let mix = Mix::new(&HIGH, &[Left, Right], 48000);
        for (k, place) in HIGH.iter().enumerate() {
            let row = row(&mix, k);
            if *place == Low { assert_eq!(row, [0.0, 0.0]) } else { assert!(row[0] + row[1] > 0.4, "{place:?}") }
            // Nothing changes sides.
            if k % 2 == 0 && !matches!(place, Centre) { assert_eq!(row[1], 0.0, "{place:?}") }
        }
        assert_eq!(row(&mix, 2), [HALF, HALF]);
    }
    #[test]
    fn height_goes_below_where_it_was() {
        let mix = Mix::new(&HIGH, &SEVEN, 48000);
        assert_eq!(row(&mix, 8), [HALF, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(row(&mix, 11), [0.0, 0.0, 0.0, 0.0, 0.0, HALF, 0.0, 0.0]);
        assert_eq!(row(&mix, 4), [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    }
    #[test]
    fn five_are_beside_in_a_room_of_seven() {
        let mix = Mix::new(&FIVE, &SEVEN, 48000);
        assert_eq!(row(&mix, 4), [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        let side = [Left, Right, Centre, Low, SideLeft, SideRight];
        assert!(Mix::new(&FIVE, &side, 48000).is_same());
        assert!(Mix::new(&side, &FIVE, 48000).is_same());
        // Seven in a room of five.
        let mix = Mix::new(&SEVEN, &side, 48000);
        assert_eq!(row(&mix, 6), [0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        assert_eq!(row(&mix, 4), [0.0, 0.0, 0.0, 0.0, HALF, 0.0]);
    }
    #[test]
    fn one_plays_on_both_sides() {
        assert_eq!(row(&Mix::new(&[Centre], &[Left, Right], 48000), 0), [1.0, 1.0]);
        assert_eq!(row(&Mix::new(&[Centre], &FIVE, 48000), 0), [0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
        assert_eq!(row(&Mix::new(&[Left, Right], &[Centre], 48000), 0), [HALF]);
    }
    #[test]
    fn nothing_is_louder_than_a_speaker_can_do() {
        let mut mix = Mix::new(&FIVE, &[Left, Right], 48000);
        let x: Vec<f32> = (0..48000).flat_map(|i| [(i as f32 * 0.05).sin() * 0.95; 6]).collect();
        let mut out = vec![];
        mix.run(&x, &mut out);
        assert_eq!(out.len(), 96000);
        assert!(out.iter().all(|v| v.abs() <= 0.9), "{}", out.iter().fold(0f32, |most, v| most.max(v.abs())));
        // What is soft isn't touched.
        let mut mix = Mix::new(&FIVE, &[Left, Right], 48000);
        let x: Vec<f32> = (0..4800).flat_map(|i| [0.0, 0.0, (i as f32 * 0.05).sin() * 0.5, 0.0, 0.0, 0.0]).collect();
        out.clear();
        mix.run(&x, &mut out);
        let late = mix.behind(48000);
        for i in late..4800 { assert!((out[i * 2] - ((i - late) as f32 * 0.05).sin() * 0.5 * HALF).abs() < 1e-6) }
    }
}
