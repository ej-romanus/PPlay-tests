//! What is done for drawings, for noise and for colour, on the graphics card: pictures whose original is known come closer to it, and what was right stays (KeptTests, ColoursAsideTests and
//! CleanerTests of the app for Apple's devices, with the same pictures).

use std::sync::Arc;

use pplay_reel::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::card::Image;
use crate::card_tests::{Bench, Dots, film, layout, read, save};
use crate::drawn::Drawn;
use crate::film::Stage;
use crate::finer::{Finer, Lie};
use crate::fine::Waves;
use crate::kept;
use crate::quiet::Quiet;

fn plain(bench: &mut Bench, tools: &mut crate::chain::Tools, frame: &Arc<Frame>) -> Stage {
    let graphics = bench.graphics.clone();
    let _lock = graphics.lock();
    let context = graphics.context();
    bench.ways.begin(context);
    let stage = bench.loader.load(&graphics, context, &bench.ways, &mut bench.pool, frame).unwrap();
    tools.plain(graphics.device(), context, &bench.ways, &mut bench.pool, &stage).unwrap()
}
/// A texture with these numbers in half floats.
fn filled(bench: &mut Bench, size: (u32, u32), light: &[f32]) -> Arc<Image> {
    use windows::Win32::Graphics::Direct3D11::*;
    let image = Image::new(bench.graphics.device(), size, DXGI_FORMAT_R16_FLOAT, true, 1).unwrap();
    let halves: Vec<u16> = light.iter().map(|v| crate::nets::halves::from_float(*v)).collect();
    let _lock = bench.graphics.lock();
    let all = D3D11_BOX { left: 0, top: 0, front: 0, right: size.0, bottom: size.1, back: 1 };
    // SAFETY: as many halves as the texture has dots.
    unsafe { bench.graphics.context().UpdateSubresource(&image.texture, 0, Some(&all), halves.as_ptr() as *const _, size.0 * 2, 0) };
    Arc::new(image)
}

const W: usize = 640;
const H: usize = 360;
/// Black lines on white, each with a grey shade three dots of the film wide below it. `eaten`: at every fourth, the network drew two thirds of the shade as line.
fn lined(eaten: bool) -> Vec<f32> {
    let drawn = |x: f32, y: f32| {
        let from = y + x / 16.0 + 48.0;
        let (at, eaten) = (from % 48.0, eaten && (from / 48.0) as i32 % 4 == 1);
        if at < 8.0 { 0.1 } else if at < 14.0 { if eaten && at < 12.0 { 0.1 } else { 0.62 } } else { 0.92 }
    };
    // Eight looks at each dot, so that its edges are as even as a drawing's.
    (0..4 * W * H).map(|at| (0..8).map(|i| drawn((at % (2 * W)) as f32 + 0.5, (at / (2 * W)) as f32 + i as f32 / 8.0)).sum::<f32>() / 8.0).collect()
}
fn smaller(large: &[f32], wide: f32, sharper: f32) -> Vec<f32> {
    let a: Vec<f32> = (0..W * H).map(|at| { let (x, y) = (2 * (at % W), 2 * (at / W)); (large[y * 2 * W + x] + large[y * 2 * W + x + 1] + large[(y + 1) * 2 * W + x] + large[(y + 1) * 2 * W + x + 1]) / 4.0 }).collect();
    let (mut s, mut b, mut c) = (vec![0.0; W * H], vec![0.0; W * H], vec![0.0; W * H]);
    kept::blurred(&a, W, H, wide, kept::REACH, &mut s, &mut b);
    if sharper > 0.0 { kept::blurred(&b, W, H, 1.2, kept::REACH, &mut s, &mut c); for (b, c) in b.iter_mut().zip(&c) { *b += (*b - c) * sharper } }
    b
}
/// The film in numbers of ten bits with no colour, and what a network made of it, finished.
struct Keeper { bench: Bench, tools: crate::chain::Tools, drawn: Drawn, finer: Finer }
impl Keeper {
    fn new() -> Keeper {
        let bench = Bench::new();
        let device = bench.graphics.device();
        Keeper { tools: crate::chain::Tools::new(device).unwrap(), drawn: Drawn::new(device, (W as u32, H as u32)).unwrap(), finer: Finer::new(device).unwrap(), bench }
    }
    fn keep(&mut self, large: &[f32], shown: &[f32], fit: Option<kept::Fit>, bold: i32) -> Vec<f32> {
        let frame = Arc::new(film(layout(16, false, (1, 1), true), (W as u32, H as u32), Colour { is_full: true, ..Colour::default() }, |part, x, y| if part > 0 { 32768.0 } else { shown[y as usize * W + x as usize] * 65535.0 }));
        let from = plain(&mut self.bench, &mut self.tools, &frame);
        let large = filled(&mut self.bench, (2 * W as u32, 2 * H as u32), large);
        let mut out = None;
        // With what it finds itself it takes some pictures until it knows.
        for _ in 0..if fit.is_some() { 1 } else { 200 } {
            if let Some(fit) = fit { self.drawn.knows(fit) }
            let graphics = self.bench.graphics.clone();
            let lock = graphics.lock();
            let context = graphics.context();
            self.bench.ways.begin(context);
            self.drawn.righted(graphics.device(), context, &self.bench.ways, &mut self.bench.pool, &from).unwrap();
            out = Some(self.drawn.finished(graphics.device(), context, &self.bench.ways, &mut self.bench.pool, &mut self.finer, &from, large.clone(), bold).unwrap().0);
            drop(lock);
            if fit.is_none() { if self.drawn.fit().any() { break } std::thread::sleep(std::time::Duration::from_millis(10)) }
        }
        read(&self.bench.graphics, &out.unwrap()).iter().map(|dot| dot[0]).collect()
    }
}
const FIT: kept::Fit = kept::Fit { blur: 0.8, noise: 0.0005 };

