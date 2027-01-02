//! Every form in which a picture can come, and what is wrong with some.

use pplay_draw::{Size, size};

use crate::Cut;
use crate::source::Source;

/// Left half red, right half blue, 64 by 48.
fn halves(data: &[u8], is_exact: bool) {
    let (width, height, pixels) = Cut::new(size(64.0, 48.0), 1.0).make(data).expect("a picture");
    assert_eq!((width, height), (64, 48));
    let at = |x: usize, y: usize| &pixels[(y * 64 + x) * 4..][..4];
    for (pixel, usual) in [(at(8, 24), [200, 60, 40, 255]), (at(56, 24), [40, 80, 200, 255])] {
        let most = if is_exact { 6 } else { 60 };
        assert!(pixel.iter().zip(&usual).all(|(one, other): (&u8, &u8)| one.abs_diff(*other) <= most), "{pixel:?} isn't {usual:?}");
    }
}

#[test]
fn each_form_gives_the_same_picture() {
    halves(include_bytes!("../../samples/palette.png"), true);
    // It moves, and the first picture counts.
    halves(include_bytes!("../../samples/moves.webp"), true);
    halves(include_bytes!("../../samples/moves.gif"), true);
    halves(include_bytes!("../../samples/inks.jpg"), true);
    halves(br##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 24"><path fill="#c83c28" d="M0 0h16v24H0z"/><path fill="#2850c8" d="M16 0h16v24H16z"/></svg>"##, true);
}

#[test]
fn what_one_can_see_through_stays_so_only_with_corners() {
    for data in [&include_bytes!("../../samples/clear.webp")[..], include_bytes!("../../samples/small.ico")] {
        let room = size(64.0, 48.0);
        let (width, height, clear) = Cut::new(room, 1.0).with_corner(4.0).make(data).expect("a picture");
        let (_, _, black) = Cut::new(room, 1.0).make(data).unwrap();
        assert_eq!((width, height), (64, 48));
        assert_eq!((&clear[..4], &black[..4]), (&[0, 0, 0, 0][..], &[0, 0, 0, 255][..]));
        let middle = (24 * 64 + 22) * 4;
        assert!(clear[middle + 3] == 255 && clear[middle].abs_diff(200) < 12 && clear[middle] == black[middle], "{:?}", &clear[middle..middle + 4]);
        assert!(clear.as_chunks::<4>().0.iter().all(|pixel| pixel[..3].iter().all(|part| *part <= pixel[3])), "a colour is stronger than its opacity");
    }
}

#[test]
fn a_camera_held_upright_gives_an_upright_picture() {
    let source = Source::open(include_bytes!("../../samples/turned.jpg")).unwrap();
    assert_eq!(source.size(), (48.0, 64.0));
    let (width, _, pixels) = Cut::new(size(48.0, 64.0), 1.0).make(include_bytes!("../../samples/turned.jpg")).unwrap();
    // What was at the left is at the top now.
    assert!(pixels[((8 * width + 24) * 4) as usize] > 180 && pixels[((56 * width + 24) * 4) as usize] < 60);
}

#[test]
fn all_of_it_is_shown_and_no_larger_than_it_is() {
    let data = include_bytes!("../../samples/palette.png");
    let made = |cut: Cut| cut.make(data).map(|made| (made.0, made.1)).unwrap();
    assert_eq!(made(Cut::whole(size(32.0, 32.0), 1.0)), (32, 24));
    assert_eq!(made(Cut::whole(size(320.0, 320.0), 2.0)), (64, 48));
    // A drawing is as sharp in any size.
    let drawing = br#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><path d="M0 0h16v24H0z"/></svg>"#;
    assert_eq!(Cut::whole(size(320.0, 320.0), 2.0).make(drawing).map(|made| (made.0, made.1)), Some((640, 480)));
}

/// A picture as a JPEG with a profile.
fn with_profile(pixels: &[u8], colours: jpeg_encoder::ColorType, profile: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut writer = jpeg_encoder::Encoder::new(&mut bytes, 100);
    writer.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_4_4);
    writer.add_icc_profile(profile).unwrap();
    writer.encode(pixels, 16, 16, colours).unwrap();
    bytes
}

fn first_pixel(data: &[u8]) -> [u8; 4] { Cut::new(size(16.0, 16.0), 1.0).make(data).unwrap().2[..4].try_into().unwrap() }

