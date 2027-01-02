//! What the graphics card makes of a film, beside what the same sums in plain Rust do. Needs Direct3D 11: under Wine with DXVK on Mesa, see `docs/engine.md`.

use std::sync::Arc;

use pplay_d3d::Graphics;
use pplay_reel::dolby::{Dolby, DolbyColour, DolbyLight, LMS_TO_RGB, Mapping};
use pplay_reel::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::card::Image;
use crate::light::pq;
use crate::place::{Grid, Part, Place, Turn, Way};
use crate::sizing::{self, Line, curved};
use crate::tests::{ORDINARY, bare, bright, hdr10};
use crate::work::{Ask, Work, codes, way};
use crate::*;

pub type Dots = Vec<[f32; 4]>;

/// A picture in memory, of these numbers for each dot and part: light, blue, red.
pub fn film(layout: Layout, size: (u32, u32), colour: Colour, dot: impl Fn(usize, u32, u32) -> f32) -> Frame {
    let largest = ((1u32 << layout.bits) - 1) as f32;
    let up = if layout.is_low || layout.bits <= 8 { 0 } else { 16 - layout.bits };
    let size_of = if layout.bits <= 8 { 1 } else { 2 };
    let mut memory: Vec<Vec<u8>> = Vec::new();
    let mut shapes = Vec::new();
    let small = (size.0.div_ceil(1 << layout.smaller.0), size.1.div_ceil(1 << layout.smaller.1));
    let parts: &[&[usize]] = if layout.is_grey { &[&[0]] } else if layout.is_paired { &[&[0], &[1, 2]] } else { &[&[0], &[1], &[2]] };
    for (number, parts) in parts.iter().enumerate() {
        let (wide, high) = if number == 0 { size } else { small };
        // Rows lie further apart than they are long, as decoders have it.
        let stride = (wide as usize * size_of * parts.len()).next_multiple_of(64) + 64;
        let mut bytes = vec![0xaa; stride * high as usize];
        for y in 0..high { for x in 0..wide { for (k, part) in parts.iter().enumerate() {
            let v = (dot(*part, x, y).clamp(0.0, largest).round() as u32) << up;
            let at = y as usize * stride + (x as usize * parts.len() + k) * size_of;
            if size_of == 1 { bytes[at] = v as u8 } else { bytes[at..at + 2].copy_from_slice(&(v as u16).to_le_bytes()) }
        } } }
        shapes.push((stride as isize, wide, high));
        memory.push(bytes);
    }
    let planes = memory.iter().zip(shapes).map(|(bytes, (stride, width, height))| Plane { bytes: bytes.as_ptr(), stride, width, height }).collect();
    Frame { pixels: Pixels::Memory(Planes { layout, planes, keeps: Box::new(memory) }), size, ..bare(colour) }
}

pub struct Card { pub graphics: Graphics, pub painter: Painter }
impl Card {
    pub fn new() -> Card { let graphics = Graphics::any().expect("a graphics card"); Card { painter: Painter::new(&graphics).expect("a painter"), graphics } }
    pub fn show(&mut self, frame: &Arc<Frame>, size: (u32, u32), screen: Screen, format: DXGI_FORMAT, film: Placing) -> Dots {
        let image = Image::new(self.graphics.device(), size, format, false, 1).expect("a target");
        self.painter.draw(frame, &Target { view: &image.target, size, film, screen, words: None, fade: 1.0 }).expect("drawn");
        read(&self.graphics, &image)
    }
}
fn half(v: u16) -> f32 {
    let (sign, exponent, rest) = (if v >> 15 == 1 { -1.0 } else { 1.0 }, i32::from(v >> 10 & 31), f32::from(v & 1023));
    sign * if exponent == 0 { rest / 1024.0 * 2f32.powi(-14) } else { (1.0 + rest / 1024.0) * 2f32.powi(exponent - 15) }
}
pub fn read(graphics: &Graphics, image: &Image) -> Dots {
    let _lock = graphics.lock();
    let context = graphics.context();
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    let mut copy = None;
    // SAFETY: the copy is as large as the original, and each of its rows is as long as it says.
    unsafe {
        image.texture.GetDesc(&mut desc);
        (desc.Usage, desc.BindFlags, desc.CPUAccessFlags, desc.MiscFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0);
        graphics.device().CreateTexture2D(&desc, None, Some(&mut copy)).unwrap();
        let copy: ID3D11Texture2D = copy.unwrap();
        context.CopyResource(&copy, &image.texture);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).unwrap();
        let mut dots = Vec::with_capacity((desc.Width * desc.Height) as usize);
        let wide = crate::card::bytes(desc.Format) as usize;
        for y in 0..desc.Height as usize { for x in 0..desc.Width as usize {
            let at = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize + x * wide);
            let short = |i: usize| (at as *const u16).add(i).read_unaligned();
            dots.push(match desc.Format {
                DXGI_FORMAT_R10G10B10A2_UNORM => { let v = (at as *const u32).read_unaligned(); [v & 1023, v >> 10 & 1023, v >> 20 & 1023, 1023].map(|v| v as f32 / 1023.0) }
                DXGI_FORMAT_R16G16B16A16_FLOAT => [0, 1, 2, 3].map(|i| half(short(i))),
                DXGI_FORMAT_R16G16B16A16_UNORM => [0, 1, 2, 3].map(|i| f32::from(short(i)) / 65535.0),
                DXGI_FORMAT_B8G8R8A8_UNORM => [2, 1, 0, 3].map(|i| f32::from(*at.add(i)) / 255.0),
                DXGI_FORMAT_R16_UNORM => [f32::from(short(0)) / 65535.0, 0.0, 0.0, 1.0],
                DXGI_FORMAT_R16G16_UNORM => [f32::from(short(0)) / 65535.0, f32::from(short(1)) / 65535.0, 0.0, 1.0],
                DXGI_FORMAT_R16G16_FLOAT => [half(short(0)), half(short(1)), 0.0, 1.0],
                DXGI_FORMAT_R16_FLOAT => [half(short(0)), 0.0, 0.0, 1.0],
                _ => panic!("no such format"),
            })
        } }
        context.Unmap(&copy, 0);
        dots
    }
}