#[test]
fn a_shade_beside_a_line_comes_back() {
    let (right, wrong) = (lined(false), lined(true));
    let shown = smaller(&right, 0.8, 0.0);
    let mut keeper = Keeper::new();
    keeper.keep(&wrong, &shown, None, 0);
    let fit = keeper.drawn.fit();
    assert!((fit.blur - 0.8).abs() < 0.3, "{fit:?}");
    let mended = keeper.keep(&wrong, &shown, Some(fit), 0);
    // Made as small and soft as the film again, how far it is from the film at the worst place.
    let far = |large: &[f32]| { let again = smaller(large, 0.8, 0.0); (8..H - 8).flat_map(|y| (8..W - 8).map(move |x| y * W + x)).map(|at| (again[at] - shown[at]).abs()).fold(0.0, f32::max) };
    println!("a shade: {} became {}", far(&wrong), far(&mended));
    assert!(far(&wrong) > 0.3 && far(&mended) < far(&wrong) * 0.35);
    // What was right stays as it is, but for the finest corners.
    let same = keeper.keep(&right, &shown, Some(fit), 0);
    let most = (16..2 * H - 16).flat_map(|y| (16..2 * W - 16).map(move |x| y * 2 * W + x)).map(|at| (same[at] - right[at]).abs()).fold(0.0, f32::max);
    assert!(most < 0.1, "{most}");
}
#[test]
fn lines_get_narrow_edges_and_soft_ones_stay() {
    // On the left an edge that the network left 2.2 dots wide, on the right one that is soft on purpose. What is between the two gets a part of it.
    let large: Vec<f32> = (0..4 * W * H).map(|at| {
        let (x, y) = ((at % (2 * W)) as f32, (at / (2 * W)) as f32);
        let (w, h) = (W as f32, H as f32);
        let far = if x < w { (x - w / 2.0 + y / 5.0 - h / 5.0) / 2.2 } else { (x - 3.0 * w / 2.0) / 40.0 };
        let share = (0.5 + far).clamp(0.0, 1.0);
        0.25 + 0.5 * if x < w { share } else { 1.0 - share }
    }).collect();
    let made = Keeper::new().keep(&large, &smaller(&large, 0.8, 0.0), Some(FIT), 0);
    let (mut before, mut after, mut moved, mut soft) = (0, 0, 0.0, 0f32);
    for y in 20..2 * H - 20 {
        for x in 20..W - 20 { let (a, b) = (large[y * 2 * W + x], made[y * 2 * W + x]); before += u32::from(a > 0.3 && a < 0.7); after += u32::from(b > 0.3 && b < 0.7); moved += f64::from(b - a) }
        for x in W + 20..2 * W - 20 { soft = soft.max((made[y * 2 * W + x] - large[y * 2 * W + x]).abs()) }
    }
    assert!(f64::from(after) < f64::from(before) * 0.65, "{after} of {before}");
    // Its middle is where it was.
    assert!((moved / (2 * H - 40) as f64).abs() < 0.05, "{moved}");
    assert!(soft < 0.004, "{soft}");
}
#[test]
fn the_slider_makes_lines_deeper_and_nothing_else() {
    // Grey lines on white above, and below a step from white to grey, which has no line.
    let large: Vec<f32> = (0..4 * W * H).map(|at| { let y = at / (2 * W); if y < H { if y % 48 < 6 { 0.4 } else { 0.9 } } else if y < 3 * H / 2 { 0.9 } else { 0.4 } }).collect();
    let shown = smaller(&large, 0.8, 0.0);
    let mut keeper = Keeper::new();
    let made: Vec<Vec<f32>> = (-2..=2).map(|bold| keeper.keep(&large, &shown, Some(FIT), bold)).collect();
    let at = |y: usize| y * 2 * W + W;
    for made in &made { assert!((made[at(48 * 4 + 28)] - 0.9).abs() < 0.003); assert!((made[at(3 * H / 2 + 20)] - 0.4).abs() < 0.003) }
    for pair in made.windows(2) { assert!(pair[1][at(48 * 4 + 2)] < pair[0][at(48 * 4 + 2)] - 0.02) }
    assert!((made[2][at(48 * 4 + 2)] - 0.4).abs() < 0.02);
}
#[test]
fn haze_of_a_soft_film_stays_out_but_its_shades_dont() {
    // An old film is softer in places than it is as a whole. Then a veil lies beside each line, and giving that back would bring the haze back.
    let (right, wrong) = (lined(false), lined(true));
    let fit = kept::Fit { blur: 1.25, noise: 0.0005 };
    let mut keeper = Keeper::new();
    let made = keeper.keep(&right, &smaller(&right, 1.75, 0.0), Some(fit), 0);
    let white: Vec<f32> = (24..2 * H - 24).flat_map(|y| (24..2 * W - 24).map(move |x| y * 2 * W + x)).filter(|at| right[*at] > 0.91).map(|at| right[at] - made[at]).collect();
    // 0.014 with all of it given back.
    assert!(white.iter().map(|v| f64::from(*v)).sum::<f64>() / (white.len() as f64) < 0.003);
    // A shade that the network took for a line comes back there too.
    let mended = keeper.keep(&wrong, &smaller(&right, 1.25, 0.0), Some(fit), 0);
    let off = |made: &[f32]| right.iter().zip(made).map(|(a, b)| f64::from((a - b).max(0.0))).sum::<f64>();
    assert!(off(&mended) < off(&wrong) * 0.5);
}
#[test]
fn rims_of_a_sharpened_film_stay_out() {
    let right = lined(false);
    let shown = smaller(&right, 0.6, 0.8);
    let mended = Keeper::new().keep(&right, &shown, Some(kept::Fit { blur: 0.6, noise: 0.0005 }), 0);
    let most = |all: &[f32]| all.iter().copied().fold(0.0, f32::max);
    assert!(most(&shown) > 0.95 && most(&mended) < 0.925, "{} {}", most(&shown), most(&mended));
}

