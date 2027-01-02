//! Pictures say in a profile what their numbers mean. What the store keeps is always in sRGB, as the screen gets it.

use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use moxcms::{ColorProfile, DataColorSpace, InPlaceTransformExecutor, Layout, RenderingIntent, TransformExecutor, TransformOptions};

/// How many colours a picture's pixels are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Rgb, Rgba, /** As printers count, each turned round: 255 is no ink. */ Cmyk }

/// The way from a picture's own colours to sRGB.
pub enum Change {
    Colours(Arc<dyn InPlaceTransformExecutor<u8> + Send + Sync>),
    /// One colour for each brightness.
    Greys(Box<[[u8; 3]; 256]>),
    Inks(Arc<dyn TransformExecutor<u8> + Send + Sync>),
}

/// The few profiles there are come again and again, and working one out takes as long as a small picture.
static KNOWN: Mutex<Vec<(u64, Option<Arc<Change>>)>> = Mutex::new(Vec::new());

/// `None` where there is nothing to change, or nothing that one could go by.
pub fn change(profile: &[u8], kind: Kind) -> Option<Arc<Change>> {
    let mut hasher = rustc_hash::FxHasher::default();
    (profile, kind == Kind::Cmyk).hash(&mut hasher);
    let key = hasher.finish();
    if let Ok(mut known) = KNOWN.lock() && let Some(at) = known.iter().position(|(other, _)| *other == key) {
        known[..=at].rotate_right(1);
        return known[0].1.clone();
    }
    let found = work_out(profile, kind).map(Arc::new);
    if let Ok(mut known) = KNOWN.lock() {
        known.insert(0, (key, found.clone()));
        known.truncate(8);
    }
    found
}

fn work_out(profile: &[u8], kind: Kind) -> Option<Change> {
    let from = ColorProfile::new_from_slice(profile).ok()?;
    let (to, options) = (ColorProfile::new_srgb(), TransformOptions { rendering_intent: RenderingIntent::RelativeColorimetric, ..Default::default() });
    match (kind, from.color_space) {
        (Kind::Cmyk, DataColorSpace::Cmyk) => from.create_transform_8bit(Layout::Rgba, &to, Layout::Rgb, options).ok().map(Change::Inks),
        (Kind::Rgb | Kind::Rgba, DataColorSpace::Rgb) => {
            let way = from.create_in_place_transform_8bit(Layout::Rgba, &to, options).ok()?;
            // Most of them only say that it is sRGB, in one of many ways.
            let samples: Vec<u8> = (0..216).flat_map(|at: u32| [(at % 6 * 51) as u8, (at / 6 % 6 * 51) as u8, (at / 36 * 51) as u8, 255]).collect();
            let mut changed = samples.clone();
            way.transform(&mut changed).ok()?;
            let is_same = samples.iter().zip(&changed).all(|(one, other)| one.abs_diff(*other) <= 1);
            (!is_same).then_some(Change::Colours(way))
        }
        (Kind::Rgb | Kind::Rgba, DataColorSpace::Gray) => {
            let way = from.create_transform_8bit(Layout::Gray, &to, Layout::Rgb, options).ok()?;
            let (steps, mut colours) = (std::array::from_fn::<u8, 256, _>(|at| at as u8), [0; 768]);
            way.transform(&steps, &mut colours).ok()?;
            let table: Box<[[u8; 3]; 256]> = Box::new(std::array::from_fn(|at| [colours[at * 3], colours[at * 3 + 1], colours[at * 3 + 2]]));
            let is_same = table.iter().enumerate().all(|(at, colour)| colour.iter().all(|part| part.abs_diff(at as u8) <= 1));
            (!is_same).then_some(Change::Greys(table))
        }
        _ => None,
    }
}

impl Change {
    /// For pixels of four bytes that aren't multiplied with their opacity, which stays as it is.
    pub fn apply(&self, pixels: &mut [u8]) {
        match self {
            // It only fails for pixels that aren't whole.
            Change::Colours(way) => { let _ = way.transform(pixels); }
            Change::Greys(table) => for pixel in pixels.as_chunks_mut::<4>().0 { let colour = table[pixel[0] as usize]; pixel[..3].copy_from_slice(&colour) },
            Change::Inks(_) => {}
        }
    }
}

/// From ink to light. Without a profile it is the usual guess: each ink takes its light away, and black takes some of all.
pub fn light_of_inks(inks: &mut [u8], change: Option<&Change>) {
    if let Some(Change::Inks(way)) = change {
        for ink in inks.iter_mut() { *ink = 255 - *ink }
        let mut light = vec![0; inks.len() / 4 * 3];
        if way.transform(inks, &mut light).is_ok() {
            for (to, from) in inks.as_chunks_mut::<4>().0.iter_mut().zip(light.as_chunks::<3>().0) { *to = [from[0], from[1], from[2], 255] }
            return;
        }
        for ink in inks.iter_mut() { *ink = 255 - *ink }
    }
    for pixel in inks.as_chunks_mut::<4>().0 {
        let black = pixel[3] as u32;
        for part in &mut pixel[..3] { *part = ((*part as u32 * black + 127) / 255) as u8 }
        pixel[3] = 255;
    }
}
