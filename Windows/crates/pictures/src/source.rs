//! A picture as it came from the internet, and what it takes to get at its pixels. Nothing in here trusts what it is given.
//!
//! AVIF is no picture here. The decoder for it in Rust (rav1d 1.1) ends the whole program when a file is damaged, which cannot be caught. Servers only
//! send AVIF to those who ask for it, and this app doesn't.

use std::cell::Cell;
use std::io::Cursor;
use std::sync::{Arc, OnceLock};

use resvg::usvg;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::{DecoderOptions, JpegScale};

use crate::colours::{Change, Kind, change};

/// No picture that anyone shows is larger. A small file can claim to be, and would take all the memory there is.
const MOST_PIXELS: u64 = 50_000_000;
/// On one side.
const LONGEST: u32 = 32_000;

enum Form { Jpeg, Png, WebP, Gif, Icon, Drawing(Box<usvg::Tree>) }

pub struct Source<'a> {
    data: &'a [u8],
    form: Form,
    /// As it is stored.
    width: u32,
    height: u32,
    /// How it is to be turned to stand upright, as cameras note it: from 1, which is not at all, to 8.
    turned: u8,
}

/// What was decoded.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    /// Line by line without gaps. With opacity, they are multiplied with it.
    pub bytes: Vec<u8>,
    pub kind: Kind,
    /// What is still to be done to the colours, which is less work once the picture is small.
    pub change: Option<Arc<Change>>,
}

thread_local! {
    /// A large block of memory is slow to get, and the next picture needs one too.
    static SPARE: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
}

/// Filled with anything.
fn room(size: usize) -> Vec<u8> {
    let mut room = SPARE.take();
    if room.len() < size { room.resize(size, 0) } else { room.truncate(size) }
    room
}

impl Drop for Pixels {
    fn drop(&mut self) {
        let bytes = std::mem::take(&mut self.bytes);
        if bytes.capacity() <= 16 << 20 { SPARE.set(bytes) }
    }
}

impl<'a> Source<'a> {
    /// `None` for what isn't a picture, such as a page that says so.
    pub fn open(data: &'a [u8]) -> Option<Source<'a>> {
        let mut turned = 1;
        let (form, width, height) = if data.starts_with(&[0xff, 0xd8]) {
            let mut reader = JpegDecoder::new_with_options(ZCursor::new(data), options());
            reader.decode_headers().ok()?;
            turned = reader.exif().map_or(1, |exif| turn_of(exif));
            let (width, height) = reader.dimensions()?;
            (Form::Jpeg, width as u32, height as u32)
        } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            let mut reader = png::Decoder::new(Cursor::new(data));
            let info = reader.read_header_info().ok()?;
            (Form::Png, info.width, info.height)
        } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
            let look = webp::BitstreamFeatures::new(data)?;
            turned = chunk(data, b"EXIF").map_or(1, |exif| turn_of(exif.strip_prefix(b"Exif\0\0").unwrap_or(exif)));
            (Form::WebP, look.width(), look.height())
        } else if data.starts_with(b"GIF8") {
            let size = |at: usize| data.get(at..at + 2).map(|size| u16::from_le_bytes([size[0], size[1]]) as u32);
            (Form::Gif, size(6)?, size(8)?)
        } else if data.starts_with(&[0, 0, 1, 0]) {
            let list = ico::IconDir::read(Cursor::new(data)).ok()?;
            let entry = list.entries().iter().max_by_key(|entry| (entry.width(), entry.bits_per_pixel()))?;
            (Form::Icon, entry.width(), entry.height())
        } else {
            let tree = drawing(data)?;
            let size = tree.size();
            (Form::Drawing(Box::new(tree)), size.width().ceil() as u32, size.height().ceil() as u32)
        };
        let fits = width > 0 && height > 0 && width <= LONGEST && height <= LONGEST && width as u64 * height as u64 <= MOST_PIXELS;
        fits.then_some(Source { data, form, width, height, turned })
    }

    /// Upright, in its own pixels.
    pub fn size(&self) -> (f64, f64) {
        let (width, height) = match &self.form {
            Form::Drawing(tree) => (tree.size().width() as f64, tree.size().height() as f64),
            _ => (self.width as f64, self.height as f64),
        };
        if self.turned > 4 { (height, width) } else { (width, height) }
    }

    /// It is as sharp in any size.
    pub fn is_drawing(&self) -> bool { matches!(self.form, Form::Drawing(_)) }

    /// All of it, upright and no smaller than this part of its size. It can be larger than that, and a broken one can have an end in grey.
    pub fn decode(&self, least: f64) -> Option<Pixels> {
        let pixels = match &self.form {
            Form::Jpeg => jpeg(self.data, least),
            Form::Png => png(self.data),
            Form::WebP => webp(self.data, self.width, self.height),
            Form::Gif => gif(self.data, self.width, self.height),
            Form::Icon => icon(self.data),
            Form::Drawing(tree) => {
                let (wide, high) = self.size();
                let (width, height) = ((wide * least).round().max(1.0), (high * least).round().max(1.0));
                let bytes = draw(tree, width as u32, height as u32)?;
                Some(Pixels { width: width as u32, height: height as u32, bytes, kind: Kind::Rgba, change: None })
            }
        }?;
        Some(if self.turned > 1 { turn(&pixels, self.turned) } else { pixels })
    }
}