#[test]
fn red_and_blue_go_back_to_green() {
    let moved = crate::aside::Shift { red: [0.55, 0.55], blue: [0.45, -0.18] };
    let size = (1280u32, 720u32);
    let mut bench = Bench::new();
    let graphics = bench.graphics.clone();
    let mut tools = crate::chain::Tools::new(graphics.device()).unwrap();
    for bits in [8, 10] {
        let picture = |shift| { let (light, tint) = crate::tests::inked(size, shift); let up = f32::from(1u16 << (bits - 8));
            Arc::new(film(layout(bits, false, (1, 1), true), size, Colour::default(), move |part, x, y| if part == 0 { (light[(y * size.0 + x) as usize] * 219.0 + 16.0) * up } else { (tint[(y * size.0 / 2 + x) as usize][part - 1] * 224.0 + 128.0) * up })) };
        let (good, off) = (plain(&mut bench, &mut tools, &picture(Default::default())), plain(&mut bench, &mut tools, &picture(moved)));
        let run = |bench: &mut Bench, drawn: &mut Drawn, stage: &Stage| {
            let _lock = graphics.lock();
            bench.ways.begin(graphics.context());
            drawn.righted(graphics.device(), graphics.context(), &bench.ways, &mut bench.pool, stage).unwrap()
        };
        let (mut drawn, mut fine) = (Drawn::new(graphics.device(), size).unwrap(), Drawn::new(graphics.device(), size).unwrap());
        let mut back = off.clone();
        for _ in 0..400 {
            (back, _) = (run(&mut bench, &mut drawn, &off), run(&mut bench, &mut fine, &good));
            if drawn.shift().any() { break }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let found = drawn.shift();
        println!("{bits} bits: {found:?}");
        assert!(found.apart(&moved) < 0.15 && !fine.shift().any());
        let apart = |a: &Image, b: &Image| {
            let (wide, high) = (a.size.0 as usize, a.size.1 as usize);
            let (x, y) = (read(&graphics, a), read(&graphics, b));
            (8..high - 8).flat_map(|j| (8..wide - 8).map(move |i| j * wide + i)).map(|at| f64::from((x[at][0] - y[at][0]).abs() + (x[at][1] - y[at][1]).abs())).sum::<f64>()
        };
        let all = [0, 1].map(|part| (apart(&good.keeps[part], &off.keeps[part]), apart(&good.keeps[part], &back.keeps[part])));
        println!("light {:.3} of it is left, and colour {:.3}", all[0].1 / all[0].0, all[1].1 / all[1].0);
        assert!(all[0].1 < all[0].0 * 0.65 && all[1].1 < all[1].0 * 0.45);
    }
}

/// On skin: a slanted black line, a red mouth with a black outline, a blush as bright as the skin around it, and a blue coat with a golden cord, no lighter than the coat is.
fn face(x: f32, y: f32) -> [f32; 3] {
    let (mouth, inside) = (x > 360.0 && x < 440.0 && y > 60.0 && y < 140.0, x > 364.0 && x < 436.0 && y > 64.0 && y < 136.0);
    if (x - y / 3.0 - 120.0).abs() < 2.5 || (mouth && !inside) { return [0.1, 0.0, 0.0] }
    if mouth { return [0.45, -0.05, 0.25] }
    if x > 320.0 && x < 440.0 && y > 190.0 { let far = (x - 380.0).abs(); return if far < 5.0 { [0.37, -0.02, -0.01] } else if far < 8.0 { [0.1, 0.0, 0.0] } else { [0.35, 0.07, -0.05] } }
    if x > 520.0 && x < 580.0 && y > 200.0 && y < 260.0 { return [0.75, -0.02, 0.14] }
    [0.75, -0.06, 0.08]
}
/// One colour as the film has it: soft, a little aside, for every fourth dot, and sharpened.
fn hazy(which: usize, right: f32, down: f32, (w, h): (usize, usize)) -> Vec<f32> {
    let mut all: Vec<f32> = (0..w * h).map(|at| face((at % w) as f32 + 0.5, (at / w) as f32 + 0.5)[which]).collect();
    for way in 0..2 {
        all = (0..w * h).map(|at| {
            let (x, y) = ((at % w) as i32, (at / w) as i32);
            let (mut sum, mut whole) = (0.0, 0.0);
            for i in -6..=6i32 {
                let share = (-(i * i) as f32 / 8.0).exp();
                sum += share * if way == 1 { all[(y + i).clamp(0, h as i32 - 1) as usize * w + x as usize] } else { all[y as usize * w + (x + i).clamp(0, w as i32 - 1) as usize] };
                whole += share;
            }
            sum / whole
        }).collect();
    }
    let (sw, sh) = (w / 4, h / 4);
    let small: Vec<f32> = (0..sw * sh).map(|at| {
        let (fx, fy) = ((4.0 * (at % sw) as f32 + 0.5 + right).clamp(0.0, w as f32 - 1.001), (4.0 * (at / sw) as f32 + 1.5 + down).clamp(0.0, h as f32 - 1.001));
        let (a, b, p) = (fx.fract(), fy.fract(), fy as usize * w + fx as usize);
        (all[p] * (1.0 - a) + all[p + 1] * a) * (1.0 - b) + (all[p + w] * (1.0 - a) + all[p + w + 1] * a) * b
    }).collect();
    (0..sw * sh).map(|at| {
        let (x, y) = ((at % sw) as i32, (at / sw) as i32);
        let near: f32 = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j))).map(|(i, j): (i32, i32)| small[(y + j).clamp(0, sh as i32 - 1) as usize * sw + (x + i).clamp(0, sw as i32 - 1) as usize] * if i != 0 { 0.25 } else { 0.5 } * if j != 0 { 0.25 } else { 0.5 }).sum();
        2.0 * small[at] - near
    }).collect()
}
#[test]
fn haze_beside_lines_goes_and_colours_stay() {
    let (w, h) = (320u32, 180u32);
    let mut bench = Bench::new();
    let graphics = bench.graphics.clone();
    let (mut tools, mut drawn) = (crate::chain::Tools::new(graphics.device()).unwrap(), Drawn::new(graphics.device(), (w, h)).unwrap());
    let (blue, red) = (hazy(1, 1.4, 1.2, (640, 360)), hazy(2, -1.2, -1.4, (640, 360)));
    // Light that says nothing of its own, so that nothing is learned of how colour goes along with it.
    let frame = Arc::new(film(layout(10, false, (1, 1), true), (w, h), Colour::default(), |part, x, y| if part == 0 { 600.0 } else { (if part == 1 { &blue } else { &red })[(y * w / 2 + x) as usize] * 896.0 + 512.0 }));
    let from = plain(&mut bench, &mut tools, &frame);
    let light: Vec<f32> = (0..4 * w * h).map(|at| face((at % (2 * w)) as f32 + 0.5, (at / (2 * w)) as f32 + 0.5)[0]).collect();
    let large = filled(&mut bench, (2 * w, 2 * h), &light);
    drawn.knows(kept::Fit { blur: 0.0, noise: 0.002 });
    let lock = graphics.lock();
    bench.ways.begin(graphics.context());
    let (_, clean, _) = drawn.finished(graphics.device(), graphics.context(), &bench.ways, &mut bench.pool, &mut tools.finer, &from, large, 0).unwrap();
    drop(lock);
    let (a, b) = (read(&graphics, &from.keeps[1]), read(&graphics, &clean));
    let (mut before, mut after, mut count, mut mouth, mut gold, mut kept, mut changed) = (0.0, 0.0, 0, 0f32, 0.0, 0.0, 0f32);
    for at in 0..a.len() {
        let (x, y) = (4.0 * (at as u32 % (w / 2)) as f32 + 1.0, 4.0 * (at as u32 / (w / 2)) as f32 + 2.0);
        let far = (x - y / 3.0 - 120.0).abs() * 0.9487;
        // How far from the skin's own colour, of 255.
        let off = |c: [f32; 4]| (c[0] - 0.5 + 0.06).hypot(c[1] - 0.5 - 0.08) * 255.0;
        if x < 300.0 && far > 5.0 && far < 9.0 { before += off(a[at]); after += off(b[at]); count += 1 }
        if x > 376.0 && x < 424.0 && y > 76.0 && y < 124.0 { mouth = mouth.max((b[at][1] - 0.75).abs() * 255.0) }
        // How much less blue than the coat the cord is.
        if x > 376.0 && x < 384.0 && y > 220.0 && y < 330.0 { gold += 0.57 - a[at][0]; kept += 0.57 - b[at][0] }
        if x > 456.0 { changed = changed.max((a[at][0] - b[at][0]).abs()).max((a[at][1] - b[at][1]).abs()) }
    }
    let count = count as f32;
    println!("Haze beside the line: {:.2} of 255 in the film, {:.2} without. The mouth's red is off by {mouth:.2}. A thin cord keeps {:.2} of its gold.", before / count, after / count, kept / gold);
    assert!(before / count > 1.0 && after / count < 0.5 && mouth < 1.0 && kept / gold > 0.75);
    // Without a line nothing happens, to the last bit.
    assert_eq!(changed, 0.0);
}