/// The same picture in plain Rust, by the long way: no tables, no passes.
pub fn twin(frame: &Frame, look: &Look, size: (u32, u32), screen: Screen, film: Placing) -> Dots {
    let Pixels::Memory(planes) = &frame.pixels else { panic!("only from memory") };
    let layout = planes.layout;
    // SAFETY: the frame keeps its planes.
    let raw = |plane: usize, x: i32, y: i32, k: usize, parts: usize| unsafe {
        let p = &planes.planes[plane];
        let (x, y) = (x.clamp(0, p.width as i32 - 1) as isize, y.clamp(0, p.height as i32 - 1) as isize);
        let row = p.bytes.offset(y * p.stride);
        if layout.bits <= 8 { f32::from(*row.offset(x * parts as isize + k as isize)) / 255.0 } else { f32::from((row as *const u16).offset(x * parts as isize + k as isize).read_unaligned()) / 65535.0 }
    };
    let code = codes(layout, &frame.colour, frame.dolby.is_some());
    let work = Work::new(Ask { frame, look, screen: &screen, is_undone: false }, code);
    let turn = Turn { turns: frame.turns, is_mirrored: frame.is_mirrored };
    let place = Place::new([0, 0, frame.size.0, frame.size.1], film.of(frame.size, frame.dot, turn), size, turn).unwrap();
    let grids = Grid::of_colour(layout, frame.colour.place);
    let (x, y, tx, ty) = (place.across, place.down, place.across.on(grids[0]), place.down.on(grids[1]));
    let is_rgb = frame.colour.matrix == Matrix::Rgb;
    let is_lit = !is_rgb && (x.step > 1.0 || y.step > 1.0);
    let is_hdr = work.has(way::PQ | way::HLG);
    let is_sig = !is_rgb && !is_hdr && x.step <= 0.8 + 1e-9 && y.step <= 0.8 + 1e-9;
    let light_way = if is_lit { sizing::Way::Lit } else { sizing::Way::Whole };
    let line = |way: &Way, how| { let mut line = Line::default(); line.set(way.length as usize, way.count as usize, way.step, way.begin, how); line };
    let (across, down) = (line(&x, light_way), line(&y, light_way));
    let is_hlg = frame.colour.transfer == Transfer::Hlg;
    let lit = |v: f32| {
        let v = v * code[0] + code[1];
        if is_sig {
            if !(0.0..=1.0).contains(&v) { v } else { 0.75 - (1.0 / (v * v * 0.82790631 + 0.0075772347) - 1.0).ln() / 6.5 }
        } else if !is_lit {
            v
        } else if is_hdr {
            crate::work::light_of(v, is_hlg)
        } else {
            let a = v.abs();
            if a > 0.0 { v.signum() * a.max(1e-7).powf(2.2) } else { 0.0 }
        }
    };
    let back = |v: f32| if is_sig {
        if !(0.0..=1.0).contains(&v) { v } else { ((1.0 / (1.0 + (6.5 * (0.75 - v)).exp()) - 0.0075772347) / 0.82790631).max(0.0).sqrt() }
    } else if !is_lit {
        v
    } else if !is_hdr {
        let a = v.abs();
        if a > 0.0 { v.signum() * a.max(1e-7).powf(1.0 / 2.2) } else { 0.0 }
    } else if is_hlg {
        let v = v.max(0.0).powf(1.0 / 1.2);
        if v <= 1.0 / 12.0 { (3.0 * v).sqrt() } else { 0.17883277 * (12.0 * v - 0.28466892).ln() + 0.55991073 }
    } else {
        crate::twin::stored(v)
    };
    let sized: Vec<Vec<f32>> = (0..y.length).map(|row| (0..x.count as usize).map(|at| across.of(at, |i| lit(raw(0, (i + x.from as usize) as i32, (row + y.from) as i32, 0, 1)))).collect()).collect();
    let tint = |x: i32, y: i32| -> [f32; 2] { if layout.is_grey { [0.0; 2] } else if layout.is_paired { [raw(1, x, y, 0, 2), raw(1, x, y, 1, 2)] } else { [raw(1, x, y, 0, 1), raw(2, x, y, 0, 1)] } };
    let sizes_tint = !layout.is_grey && !(tx.is_same() && ty.is_same()) && (!(x.is_same() && y.is_same()) || layout.smaller == (0, 0));
    let tint_way = if is_rgb { sizing::Way::Whole } else { sizing::Way::Colour };
    let (tint_across, tint_down) = (line(&tx, tint_way), line(&ty, tint_way));
    let tints: Vec<Vec<[f32; 2]>> = if !sizes_tint || layout.is_grey { Vec::new() } else {
        (0..ty.length).map(|row| (0..tx.count as usize).map(|at| [0, 1].map(|k| tint_across.of(at, |i| tint((i + tx.from as usize) as i32, (row + ty.from) as i32)[k]))).collect()).collect()
    };
    let mut dots = vec![[0.0, 0.0, 0.0, 1.0]; (size.0 * size.1) as usize];
    for py in 0..place.seen[3] { for px in 0..place.seen[2] {
        let (qx, qy) = (px as f32, py as f32);
        let at = ((place.turn[0] * qx + place.turn[1] * qy + place.shift[0]).round() as usize, (place.turn[2] * qx + place.turn[3] * qy + place.shift[1]).round() as usize);
        let light = back(down.of(at.1, |i| sized[i][at.0]));
        let c = if layout.is_grey { [0.0; 2] } else if sizes_tint { [0, 1].map(|k| tint_down.of(at.1, |i| tints[i][at.0][k])) } else {
            curved(&|x, y| tint(x + tx.from as i32, y + ty.from as i32), (tx.begin + at.0 as f64 * tx.step) as f32, (ty.begin + at.1 as f64 * ty.step) as f32)
        };
        let mut ycc = [light, c[0] * code[2] + code[3], c[1] * code[2] + code[3]];
        if let Some(dolby) = &frame.dolby { ycc = dolby.mapping.bend(ycc) }
        let seen = work.shown(ycc, ycc, 0.0, match &look.lift { Lift::Release(recipe) => Some(recipe), _ => None });
        dots[((py + place.seen[1]) * size.0 + px + place.seen[0]) as usize] = [seen[0], seen[1], seen[2], 1.0];
    } }
    dots
}
/// The most that any number differs, and the mean.
pub fn apart(a: &Dots, b: &Dots) -> (f32, f32) {
    assert_eq!(a.len(), b.len());
    // Of a strong colour, a part that is nearly black counts less.
    let all = a.iter().zip(b).flat_map(|(a, b)| (0..3).map(move |k| (a[k] - b[k]).abs() * if b[k] < 0.15 && b[0].max(b[1]).max(b[2]) > b[k] * 1.5 || b[0].max(b[1]).max(b[2]) > b[k] * 3.0 { 0.2 } else { 1.0 }));
    (all.clone().fold(0.0, f32::max), all.sum::<f32>() / (a.len() * 3) as f32)
}
pub fn save(name: &str, dots: &Dots, size: (u32, u32)) {
    let Ok(folder) = std::env::var("PPLAY_PICTURES") else { return };
    let mut bytes = format!("P6 {} {} 255\n", size.0, size.1).into_bytes();
    for dot in dots { bytes.extend(dot[..3].iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)) }
    let _ = std::fs::write(format!("{folder}/{name}.ppm"), bytes);
}