impl Source<'_> {
    /// A drawing in exactly this size. `None` for what isn't one.
    pub fn drawn(&self, width: u32, height: u32) -> Option<Vec<u8>> { if let Form::Drawing(tree) = &self.form { draw(tree, width, height) } else { None } }
}

fn options() -> DecoderOptions { DecoderOptions::new_fast().set_max_width(LONGEST as usize).set_max_height(LONGEST as usize) }

fn jpeg(data: &[u8], least: f64) -> Option<Pixels> {
    // Only the powers of two: measured, three eighths takes as long as a half and looks worse.
    let scale = [(JpegScale::Eighth, 0.125), (JpegScale::Quarter, 0.25), (JpegScale::Half, 0.5)]
        .into_iter().find(|(_, part)| *part >= least).map(|(scale, _)| scale);
    let open = |scale: Option<JpegScale>, colours: ColorSpace| {
        let mut reader = JpegDecoder::new_with_options(ZCursor::new(data), options().jpeg_set_scale(scale).jpeg_set_out_colorspace(colours));
        reader.decode_headers().ok().map(|()| reader)
    };
    let mut reader = open(scale, ColorSpace::RGB)?;
    let has_inks = matches!(reader.input_colorspace(), Some(ColorSpace::CMYK | ColorSpace::YCCK));
    if has_inks { reader = open(None, ColorSpace::CMYK)? }
    let kind = if has_inks { Kind::Cmyk } else { Kind::Rgb };
    let size = match reader.output_buffer_size() {
        Some(size) => size,
        // Its height comes at the end, so it can only be had whole.
        None => { reader = open(None, ColorSpace::RGB)?; reader.output_buffer_size()? }
    };
    let mut bytes = room(size);
    if reader.decode_into(&mut bytes).is_err() { SPARE.set(bytes); return None }
    let (width, height) = reader.output_dimensions()?;
    let (width, height) = (width as u32, height as u32);
    let change = reader.icc_profile().and_then(|profile| change(&profile, kind));
    bytes.truncate(width as usize * height as usize * if has_inks { 4 } else { 3 });
    let mut pixels = Pixels { width, height, bytes, kind, change };
    if has_inks {
        let way = pixels.change.take();
        crate::colours::light_of_inks(&mut pixels.bytes, way.as_deref());
        drop_opacity(&mut pixels);
    }
    Some(pixels)
}

fn png(data: &[u8]) -> Option<Pixels> {
    let mut reader = png::Decoder::new_with_limits(Cursor::new(data), png::Limits { bytes: MOST_PIXELS as usize * 4 });
    reader.set_transformations(png::Transformations::normalize_to_color8());
    reader.set_ignore_text_chunk(true);
    let mut reader = reader.read_info().ok()?;
    let mut bytes = room(reader.output_buffer_size()?);
    let Ok(info) = reader.next_frame(&mut bytes) else { SPARE.set(bytes); return None };
    bytes.truncate(info.buffer_size());
    let (pixels, has_opacity): (usize, _) = (info.width as usize * info.height as usize,
        matches!(info.color_type, png::ColorType::GrayscaleAlpha | png::ColorType::Rgba));
    let bytes = match info.color_type {
        png::ColorType::Rgb | png::ColorType::Rgba => bytes,
        // From one or two parts to three or four, without another block of memory.
        png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha => {
            let (from, to) = (bytes.len() / pixels, if has_opacity { 4 } else { 3 });
            bytes.resize(pixels * to, 0);
            for at in (0..pixels).rev() {
                let (grey, cover) = (bytes[at * from], bytes[at * from + from - 1]);
                bytes[at * to..at * to + 3].fill(grey);
                if has_opacity { bytes[at * to + 3] = cover }
            }
            bytes
        }
        png::ColorType::Indexed => return None,
    };
    let kind = if has_opacity { Kind::Rgba } else { Kind::Rgb };
    // One that says it is sRGB needs no profile.
    let profile = reader.info().icc_profile.as_deref().filter(|_| reader.info().srgb.is_none());
    Some(finished(info.width, info.height, bytes, kind, profile))
}