/// Something like chance, the same each time.
fn chance(x: u32, y: u32) -> f32 {
    let mut v = x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77);
    v = (v ^ v >> 15).wrapping_mul(0x2c1b_3c6d);
    v = (v ^ v >> 12).wrapping_mul(0x297a_2d39);
    ((v ^ v >> 15) & 0xffff) as f32 / 65535.0 - 0.5
}
#[test]
fn noise_goes_and_detail_stays() {
    let size = (640u32, 360u32);
    let clean = |x: u32, y: u32| { let (u, v) = (x as f32, y as f32); if x < 320 { 80.0 + u / 8.0 } else if (x / 6 + y / 6) % 2 == 0 { 150.0 } else { 100.0 + v / 20.0 } };
    let mut bench = Bench::new();
    let graphics = bench.graphics.clone();
    let mut quiet = Quiet::new(graphics.device()).unwrap();
    let mut run = |strong: f32, name: &str| {
        let frame = Arc::new(film(layout(8, false, (1, 1), true), size, Colour::default(), |part, x, y| if part == 0 { clean(x, y) + strong * (chance(x, y) + chance(x + 999, y) + chance(x, y + 999)) } else { 128.0 + strong * chance(x + part as u32 * 777, y) }));
        let lock = graphics.lock();
        let context = graphics.context();
        bench.ways.begin(context);
        let stage = bench.loader.load(&graphics, context, &bench.ways, &mut bench.pool, &frame).unwrap();
        let after = quiet.run(graphics.device(), context, &bench.ways, &mut bench.pool, &stage).unwrap();
        drop(lock);
        let dots: Dots = read(&graphics, &after.keeps[0]);
        save(name, &dots.iter().map(|dot| [dot[0]; 4]).collect(), size);
        // How far it is from the clean one, left and right, in steps of 255.
        let off = |from: u32, to: u32| { let (mut sum, mut count) = (0.0, 0); for y in 8..size.1 - 8 { for x in from..to { let d = dots[(y * size.0 + x) as usize][0] * 255.0 - clean(x, y); sum += f64::from(d * d); count += 1 } } (sum / f64::from(count)).sqrt() };
        (off(8, 300), off(340, 632))
    };
    let (noisy, none) = (run(6.0, "quiet"), run(0.0, "quiet-clean"));
    println!("noise: {noisy:?} with 3.0 before, and {none:?} without any");
    assert!(noisy.0 < 1.2 && noisy.1 < 3.6);
    assert!(none.0 < 0.6 && none.1 < 0.6);
}