#[test]
fn colours_are_what_their_profile_says() {
    let pixels = [200, 60, 40].repeat(256);
    let same = first_pixel(&with_profile(&pixels, jpeg_encoder::ColorType::Rgb, &moxcms::ColorProfile::new_srgb().encode().unwrap()));
    let wider = first_pixel(&with_profile(&pixels, jpeg_encoder::ColorType::Rgb, &moxcms::ColorProfile::new_display_p3().encode().unwrap()));
    assert!(same[0].abs_diff(200) <= 2 && same[1].abs_diff(60) <= 2, "{same:?}");
    // The same numbers are a stronger red there: 217, 42, 23 by the book.
    assert!(wider[0].abs_diff(217) <= 3 && wider[1].abs_diff(42) <= 3 && wider[2].abs_diff(23) <= 3, "{wider:?}");
    // A broken one says nothing.
    assert_eq!(first_pixel(&with_profile(&pixels, jpeg_encoder::ColorType::Rgb, b"not a profile")), same);
}

#[test]
fn inks_are_what_their_profile_says() {
    // Only cyan. The writer turns it round, as such files have it.
    let pixels = [255, 0, 0, 0].repeat(256);
    let (plain, printed) = ([0, 255, 255, 255], first_pixel(&with_profile(&pixels, jpeg_encoder::ColorType::CmykAsYcck,
        include_bytes!("../../samples/inks.icc"))));
    // Cyan in print is darker than on a screen.
    assert!(printed[0] < 40 && (140..200).contains(&printed[1]) && printed[2] > 200 && printed != plain, "{printed:?}");
}

#[test]
fn a_small_file_cannot_take_all_the_memory() {
    // It says that it is 30000 pixels wide and high, and has nothing in it.
    let mut bomb = include_bytes!("../../samples/palette.png").to_vec();
    bomb[16..24].copy_from_slice(&[0, 0, 0x75, 0x30, 0, 0, 0x75, 0x30]);
    assert!(Source::open(&bomb).is_none());
    let mut bomb = include_bytes!("../../samples/moves.gif").to_vec();
    bomb[6..10].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
    assert!(Source::open(&bomb).is_none());
    assert!(Source::open(br#"<svg xmlns="http://www.w3.org/2000/svg" width="90000" height="90000"/>"#).is_none());
    assert!(Cut::new(Size { w: f64::NAN, h: 10.0 }, 1.0).make(include_bytes!("../../samples/palette.png")).is_none());
    assert!(Cut::new(Size { w: 1e9, h: 1e9 }, 1.0).make(include_bytes!("../../samples/palette.png")).is_none());
}

#[test]
fn a_drawing_gets_nothing_from_this_device() {
    let path = std::env::temp_dir().join(format!("pplay-secret-{}.png", std::process::id()));
    std::fs::write(&path, include_bytes!("../../samples/palette.png")).unwrap();
    let drawing = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="64" height="48"><image width="64" height="48" xlink:href="{}"/></svg>"#, path.display());
    let made = Cut::new(size(64.0, 48.0), 1.0).with_corner(1.0).make(drawing.as_bytes()).unwrap();
    let _ = std::fs::remove_file(path);
    assert!(made.2.iter().all(|part| *part == 0));
}

/// Whatever is cut off or changed on the way, it is a picture or none, and never a fault.
#[test]
fn broken_files_break_nothing() {
    let samples: [&[u8]; 9] = [include_bytes!("../../samples/palette.png"), include_bytes!("../../samples/moves.webp"),
        include_bytes!("../../samples/clear.webp"), include_bytes!("../../samples/moves.gif"),
        include_bytes!("../../samples/inks.jpg"), include_bytes!("../../samples/turned.jpg"), include_bytes!("../../samples/grey.jpg"),
            include_bytes!("../../samples/small.ico"),
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><path d="M0 0h16v24H0z"/></svg>"#];
    let mut chance = 12345u32;
    let mut next = move || { chance = chance.wrapping_mul(1_103_515_245).wrapping_add(12345); (chance >> 16) as usize };
    for sample in samples {
        for length in (0..sample.len()).step_by(7) { Cut::new(size(32.0, 24.0), 1.0).make(&sample[..length]); }
        for _ in 0..150 {
            let mut changed = sample.to_vec();
            for _ in 0..1 + next() % 6 { let at = next() % changed.len(); changed[at] = next() as u8 }
            Cut::new(size(32.0, 24.0), 1.0).with_corner(3.0).make(&changed);
            Cut::logo(size(32.0, 24.0), 1.0).make(&changed);
        }
    }
}

/// Each group is painted for itself, inside the one around it.
#[test]
fn a_deep_drawing_ends_well() {
    for depth in [200, 1000, 100_000] {
        let drawing = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48">{}<path d="M0 0h16v24H0z"/>{}</svg>"#,
            r#"<g opacity=".9">"#.repeat(depth), "</g>".repeat(depth));
        std::thread::spawn(move || { Cut::new(size(32.0, 24.0), 1.0).make(drawing.as_bytes()); }).join().unwrap();
    }
}