fn webp(data: &[u8], width: u32, height: u32) -> Option<Pixels> {
    let pixels = width as usize * height as usize;
    let (bytes, kind) = if let Some(picture) = webp::Decoder::new(data).decode() {
        let kind = if picture.is_alpha() { Kind::Rgba } else { Kind::Rgb };
        let mut bytes = room(picture.len());
        bytes.copy_from_slice(&picture);
        (bytes, kind)
    } else {
        // It moves, and its first picture is enough.
        let mut reader = image_webp::WebPDecoder::new(Cursor::new(data)).ok()?;
        reader.set_memory_limit(MOST_PIXELS as usize * 4);
        let kind = if reader.has_alpha() { Kind::Rgba } else { Kind::Rgb };
        let mut bytes = room(reader.output_buffer_size()?);
        let is_read = if reader.is_animated() { reader.read_frame(&mut bytes).is_ok() } else { reader.read_image(&mut bytes).is_ok() };
        if !is_read { return None }
        (bytes, kind)
    };
    if bytes.len() != pixels * if kind == Kind::Rgba { 4 } else { 3 } { return None }
    Some(finished(width, height, bytes, kind, chunk(data, b"ICCP")))
}

fn gif(data: &[u8], width: u32, height: u32) -> Option<Pixels> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    options.set_memory_limit(gif::MemoryLimit::Bytes(std::num::NonZeroU64::new(MOST_PIXELS * 4)?));
    let mut reader = options.read_info(Cursor::new(data)).ok()?;
    let frame = reader.read_next_frame().ok()??;
    let mut bytes = room(width as usize * height as usize * 4);
    bytes.fill(0);
    // It can be a part of the whole, and say that it lies outside.
    let (left, top, wide) = (frame.left as usize, frame.top as usize, frame.width as usize);
    let seen = wide.min((width as usize).saturating_sub(left));
    if wide > 0 && seen > 0 {
        for (from, to) in frame.buffer.chunks_exact(wide * 4).zip(bytes.chunks_exact_mut(width as usize * 4).skip(top)) {
            to[left * 4..(left + seen) * 4].copy_from_slice(&from[..seen * 4])
        }
    }
    Some(finished(width, height, bytes, Kind::Rgba, None))
}

fn icon(data: &[u8]) -> Option<Pixels> {
    let list = ico::IconDir::read(Cursor::new(data)).ok()?;
    let entry = list.entries().iter().max_by_key(|entry| (entry.width(), entry.bits_per_pixel()))?;
    // The list has small numbers, but a picture in it says its own size.
    if entry.is_png() { return png(entry.data()) }
    let picture = entry.decode().ok()?;
    Some(finished(picture.width(), picture.height(), picture.rgba_data().to_vec(), Kind::Rgba, None))
}

/// Opacity goes into the colours, so that the edges stay clean when the picture gets smaller.
fn finished(width: u32, height: u32, mut bytes: Vec<u8>, kind: Kind, profile: Option<&[u8]>) -> Pixels {
    let mut way = profile.and_then(|profile| change(profile, kind));
    if kind == Kind::Rgb { return Pixels { width, height, bytes, kind, change: way } }
    if bytes.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255) {
        let mut pixels = Pixels { width, height, bytes, kind: Kind::Rgba, change: way };
        drop_opacity(&mut pixels);
        return pixels;
    }
    if let Some(way) = way.take() { way.apply(&mut bytes) }
    if let Ok(mut picture) = fast_image_resize::images::Image::from_slice_u8(width, height, &mut bytes, fast_image_resize::PixelType::U8x4) {
        let _ = fast_image_resize::MulDiv::new().multiply_alpha_inplace(&mut picture);
    }
    Pixels { width, height, bytes, kind, change: None }
}

/// Where all of it is there.
fn drop_opacity(pixels: &mut Pixels) {
    let count = pixels.width as usize * pixels.height as usize;
    for at in 0..count { pixels.bytes.copy_within(at * 4..at * 4 + 3, at * 3) }
    pixels.bytes.truncate(count * 3);
    pixels.kind = Kind::Rgb;
}

// MARK: Drawings