pub fn layout(bits: u8, is_low: bool, smaller: (u8, u8), is_paired: bool) -> Layout { Layout { bits, is_low, smaller, is_paired, is_grey: false } }
/// Soft shapes with some edges, in numbers that films have.
fn shapes(bits: u8, size: (u32, u32), smaller: (u8, u8), is_dolby: bool) -> impl Fn(usize, u32, u32) -> f32 {
    move |part, x, y| {
        let up = (1u32 << (bits - 8)) as f32;
        let by = if part == 0 { (1.0, 1.0) } else { ((1 << smaller.0) as f32, (1 << smaller.1) as f32) };
        let (u, v) = (x as f32 * by.0 / size.0 as f32, y as f32 * by.1 / size.1 as f32);
        let edge = if (u * 5.0).fract() > 0.7 && (v * 3.0).fract() > 0.5 { 0.25 } else { 0.0 };
        match part {
            0 => (16.0 + 219.0 * (u * 0.65 + edge + 0.05 * (v * 20.0).sin().abs())) * up,
            part => (128.0 + if is_dolby { 14.0 } else { 40.0 } * if part == 1 { (v * 5.0).sin() } else { (u * 4.0).cos() * 0.8 }) * up,
        }
    }
}
fn check(card: &mut Card, name: &str, frame: Frame, look: &Look, size: (u32, u32), screen: Screen, film: Placing, most: (f32, f32)) {
    // Mesa mixes dots of eight bits with eight bits.
    let most = if matches!(&frame.pixels, Pixels::Memory(planes) if planes.layout.bits == 8) { (most.0.max(6.0), most.1.max(1.7)) } else { most };
    let frame = Arc::new(frame);
    card.painter.set(look);
    let format = if screen.is_hdr { DXGI_FORMAT_R10G10B10A2_UNORM } else { DXGI_FORMAT_R16G16B16A16_UNORM };
    let (ours, right) = (card.show(&frame, size, screen, format, film), twin(&frame, look, size, screen, film));
    let apart = apart(&ours, &right);
    println!("{name}: {:.2} at most, {:.2} in the mean, of 1023", apart.0 * 1023.0, apart.1 * 1023.0);
    save(name, &ours, size);
    save(&format!("{name}-twin"), &right, size);
    if apart.0 * 1023.0 >= most.0 {
        let worst = (0..ours.len()).max_by(|a, b| { let far = |at: usize| self::apart(&vec![ours[at]], &vec![right[at]]).0; far(*a).total_cmp(&far(*b)) }).unwrap();
        println!("worst at {} {}: {:?} for {:?}", worst % size.0 as usize, worst / size.0 as usize, ours[worst], right[worst]);
    }
    if apart.0 * 1023.0 >= most.0 || apart.1 * 1023.0 >= most.1 { println!("WRONG {name}"); WRONG.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }
}
/// How many were too far apart. Looked at in the end, so that all of them are told.
static WRONG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn all_right() { assert_eq!(WRONG.swap(0, std::sync::atomic::Ordering::Relaxed), 0) }
const SIZE: (u32, u32) = (192, 108);

