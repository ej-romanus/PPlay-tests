//! Dolby Vision's curves as the shaders take them. Where one depends on its own number only, a table has it. The others are worked out from all three.

use pplay_reel::dolby::layers::Tables;
use pplay_reel::dolby::{Mapping, Piece};

pub const STEPS: usize = 1025;
const PIECES: usize = 8;

/// What goes into `bends`: a row for each part, from 0 to 1.
pub fn table(mapping: &Mapping) -> Vec<f32> {
    mapping.curves.iter().flat_map(|curve| (0..STEPS).map(move |at| {
        let at = at as f32 / (STEPS - 1) as f32;
        match curve.piece(at) { Some((_, Piece::Plain([a, b, c]), at)) => (a + at * (b + at * c)).clamp(0.0, 1.0), _ => at }
    })).collect()
}
/// What goes into `pieces`, and how many pieces each part has, or 0 where the table says it all.
pub fn pieces(mapping: &Mapping) -> (Vec<[f32; 4]>, [u32; 4]) {
    let mut rows = vec![[0f32; 4]; 24 + 24 * 6];
    let mut counts = [0; 4];
    for (part, curve) in mapping.curves.iter().enumerate() {
        if !curve.pieces.iter().any(|piece| matches!(piece, Piece::Mixed { .. })) { continue }
        counts[part] = curve.pieces.len().min(PIECES) as u32;
        for (at, piece) in curve.pieces.iter().take(PIECES).enumerate() {
            let own = part * PIECES + at;
            let Piece::Mixed { order, constant, factors } = piece else { rows[own] = [curve.places.get(at).copied().unwrap_or(0.0), 0.0, 0.0, 0.0]; continue };
            rows[own] = [curve.places.get(at).copied().unwrap_or(0.0), f32::from((*order).min(3)), *constant, 0.0];
            for (k, f) in factors.iter().enumerate() { rows[24 + own * 6 + k * 2] = [f[0], f[1], f[2], f[3]]; rows[24 + own * 6 + k * 2 + 1] = [f[4], f[5], f[6], 0.0] }
        }
    }
    (rows, counts)
}
/// Where each part begins and ends.
pub fn ends(mapping: &Mapping) -> [[f32; 4]; 2] {
    let of = |last: bool| std::array::from_fn(|part| mapping.curves.get(part).and_then(|curve| if last { curve.places.last() } else { curve.places.first() }).copied().unwrap_or(if last { 1.0 } else { 0.0 }));
    [of(false), of(true)]
}
/// What goes into `sums`, for putting both layers together.
pub fn sums(tables: &Tables) -> Vec<i32> {
    let (bent, rest) = (tables.bent.iter().flatten().map(|v| i32::from(*v)), tables.rest.iter().flatten().map(|v| i32::from(*v)));
    bent.chain(rest).chain(tables.mixed.iter().flatten().map(|v| i32::from(*v))).collect()
}