/// An SVG. It gets nothing from this device or from elsewhere, only what it has in itself.
fn drawing(data: &[u8]) -> Option<usvg::Tree> {
    // Packed, it can be a thousand times as large as it came.
    let unpacked;
    let data = if data.starts_with(&[0x1f, 0x8b]) {
        unpacked = unpack(data)?;
        unpacked.as_slice()
    } else { data };
    let text = std::str::from_utf8(data).ok()?;
    let start = text.get(..text.floor_char_boundary(4096))?;
    if !start.contains("<svg") && !text.contains("<svg") || start.trim_start().get(..5).is_some_and(|start| start.eq_ignore_ascii_case("<html")) { return None }
    /// Made once, and read only when a drawing has words in it.
    static FONTS: OnceLock<usvg::FontdbResolver> = OnceLock::new();
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, data, _, _| {
                let inner = Source::open_flat(&data)?;
                if inner.width as u64 * inner.height as u64 > MOST_PIXELS / 4 { return None }
                match inner.form { Form::Jpeg => Some(usvg::ImageKind::JPEG(data)), Form::Png => Some(usvg::ImageKind::PNG(data)),
                    Form::Gif => Some(usvg::ImageKind::GIF(data)),
                                   Form::WebP => Some(usvg::ImageKind::WEBP(data)), _ => None }
            }),
            resolve_string: Box::new(|_, _, _| None),
        },
        font: FONTS.get_or_init(usvg::FontdbResolver::system),
    };
    let options = usvg::Options { max_depth: 200, ..Default::default() };
    usvg::Tree::from_str(text, &options, &resolvers).ok()
}

fn unpack(data: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    const MOST: u64 = 8 << 20;
    let mut text = Vec::new();
    flate2::read::GzDecoder::new(data).take(MOST + 1).read_to_end(&mut text).ok()?;
    (text.len() as u64 <= MOST).then_some(text)
}

impl<'a> Source<'a> {
    /// The same for a picture in a drawing, which is no drawing itself.
    fn open_flat(data: &'a [u8]) -> Option<Source<'a>> {
        let is_flat = data.starts_with(&[0xff, 0xd8]) || data.starts_with(b"\x89PNG") || data.starts_with(b"RIFF") || data.starts_with(b"GIF8");
        if is_flat { Source::open(data) } else { None }
    }
}

fn draw(tree: &usvg::Tree, width: u32, height: u32) -> Option<Vec<u8>> {
    if width > LONGEST || height > LONGEST || width as u64 * height as u64 > MOST_PIXELS { return None }
    let mut bytes = vec![0; width as usize * height as usize * 4];
    let way = tiny_skia::Transform::from_scale(width as f32 / tree.size().width(), height as f32 / tree.size().height());
    resvg::render(tree, way, &mut tiny_skia::PixmapMut::from_bytes(&mut bytes, width, height)?);
    Some(bytes)
}

// MARK: What else a file says

/// A part of a WebP file, by its name.
fn chunk<'a>(data: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    let mut rest = data.get(12..)?;
    while let (Some(found), Some(size)) = (rest.get(..4), rest.get(4..8)) {
        let size = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize;
        if found == name { return rest.get(8..8usize.checked_add(size)?) }
        rest = rest.get(8usize.checked_add(size)?.checked_add(size & 1)?..)?;
    }
    None
}

/// How the camera was held, from the first list of its notes.
fn turn_of(notes: &[u8]) -> u8 {
    let find = || {
        let is_small_first = match notes.get(..4)? { b"II*\0" => true, b"MM\0*" => false, _ => return None };
        let short = |at: usize| notes.get(at..at.checked_add(2)?).map(|part| { let part = [part[0], part[1]];
            if is_small_first { u16::from_le_bytes(part) } else { u16::from_be_bytes(part) } });
        let long = |at: usize| { let (one, two) = (short(at)? as usize, short(at + 2)? as usize);
            Some(if is_small_first { two << 16 | one } else { one << 16 | two }) };
        let list = long(4)?;
        (0..short(list)? as usize).find_map(|number| {
            let entry = list + 2 + number * 12;
            if short(entry)? == 0x0112 { short(entry + 8) } else { None }
        })
    };
    find().filter(|turn| (1..=8).contains(turn)).unwrap_or(1) as u8
}

fn turn(pixels: &Pixels, way: u8) -> Pixels {
    let parts = if pixels.kind == Kind::Rgb { 3 } else { 4 };
    let (wide, high) = (pixels.width as usize, pixels.height as usize);
    let (width, height) = if way > 4 { (high, wide) } else { (wide, high) };
    let mut bytes = vec![0; pixels.bytes.len()];
    for (y, line) in bytes.chunks_exact_mut(width * parts).enumerate() {
        for (x, pixel) in line.chunks_exact_mut(parts).enumerate() {
            let (from_x, from_y) = match way {
                2 => (wide - 1 - x, y),
                3 => (wide - 1 - x, high - 1 - y),
                4 => (x, high - 1 - y),
                5 => (y, x),
                6 => (y, high - 1 - x),
                7 => (wide - 1 - y, high - 1 - x),
                8 => (wide - 1 - y, x),
                _ => (x, y),
            };
            let at = (from_y * wide + from_x) * parts;
            pixel.copy_from_slice(&pixels.bytes[at..at + parts]);
        }
    }
    Pixels { width: width as u32, height: height as u32, bytes, kind: pixels.kind, change: pixels.change.clone() }
}