#[test]
fn every_way_a_film_is_stored() {
    let mut card = Card::new();
    for bits in [8, 10, 12, 16] { for smaller in [(1, 1), (1, 0), (0, 0)] { for is_low in [false, true] { for is_paired in [false, true] {
        let frame = film(layout(bits, is_low, smaller, is_paired), SIZE, Colour::default(), shapes(bits, SIZE, smaller, false));
        check(&mut card, &format!("stored-{bits}-{}{}-{is_low}-{is_paired}", smaller.0, smaller.1), frame, &Look::default(), SIZE, ORDINARY, Placing::whole(SIZE), (2.0, 0.3));
    } } } }
    for matrix in [Matrix::Bt601, Matrix::YCgCo, Matrix::Bt2020Constant] { for place in [ChromaPlace::Centre, ChromaPlace::TopLeft, ChromaPlace::Bottom] {
        let frame = film(layout(10, false, (1, 1), true), SIZE, Colour { matrix, place, ..Colour::default() }, shapes(10, SIZE, (1, 1), false));
        check(&mut card, &format!("matrix-{matrix:?}-{place:?}"), frame, &Look::default(), SIZE, ORDINARY, Placing::whole(SIZE), (if matrix == Matrix::Bt2020Constant { 6.0 } else { 2.0 }, 0.3));
    } }
    let frame = film(layout(8, false, (0, 0), false), SIZE, Colour { matrix: Matrix::Rgb, is_full: true, ..Colour::default() }, |part, x, y| match part { 0 => x as f32, 1 => y as f32 * 2.0, _ => 200.0 });
    check(&mut card, "rgb", frame, &Look::default(), (300, 169), ORDINARY, Placing::whole((300, 169)), (2.0, 0.3));
    let mut grey = layout(8, false, (0, 0), false);
    grey.is_grey = true;
    check(&mut card, "grey", film(grey, SIZE, Colour::default(), shapes(8, SIZE, (0, 0), false)), &Look::default(), (300, 169), ORDINARY, Placing::whole((300, 169)), (2.0, 0.3));
    all_right();
}