#[test]
fn colour_follows_light() {
    // Stripes of two colours that differ in light as well, which the film stores with a quarter of its colour.
    let size = (512u32, 256u32);
    let right = |x: f32, y: f32| { let inside = 1.0 / (1.0 + (-((x + y * 0.4) % 23.0 - 11.5).abs() * 4.0 + 24.0).exp()); [0.35 + 0.35 * inside, 0.05 - 0.12 * inside, -0.05 + 0.2 * inside] };
    for is_hdr in [false, true] { for step in [1.0f64, 0.75, 1.6] {
        let small = |part: usize, x: u32, y: u32| (0..2).flat_map(|j| (-1..=1i32).map(move |i| (i, j))).map(|(i, j)| right(2.0 * x as f32 + i as f32, 2.0 * y as f32 + j as f32)[part] * if i == 0 { 0.25 } else { 0.125 }).sum::<f32>();
        let colour = if is_hdr { crate::tests::hdr10() } else { Colour::default() };
        let frame = Arc::new(film(layout(10, false, (1, 1), true), size, Colour { place: ChromaPlace::Left, ..colour }, |part, x, y| if part == 0 { right(x as f32, y as f32)[0] * 876.0 + 64.0 } else { small(part, x, y) * 896.0 + 512.0 }));
        let mut bench = Bench::new();
        let graphics = bench.graphics.clone();
        let mut finer = Finer::new(graphics.device()).unwrap();
        // The picture as it is once it was sized: light is right, and colour as soft as it is stored.
        let to = ((f64::from(size.0) / step) as u32, (f64::from(size.1) / step) as u32);
        let soft = |part: usize, x: f32, y: f32| {
            let (u, v) = (x / 2.0, y / 2.0 - 0.25);
            (-1..3).flat_map(|j| (-1..3).map(move |i| (i, j))).map(|(i, j)| { let c = [crate::sizing::curve(u - u.floor())[(i + 1) as usize], crate::sizing::curve(v - v.floor())[(j + 1) as usize]];
                small(part, (u.floor() as i32 + i).max(0) as u32, (v.floor() as i32 + j).max(0) as u32) * c[0] * c[1] }).sum::<f32>()
        };
        let place = |x: u32, y: u32| ((f64::from(x) + 0.5) * step - 0.5, (f64::from(y) + 0.5) * step - 0.5);
        let shown = Arc::new(Image::new(graphics.device(), to, DXGI_FORMAT_R16G16B16A16_UNORM, true, 1).unwrap());
        let dots: Vec<u16> = (0..to.0 * to.1).flat_map(|at| { let (x, y) = place(at % to.0, at / to.0); let (x, y) = (x as f32, y as f32);
            [right(x, y)[0] * 0.5 + 0.25, (soft(1, x, y) + 0.5) * 0.5 + 0.25, (soft(2, x, y) + 0.5) * 0.5 + 0.25, 1.0].map(|v| (v * 65535.0).round() as u16) }).collect();
        let lock = graphics.lock();
        let context = graphics.context();
        // SAFETY: as many numbers as the texture takes.
        unsafe { context.UpdateSubresource(&shown.texture, 0, None, dots.as_ptr() as *const _, to.0 * 8, 0) };
        bench.ways.begin(context);
        let stage = bench.loader.load(&graphics, context, &bench.ways, &mut bench.pool, &frame).unwrap();
        let lie = Lie { step: [step; 2], begin: [0.5 * step - 0.5; 2] };
        let after = finer.followed(graphics.device(), context, &bench.ways, &mut bench.pool, &shown, &stage, lie, 2.0, true, is_hdr).unwrap();
        drop(lock);
        let (before, after) = (read(&graphics, &shown), read(&graphics, &after));
        let off = |dots: &Dots| { let mut sum = 0.0; for y in 20..to.1 - 20 { for x in 20..to.0 - 20 { let (u, v) = place(x, y); let all = right(u as f32, v as f32); let dot = dots[(y * to.0 + x) as usize];
            sum += f64::from((dot[1] * 2.0 - 1.0 - all[1]).powi(2) + (dot[2] * 2.0 - 1.0 - all[2]).powi(2)) } } (sum / f64::from((to.0 - 40) * (to.1 - 40))).sqrt() * 255.0 };
        println!("colour that follows light, hdr {is_hdr}, {step}: {:.2} of 255 off before, and {:.2} after", off(&before), off(&after));
        assert!(off(&after) < off(&before) * 0.8);
        assert!(before.iter().zip(&after).all(|(a, b)| (a[0] - b[0]).abs() < 0.0002), "light stays");
    } }
}

