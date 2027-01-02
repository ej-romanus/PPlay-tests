//! Draws a [`Scene`] into memory, without a graphics card: for tests, for looking at pages on Linux, and as the yardstick for the renderer
//! that uses a graphics card.
//!
//! Where that one has to come to the same pixels, this is what counts here:
//! * Colours are blended as their sRGB values are, and gradients go from one colour to the next before they are multiplied with their opacity.
//! * Edges of upright boxes within a fiftieth of a pixel of a whole one lie on it. Others cover a part of their pixels, exactly that part.
//! * A picture made smaller by more than 2 is taken from the next larger of its halved copies, and is bilinear from there.
//! * A group is masked, then its saturation changes, then it is blurred, then it gets its opacity and is cut. Only its own opacity counts, not the
//!   one of its `Begin` item. Clips that cut the group don't cut what is in it a second time.
//! * Letters stand on whole pixels from top to bottom, and on the nearest quarter from side to side.

use std::io;
use std::path::Path;

use pplay_draw::{Picture, Renderer, Scene};

mod blur;
mod cover;
mod levels;
mod paint;
mod plan;
pub mod samples;

use cover::Bounds;

/// What is seen where the film is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Film {
    #[default] Black,
    /// Nothing, as in a window that lies in front of a film in a plane of its own.
    Hole,
    /// Over the whole area of the film.
    Picture(Picture),
}

/// A renderer whose screen is memory.
pub struct Soft {
    pub film: Film,
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    threads: usize,
    kept: plan::Kept,
}

impl Default for Soft { fn default() -> Self { Soft::new() } }

impl Soft {
    pub fn new() -> Soft {
        let threads = std::thread::available_parallelism().map_or(1, |count| count.get().min(16));
        Soft { film: Film::Black, pixels: Vec::new(), width: 0, height: 0, threads, kept: plan::Kept::default() }
    }
    pub fn with_film(film: Picture) -> Soft { Soft { film: Film::Picture(film), ..Soft::new() } }

    pub fn width(&self) -> u32 { self.width }
    pub fn height(&self) -> u32 { self.height }
    /// Red, green, blue and opacity, multiplied with it, line by line.
    pub fn pixels(&self) -> &[u8] { &self.pixels }
    pub fn picture(&self) -> Picture { Picture::new(self.width, self.height, self.pixels.clone()) }
    /// As the file of a picture. Empty when nothing was drawn.
    pub fn png(&self) -> Vec<u8> { png(self.width, self.height, &self.pixels).unwrap_or_default() }
    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> { std::fs::write(path, png(self.width, self.height, &self.pixels)?) }
}

impl Renderer for Soft {
    fn draw(&mut self, scene: &Scene) {
        let side = |points: f64| (points * scene.scale - 0.02).ceil().clamp(0.0, 32_767.0) as u32;
        (self.width, self.height) = (side(scene.size.w), side(scene.size.h));
        self.pixels.clear();
        self.pixels.resize(self.width as usize * self.height as usize * 4, 0);
        let bounds = Bounds::new(0, 0, self.width as i32, self.height as i32);
        if bounds.is_empty() { return }
        self.kept.tidy();
        let (mut nodes, plan) = plan::Maker::new(scene, &self.film, &mut self.kept).everything(bounds);
        paint::paint(&mut nodes, &plan, bounds, &mut self.pixels, self.threads);
    }
}

fn png(width: u32, height: u32, pixels: &[u8]) -> io::Result<Vec<u8>> {
    let pixels = tiny_skia::PixmapRef::from_bytes(pixels, width, height).ok_or_else(|| io::Error::other("there is no picture"))?;
    pixels.encode_png().map_err(io::Error::other)
}

pub fn save(picture: &Picture, path: impl AsRef<Path>) -> io::Result<()> { std::fs::write(path, png(picture.width, picture.height, &picture.pixels)?) }

/// Reads a PNG, such as one that was saved before.
pub fn load(path: impl AsRef<Path>) -> io::Result<Picture> {
    let pixels = tiny_skia::Pixmap::decode_png(&std::fs::read(path)?).map_err(io::Error::other)?;
    Ok(Picture::new(pixels.width(), pixels.height(), pixels.take()))
}

/// How different two pictures are. All but `share` in steps of a colour, from 0 to 255.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Difference {
    /// Of any one colour of any one pixel. Large where an edge lies a little differently, which nobody sees.
    pub most: u8,
    /// Of all.
    pub mean: f64,
    /// How many of the pixels differ by more than 8 steps, from 0 to 1.
    pub share: f64,
    /// The largest difference between the means of four by four pixels. What is large here can be seen.
    pub seen: f64,
    /// Where that is, in pixels.
    pub at: (u32, u32),
}

impl Difference {
    /// Nobody could tell them apart.
    pub fn is_small(&self) -> bool { self.seen <= 10.0 && self.mean <= 1.0 }
}

/// Two of different sizes are as different as can be.
pub fn compare(one: &Picture, two: &Picture) -> Difference {
    if (one.width, one.height) != (two.width, two.height) { return Difference { most: 255, mean: 255.0, share: 1.0, seen: 255.0, at: (0, 0) } }
    let (width, height) = (one.width as usize, one.height as usize);
    let (mut most, mut sum, mut many) = (0u8, 0u64, 0usize);
    let (mut seen, mut at) = (0f64, (0, 0));
    let mut blocks = vec![[0i32; 4]; width.div_ceil(4)];
    for y in 0..height {
        if y % 4 == 0 { blocks.fill([0; 4]) }
        let (one, two) = (one.pixels[y * width * 4..][..width * 4].as_chunks::<4>().0, two.pixels[y * width * 4..][..width * 4].as_chunks::<4>().0);
        for (x, (one, two)) in one.iter().zip(two).enumerate() {
            let mut here = 0;
            for channel in 0..4 {
                let apart = one[channel].abs_diff(two[channel]);
                here = here.max(apart);
                sum += apart as u64;
                blocks[x / 4][channel] += one[channel] as i32 - two[channel] as i32;
            }
            most = most.max(here);
            if here > 8 { many += 1 }
        }
        if y % 4 == 3 || y + 1 == height {
            for (number, block) in blocks.iter().enumerate() {
                let count = ((width - number * 4).min(4) * (y % 4 + 1)) as f64;
                let apart = block.iter().map(|sum| sum.abs()).max().unwrap_or(0) as f64 / count;
                if apart > seen { (seen, at) = (apart, (number as u32 * 4, (y - y % 4) as u32)) }
            }
        }
    }
    let count = (width * height).max(1) as f64;
    Difference { most, mean: sum as f64 / count / 4.0, share: many as f64 / count, seen, at }
}

/// A picture of where two differ, eight times as strong as they do, on black. For looking at.
pub fn difference(one: &Picture, two: &Picture) -> Option<Picture> {
    if (one.width, one.height) != (two.width, two.height) { return None }
    let pixels = one.pixels.as_chunks::<4>().0.iter().zip(two.pixels.as_chunks::<4>().0).flat_map(|(one, two)| {
        // What differs only in its opacity is white.
        let through = one[3].abs_diff(two[3]).saturating_mul(8);
        let apart = |channel: usize| one[channel].abs_diff(two[channel]).saturating_mul(8).max(through);
        [apart(0), apart(1), apart(2), 255]
    }).collect();
    Some(Picture::new(one.width, one.height, pixels))
}

#[cfg(test)]
mod tests;