#[test]
fn larger_and_smaller_and_turned() {
    let mut card = Card::new();
    for (name, size) in [("larger", (384, 216)), ("much-larger", (500, 282)), ("smaller", (96, 54)), ("a-bit-smaller", (150, 84)), ("tiny", (40, 22)), ("bars", (200, 200))] {
        for colour in [Colour::default(), hdr10(), Colour { transfer: Transfer::Hlg, ..hdr10() }] {
            let frame = film(layout(10, false, (1, 1), true), SIZE, colour, shapes(10, SIZE, (1, 1), false));
            let screen = if colour.transfer.is_hdr() { bright(1200.0) } else { ORDINARY };
            check(&mut card, &format!("{name}-{:?}", colour.transfer), frame, &Look::default(), size, screen, Placing::whole(size), (if colour.transfer.is_hdr() { 9.0 } else { 3.0 }, 0.6));
        }
    }
    for turns in 0..4 { for is_mirrored in [false, true] {
        let mut frame = film(layout(8, false, (1, 1), true), SIZE, Colour::default(), shapes(8, SIZE, (1, 1), false));
        (frame.turns, frame.is_mirrored) = (turns, is_mirrored);
        check(&mut card, &format!("turned-{turns}-{is_mirrored}"), frame, &Look::default(), (240, 200), ORDINARY, Placing::whole((240, 200)), (3.0, 0.6));
    } }
    let close = Placing { zoom: 2.7, moved: (31.0, -12.0), ..Placing::whole((240, 160)) };
    check(&mut card, "close", film(layout(8, false, (1, 1), true), SIZE, Colour::default(), shapes(8, SIZE, (1, 1), false)), &Look::default(), (240, 160), ORDINARY, close, (3.0, 0.6));
    let aside = Placing { area: Part::new(20.0, 30.0, 100.0, 90.0), fills: true, ..close };
    check(&mut card, "aside", film(layout(8, false, (1, 1), true), SIZE, Colour::default(), shapes(8, SIZE, (1, 1), false)), &Look::default(), (240, 160), ORDINARY, aside, (3.0, 0.6));
    all_right();
}

/// As profile 5 has it, without any curves.
pub fn dolby(mapping: Mapping) -> Dolby {
    let to_lms = [[1.0, 0.097_568_8, 0.205_226], [1.0, -0.113_876, 0.133_217], [1.0, 0.032_615_1, -0.676_887]];
    Dolby { profile: 5, compatibility: 0, mapping: Arc::new(mapping), colour: DolbyColour { to_lms, offset: [0.0, 0.5, 0.5], to_rgb: LMS_TO_RGB.map(|row| row.map(|v| v as f32)), is_full: true }, light: DolbyLight::default() }
}
pub fn straight() -> Mapping {
    let curve = || pplay_reel::dolby::Curve { places: vec![0.0, 1.0], pieces: vec![pplay_reel::dolby::Piece::Plain([0.0, 1.0, 0.0])] };
    Mapping { base_bits: 10, layer_bits: 10, whole_bits: 12, curves: [curve(), curve(), curve()], layer: None }
}

#[test]
fn hdr_and_looks_through_the_table() {
    let mut card = Card::new();
    let size = (192, 108);
    let hdr = |most: f32| { let mut frame = film(layout(10, false, (1, 1), true), SIZE, hdr10(), shapes(10, SIZE, (1, 1), true)); frame.light.content_most = most; frame };
    // At the very edge of what an ordinary screen has, the table's steps show a little in the weakest of the three colours.
    check(&mut card, "hdr10-sdr", hdr(1000.0), &Look::default(), size, ORDINARY, Placing::whole(size), (40.0, 1.0));
    for (name, frame, screen) in [("hdr10-400", hdr(4000.0), bright(400.0)), ("hdr10-800", hdr(1000.0), bright(800.0))] { check(&mut card, name, frame, &Look::default(), size, screen, Placing::whole(size), (8.0, 1.0)) }
    let vivid = Look { colours: Colours { saturation: 0.2, contrast: 0.1, warmth: 0.2, ..Colours::default() }, ..Look::default() };
    check(&mut card, "hdr10-colours", hdr(1000.0), &vivid, size, bright(1000.0), Placing::whole(size), (8.0, 1.0));
    let mut hlg = hdr(0.0);
    hlg.colour.transfer = Transfer::Hlg;
    check(&mut card, "hlg-hdr", hlg, &Look::default(), size, bright(1000.0), Placing::whole(size), (8.0, 1.0));
    for (name, screen) in [("dolby-sdr", ORDINARY), ("dolby-600", bright(600.0)), ("dolby-4000", bright(4000.0))] {
        let mut frame = hdr(0.0);
        let mut said = dolby(straight());
        (said.light.most, said.light.average) = (pq(1000.0) as f32, pq(30.0) as f32);
        frame.dolby = Some(Arc::new(said));
        check(&mut card, name, frame, &Look::default(), size, screen, Placing::whole(size), (8.0, 1.0));
    }
    let ordinary = || film(layout(8, false, (1, 1), true), SIZE, Colour::default(), shapes(8, SIZE, (1, 1), false));
    for room in [Room::Bright, Room::Dark] { check(&mut card, &format!("room-{room:?}"), ordinary(), &Look { room, ..Look::default() }, size, ORDINARY, Placing::whole(size), (8.0, 1.0)) }
    check(&mut card, "ordinary-on-hdr", ordinary(), &Look::default(), size, bright(1000.0), Placing::whole(size), (8.0, 1.0));
    for recipe in [Recipe::ANIME, Recipe::OTHERS] { check(&mut card, &format!("release-{}", recipe.gamma), ordinary(), &Look { lift: Lift::Release(recipe), is_drawn: true, ..Look::default() }, size, bright(1000.0), Placing::whole(size), (8.0, 1.0)) }
    all_right();
}