#[test]
fn weak_waves_go_and_strong_ones_stay() {
    let size = (300u32, 200u32);
    let mut bench = Bench::new();
    let graphics = bench.graphics.clone();
    let mut finer = Finer::new(graphics.device()).unwrap();
    // On the left faint patches on grey, on the right a strong pattern.
    let clean = |x: u32, y: u32| if x < 150 { 0.5 } else { 0.5 + 0.3 * (((x * 3 + y * 5) as f32) * 0.25).sin() };
    let dots: Vec<u16> = (0..size.0 * size.1).flat_map(|at| { let (x, y) = (at % size.0, at / size.0); [(clean(x, y) + 0.01 * chance(x, y)) * 0.5 + 0.25, 0.4, 0.6, 1.0].map(|v| (v * 65535.0) as u16) }).collect();
    let shown = Arc::new(Image::new(graphics.device(), size, DXGI_FORMAT_R16G16B16A16_UNORM, true, 1).unwrap());
    let lock = graphics.lock();
    let context = graphics.context();
    // SAFETY: as many numbers as the texture takes.
    unsafe { context.UpdateSubresource(&shown.texture, 0, None, dots.as_ptr() as *const _, size.0 * 8, 0) };
    bench.ways.begin(context);
    for is_hdr in [false, true] {
        let after = finer.held_back(graphics.device(), context, &bench.ways, &mut bench.pool, &shown, Waves::strength(3.0, false, true), is_hdr).unwrap();
        let (a, b) = (read(&graphics, &shown), read(&graphics, &after));
        let off = |dots: &Dots, from: u32, to: u32| { let mut sum = 0.0; for y in 0..size.1 { for x in from..to { sum += f64::from(((dots[(y * size.0 + x) as usize][0] - 0.25) * 2.0 - clean(x, y)).powi(2)) } } (sum / f64::from((to - from) * size.1)).sqrt() * 255.0 };
        println!("weak waves: {:.3} of 255 became {:.3}, and beside strong ones {:.3} became {:.3}", off(&a, 0, 140), off(&b, 0, 140), off(&a, 160, 300), off(&b, 160, 300));
        assert!(off(&b, 0, 140) < off(&a, 0, 140) * 0.5 && off(&b, 160, 300) < 4.0);
        assert!(a.iter().zip(&b).all(|(a, b)| (a[1] - b[1]).abs() < 1e-4 && (a[2] - b[2]).abs() < 1e-4), "colour stays");
    }
    drop(lock);
}