/// Everything that a pass needs besides itself.
pub struct Bench { pub graphics: Graphics, pub ways: crate::card::Ways, pub pool: crate::card::Pool, pub loader: crate::film::Loader }
impl Bench {
    pub fn new() -> Bench {
        let graphics = Graphics::any().expect("a graphics card");
        let device = graphics.device();
        let paired = crate::card::pixel(device, crate::painter::code!("paired")).unwrap();
        Bench { ways: crate::card::Ways::new(device).unwrap(), pool: Default::default(), loader: crate::film::Loader { uploads: Default::default(), views: Default::default(), paired }, graphics }
    }
}

#[test]
fn both_layers_of_dolby_vision() {
    use pplay_reel::dolby::{Added, Curve, Piece, layers::Tables};
    let mut bench = Bench::new();
    let graphics = bench.graphics.clone();
    let mut layers = crate::whole::Layers::new(graphics.device()).unwrap();
    let light = Curve { places: vec![0.0, 0.3, 1.0], pieces: vec![Piece::Plain([0.002, 0.95, 0.1]), Piece::Plain([0.01, 0.97, 0.0])] };
    let mixed = Curve { places: vec![0.0, 1.0], pieces: vec![Piece::Mixed { order: 3, constant: 0.02, factors: [[0.01, 0.9, 0.02, 0.01, 0.02, 0.01, 0.0], [0.01, 0.03, 0.01, 0.0, 0.01, 0.0, 0.0], [0.0, 0.01, 0.0, 0.0, 0.0, 0.0, 0.01]] }] };
    let plain = Curve { places: vec![0.05, 0.95], pieces: vec![Piece::Plain([0.01, 0.98, 0.0])] };
    let added = Added { offset: 0.5, most: 0.1, slope: 0.0003, threshold: 0.0, from: 0.0, to: 1.0 };
    let mapping = Mapping { base_bits: 10, layer_bits: 10, whole_bits: 12, curves: [light, mixed, plain], layer: Some([added; 3]) };
    let size = (64u32, 48u32);
    let first_of = |part: usize, x: i32, y: i32| match part { 0 => (100 + x * 11 + y * 3) % 900, 1 => 300 + (x * 7 + y * 5) % 400, _ => 250 + (x * 3 + y * 11) % 500 };
    let second_of = |part: usize, x: i32, y: i32| 380 + (x * 37 + y * 53 + part as i32 * 29) % 260;
    let layout = layout(10, false, (1, 1), true);
    let mut frame = film(layout, size, hdr10(), |part, x, y| first_of(part, x as i32, y as i32) as f32);
    frame.dolby = Some(Arc::new(dolby(mapping.clone())));
    let (frame, second) = (Arc::new(frame), Arc::new(film(layout, (32, 24), hdr10(), |part, x, y| second_of(part, x as i32, y as i32) as f32)));
    let lock = graphics.lock();
    let context = graphics.context();
    bench.ways.begin(context);
    let (a, b) = (bench.loader.load(&graphics, context, &bench.ways, &mut bench.pool, &frame).unwrap(), bench.loader.load(&graphics, context, &bench.ways, &mut bench.pool, &second).unwrap());
    let both = layers.add(graphics.device(), context, &bench.ways, &mut bench.pool, frame.dolby.as_ref().unwrap(), &a, &b).unwrap().expect("both");
    drop(lock);
    let (light, tint) = (read(&graphics, &both.keeps[0]), read(&graphics, &both.keeps[1]));
    let code = |v: f32| (v * 65535.0 / 16.0).round() as i32;
    let tables = Tables::new(&mapping, false).unwrap();
    let within = |x: i32, most: i32| x.clamp(0, most);
    for y in 0..size.1 as i32 { for x in 0..size.0 as i32 {
        // As `light_at` has it, but for the last step to ten bits.
        let (near, row) = (x >> 1, y >> 1);
        let (beside, over) = (within(near + if x & 1 == 1 { 1 } else { -1 }, 31), within(row + if y & 1 == 1 { 1 } else { -1 }, 23));
        let more = (9 * second_of(0, near, row) + 3 * second_of(0, beside, row) + 3 * second_of(0, near, over) + second_of(0, beside, over) + 8) >> 4;
        assert_eq!(code(light[(y * 64 + x) as usize][0]), tables.light(first_of(0, x, y), more), "{x} {y}");
    } }
    let mut off = 0;
    for y in 0..24 { for x in 0..32 {
        let right = tables.colour_at(|x, y| first_of(0, x, y), |x, y| [first_of(1, x, y), first_of(2, x, y)], |x, y| [second_of(1, x, y), second_of(2, x, y)], (x, y), (32, 24));
        let ours = tint[(y * 32 + x) as usize];
        for k in 0..2 {
            // `colour_at` ends with ten bits and a pattern; this has all twelve.
            let (ours, step) = (code(ours[k]), match ((x + 1) & 1, (y + k as i32) & 1) { (1, 1) => 1, (1, _) => 2, (_, 1) => 3, _ => 0 });
            if ((ours + step) >> 2).clamp(64, 960) != right[k] { off += 1 }
        }
    } }
    // The sums of a curve that needs all three are done with half as many digits here and there.
    assert!(off <= 4, "{off} of 1536");
}

#[test]
fn combed_pictures_become_whole() {
    let mut card = Card::new();
    let size = (320, 240);
    // Something that moves sideways between both halves, over ground that doesn't.
    let scene = |x: i32, y: i32| if (x - 120).pow(2) + (y - 120).pow(2) < 50 * 50 { 200.0 } else { 60.0 + ((x / 16 + y / 16) % 2) as f32 * 30.0 };
    let picture = |shift: i32, fields| { let mut frame = film(layout(8, false, (1, 1), true), size, Colour::default(), |part, x, y| if part > 0 { 128.0 } else if y % 2 == 1 { let (x, y) = (x as i32, y as i32); if (x - 120 - shift).pow(2) + (y - 120).pow(2) < 2500 { 200.0 } else { 60.0 + ((x / 16 + y / 16) % 2) as f32 * 30.0 } } else { scene(x as i32, y as i32) }); frame.fields = fields; Arc::new(frame) };
    let show = |card: &mut Card, frame: &Arc<Frame>, name: &str| { let dots = card.show(frame, size, ORDINARY, DXGI_FORMAT_R16G16B16A16_UNORM, Placing::whole(size)); save(name, &dots, size); dots };
    let right = show(&mut card, &picture(0, Fields::None), "combs-right");
    let combed = show(&mut card, &picture(24, Fields::None), "combs-combed");
    let whole = show(&mut card, &picture(24, Fields::TopFirst), "combs-whole");
    let same = show(&mut card, &picture(0, Fields::TopFirst), "combs-same");
    assert_eq!(apart(&same, &right).0, 0.0, "a whole one stays as it is");
    let (before, after) = (apart(&combed, &right), apart(&whole, &right));
    println!("combs: {before:?} became {after:?}");
    assert!(after.1 < before.1 * 0.12);
}

#[test]
fn bars_are_cut() {
    let mut card = Card::new();
    let size = (320, 240);
    card.painter.set(&Look { cuts_bars: true, ..Look::default() });
    let mut last = Drawn::default();
    for number in 0..30 {
        let mut frame = film(layout(10, false, (1, 1), true), size, Colour::default(), |part, x, y| if part > 0 { 512.0 } else if (30..210).contains(&y) { 200.0 + (x + number) as f32 } else { 64.0 });
        frame.at = f64::from(number) * 0.1;
        let image = Image::new(card.graphics.device(), (640, 360), DXGI_FORMAT_B8G8R8A8_UNORM, false, 1).unwrap();
        last = card.painter.draw(&Arc::new(frame), &Target { view: &image.target, size: (640, 360), film: Placing::whole((640, 360)), screen: ORDINARY, words: None, fade: 1.0 }).unwrap();
        // Waits until the card is done with it.
        let _ = read(&card.graphics, &image);
    }
    assert!((card.painter.state().bars.top - 31.0 / 240.0).abs() < 1e-6, "{:?}", card.painter.state().bars);
    assert!(last.film[2] > 620, "{:?}", last.film);
}

#[test]
fn words_lie_over_the_film() {
    use pplay_words::{Page, Patch, Sheet};
    let mut card = Card::new();
    let size = (200, 100);
    let mut bytes = vec![0u8; 40 * 20 * 4];
    for y in 0..20 { for x in 0..40 { let at = (y * 40 + x) * 4; bytes[at..at + 4].copy_from_slice(&if x < 20 { [255, 255, 255, 255] } else { [0, 0, 100, 128] }) } }
    let sheet = Sheet { page: Arc::new(Page { id: 7, width: 40, height: 20, bytes }), patches: vec![Patch { from: [0, 0, 40, 20], to: [30.0, 40.0, 40.0, 20.0] }], brightness: 1.0 };
    let frame = Arc::new(film(layout(8, false, (1, 1), true), size, Colour::default(), |part, _, _| if part == 0 { 126.0 } else { 128.0 }));
    for (screen, format, white) in [(ORDINARY, DXGI_FORMAT_B8G8R8A8_UNORM, 1.0), (bright(1000.0), DXGI_FORMAT_R10G10B10A2_UNORM, pq(100.0) as f32), (bright(1000.0), DXGI_FORMAT_R16G16B16A16_FLOAT, 100.0 / 80.0)] {
        let image = Image::new(card.graphics.device(), size, format, false, 1).unwrap();
        card.painter.draw(&frame, &Target { view: &image.target, size, film: Placing::whole(size), screen, words: Some(&sheet), fade: 1.0 }).unwrap();
        let dots = read(&card.graphics, &image);
        let (letter, film, mixed) = (dots[50 * 200 + 35], dots[50 * 200 + 100], dots[50 * 200 + 60]);
        assert!((letter[0] - white).abs() < 0.01 && (letter[2] - white).abs() < 0.01, "{letter:?} {white}");
        assert!(film[1] < white * 0.8 && film[1] > 0.1 * white && mixed[0] > mixed[1], "{film:?} {mixed:?}");
    }
}

#[test]
fn a_picture_to_keep() {
    let mut card = Card::new();
    let mut frame = film(layout(10, false, (1, 1), true), SIZE, hdr10(), shapes(10, SIZE, (1, 1), true));
    (frame.turns, frame.dot) = (1, 2.0);
    let picture = card.painter.take(&Arc::new(frame)).unwrap();
    assert_eq!((picture.width, picture.height), (108, 384));
    assert!(picture.pixels.chunks(4).all(|dot| dot[3] == 255) && picture.pixels.iter().any(|v| *v > 100));
}

#[test]
fn steps_in_skies_go() {
    let mut card = Card::new();
    let size = (480, 270);
    let sky = || film(layout(8, false, (1, 1), true), size, Colour::default(), |part, x, y| if part > 0 { 128.0 } else { (40.0 + (x as f32 + y as f32) / 60.0).floor() });
    let show = |card: &mut Card, steps| { card.painter.set(&Look { sets: vec![vec![Effect::Steps(steps)]], ..Look::default() }); let frame = Arc::new(sky()); let mut dots = Vec::new();
        for _ in 0..200 { dots = card.show(&frame, size, ORDINARY, DXGI_FORMAT_R16G16B16A16_UNORM, Placing::whole(size)); if card.painter.state().set.is_some() { break } std::thread::sleep(std::time::Duration::from_millis(5)) }
        assert!(card.painter.state().set.is_some()); dots };
    // How large the steps from dot to dot are.
    let edges = |dots: &Dots| (0..270 * 480 - 1).filter(|at| at % 480 != 479).map(|at| (dots[at][0] - dots[at + 1][0]).abs()).fold(0.0, f32::max);
    let (was, strong) = (show(&mut card, Steps::Stay), show(&mut card, Steps::Strong));
    let smooth = |dots: &Dots| { let right = |at: usize| (40.0 + ((at % 480) as f32 + (at / 480) as f32) / 60.0 - 0.5 - 16.0) / 219.0; (0..dots.len()).map(|at| (dots[at][0] - right(at)).powi(2)).sum::<f32>() / dots.len() as f32 };
    println!("steps: {} {} and {} {}", edges(&was), edges(&strong), smooth(&was), smooth(&strong));
    save("sky", &strong.iter().map(|dot| dot.map(|v| (v - 0.1) * 12.0)).collect(), size);
    save("sky-was", &was.iter().map(|dot| dot.map(|v| (v - 0.1) * 12.0)).collect(), size);
    assert!(smooth(&strong) < smooth(&was) * 0.75);
}
