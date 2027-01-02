use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use pplay_base::exec::{all, run_due, run_until};
use pplay_base::net::{Bytes, Url};
use pplay_base::spawn;
use pplay_draw::{Picture, Size, point, size};
use pplay_logic::look::{Border, Theme, ThemeName, Tone};

use super::{Folder, url, wait};
use crate::{ArtShape, Cut, Fetch, Haste, Pictures, TitleLettering};

fn tone(hex: &str) -> Tone { Tone::read(hex).unwrap() }

pub fn png(width: u32, height: u32, pixels: &[u8]) -> Bytes {
    let mut bytes = Vec::new();
    let mut writer = png::Encoder::new(&mut bytes, width, height);
    writer.set_color(png::ColorType::Rgba);
    writer.set_depth(png::BitDepth::Eight);
    writer.write_header().unwrap().write_image_data(pixels).unwrap();
    bytes.into()
}

/// A poster in one colour.
fn poster_of(tone: Tone, width: u32, height: u32) -> Bytes { png(width, height, &[tone.red, tone.green, tone.blue, 255].repeat((width * height) as usize)) }
fn poster(hex: &str) -> Bytes { poster_of(tone(hex), 480, 720) }

fn gives(data: Option<Bytes>) -> Fetch { Arc::new(move |_| { let data = data.clone(); Box::pin(async move { data }) }) }

/// Waits on a thread of its own, as a server would let one wait.
async fn pause(time: Duration) {
    let (sender, mut done) = pplay_base::channel();
    std::thread::spawn(move || { std::thread::sleep(time); sender.send(()) });
    done.next().await;
}

fn get(pictures: &Pictures, address: &Url, cut: Cut) -> Option<Picture> { run_until(pictures.picture(address, cut, Haste::Normal)) }

/// Red, green, blue and how much is there, from 0 to 255, counted from the upper left.
fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] { picture.pixels[((y * picture.width + x) * 4) as usize..][..4].try_into().unwrap() }

/// As it is kept on disk, a colour can be another by a step or two.
#[track_caller]
fn is_near(one: [u8; 4], other: [u8; 4]) { assert!(one.iter().zip(&other).all(|(one, other)| one.abs_diff(*other) <= 2), "{one:?} isn't {other:?}") }

fn address() -> Url { url("https://films.example/poster.jpg") }
fn cut(width: f64, height: f64, scale: f64) -> Cut { Cut::new(size(width, height), scale) }

#[test]
fn a_picture_is_fetched_and_made_once_however_many_ask() {
    let (folder, asked) = (Folder::new(), Arc::new(AtomicUsize::new(0)));
    let count = asked.clone();
    let pictures = Pictures::new(folder.0.clone(), Arc::new(move |_| {
        count.fetch_add(1, SeqCst);
        Box::pin(async { pause(Duration::from_millis(200)).await; Some(poster("#2F6FB0")) })
    }));
    let (small, large) = (cut(116.0, 174.0, 3.0).with_corner(8.0), cut(148.0, 222.0, 2.0));
    assert!(pictures.ready(Some(&address()), &small).is_none());
    let found = run_until(all([small, small, large].map(|cut| pictures.picture(&address(), cut, Haste::Normal))));
    let found: Vec<Picture> = found.into_iter().map(Option::unwrap).collect();
    assert_eq!(found[0], found[1]);
    assert_eq!((found[0].width, found[0].height, found[2].width, found[2].height), (348, 522, 296, 444));
    assert_eq!(asked.load(SeqCst), 1);
    assert_eq!(pictures.ready(Some(&address()), &small), Some(found[0].clone()));
    assert!(pictures.ready(None, &small).is_none());
}

struct Stops(Arc<AtomicUsize>, bool);
impl Drop for Stops { fn drop(&mut self) { if !self.1 { self.0.fetch_add(1, SeqCst); } } }

#[test]
fn a_picture_that_nobody_waits_for_stops() {
    let (folder, started, stopped) = (Folder::new(), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (starts, stops) = (started.clone(), stopped.clone());
    let pictures = Pictures::new(folder.0.clone(), Arc::new(move |_| {
        starts.fetch_add(1, SeqCst);
        let stops = Stops(stops.clone(), false);
        Box::pin(async move {
            // All of it, or its flag alone would go along.
            let mut stops = stops;
            pause(Duration::from_millis(300)).await;
            stops.1 = true;
            Some(poster("#2F6FB0"))
        })
    }));
    let cut = cut(116.0, 174.0, 2.0);
    let ask = |address: &Url| { let picture = pictures.picture(address, cut, Haste::Normal); spawn(async move { picture.await; }) };
    let one = ask(&address());
    let two = pictures.picture(&address(), cut, Haste::Normal);
    run_due();
    wait("it doesn't start", || started.load(SeqCst) == 1);
    let joined = spawn(async move { assert!(two.await.is_some()) });
    run_due();
    one.cancel();
    wait("the other one waits in vain", || { run_due(); joined.is_over() });
    assert_eq!(stopped.load(SeqCst), 0);
    assert!(pictures.ready(Some(&address()), &cut).is_some());

    let other = url("https://pictures.example/other.jpg");
    let alone = ask(&other);
    run_due();
    wait("it doesn't start", || started.load(SeqCst) == 2);
    alone.cancel();
    wait("it goes on for nobody", || stopped.load(SeqCst) == 1);
    // It can be asked for again.
    assert!(get(&pictures, &other, cut).is_some());
}

/// How many pictures are on disk.
fn stored(folder: &Folder) -> usize {
    std::fs::read_dir(&folder.0).map_or(0, |files| files.flatten().filter(|file| file.file_name().to_string_lossy().ends_with(".cut")
        && !file.file_name().to_string_lossy().starts_with('.')).count())
}

#[test]
fn what_was_scrolled_away_is_not_read_any_more() {
    let (folder, cut) = (Folder::new(), cut(40.0, 60.0, 1.0));
    let addresses: Vec<Url> = (0..12).map(|number| url(&format!("https://films.example/{number}.jpg"))).collect();
    let first = Pictures::new(folder.0.clone(), gives(Some(poster_of(tone("#2F6FB0"), 40, 60))));
    for address in &addresses { assert!(get(&first, address, cut).is_some()) }
    wait("They weren't stored", || stored(&folder) == addresses.len());

    let (asked, gates) = (Arc::new(AtomicUsize::new(0)), (0..3).map(|_| mpsc::channel::<()>()));
    let count = asked.clone();
    let pictures = Pictures::new(folder.0.clone(), Arc::new(move |_| { count.fetch_add(1, SeqCst); Box::pin(async { None }) }));
    // Every place is taken, as after a quick flick.
    let gates: Vec<_> = gates.map(|(gate, opens)| { pictures.add(Haste::VeryHigh, move || { let _ = opens.recv(); }); gate }).collect();
    let mut asking: Vec<_> = addresses.iter().map(|address| { let picture = pictures.picture(address, cut, Haste::Normal);
        spawn(async move { assert!(picture.await.is_some()) }) }).collect();
    run_due();
    let left = asking.split_off(asking.len() - 3);
    for one in &asking { one.cancel() }
    drop(gates);
    wait("those that are left don't come", || { run_due(); left.iter().all(|one| one.is_over()) });
    for address in &addresses[..9] { assert!(pictures.ready(Some(address), &cut).is_none(), "nobody waited for it") }
    for address in &addresses[9..] { assert!(pictures.ready(Some(address), &cut).is_some()) }
    assert_eq!(asked.load(SeqCst), 0);
    // It can be asked for again.
    assert!(get(&pictures, &addresses[0], cut).is_some());
}

#[test]
fn what_comes_next_is_ready_before_it_is_looked_at() {
    let folder = Folder::new();
    let pictures = Pictures::new(folder.0.clone(), gives(Some(poster_of(tone("#2F6FB0"), 40, 60))));
    let (cut, addresses) = (cut(40.0, 60.0, 1.0), (0..4).map(|number| url(&format!("https://films.example/{number}.jpg"))).collect::<Vec<_>>());
    run_until(pictures.ahead(addresses.clone(), cut));
    assert!(addresses.iter().all(|address| pictures.ready(Some(address), &cut).is_some()));
}

#[test]
fn only_upright_pictures_are_asked_for_their_colour() {
    let folder = Folder::new();
    let pictures = Pictures::new(folder.0.clone(), gives(Some(poster("#2F6FB0"))));
    let (wide, address) = (url("https://films.example/still.jpg"), address());
    assert!(get(&pictures, &wide, cut(212.0, 119.0, 2.0)).is_some());
    assert!(get(&pictures, &address, cut(116.0, 174.0, 2.0)).is_some());
    wait("The poster has no colour", || pictures.is_tinted(Some(&address)));
    assert!(!pictures.is_tinted(Some(&wide)));
    // Whoever asks gets it all the same.
    assert_eq!(run_until(pictures.tint(&wide)), pictures.known_tint(Some(&address)));
    assert!(pictures.known_tint(Some(&address)).is_some());
}

#[test]
fn the_memory_knows_how_much_is_in_it() {
    let folder = Folder::new();
    let pictures = Pictures::new(folder.0.clone(), gives(Some(poster("#2F6FB0"))));
    assert_eq!(pictures.bytes_in_memory(), 0);
    let picture = get(&pictures, &address(), cut(116.0, 174.0, 2.0)).unwrap();
    assert_eq!(pictures.bytes_in_memory(), picture.pixels.len());
    pictures.forget();
    assert_eq!(pictures.bytes_in_memory(), 0);
}

#[test]
fn corners_are_left_to_the_view_and_bites_are_cut_out() {
    let folder = Folder::new();
    let pictures = Pictures::new(folder.0.clone(), gives(Some(poster("#C08040"))));
    let corners = [(0, 0), (199, 0), (0, 299), (199, 299)];
    let (round, bitten) = (cut(100.0, 150.0, 2.0).with_corner(12.0), Cut { notch: 9.0, ..cut(100.0, 150.0, 2.0) });
    let (one, two) = (get(&pictures, &address(), round).unwrap(), get(&pictures, &address(), bitten).unwrap());
    for (x, y) in corners { assert_eq!((pixel(&one, x, y)[3], pixel(&two, x, y)[3]), (255, 0)) }
    for picture in [&one, &two] {
        assert_eq!(pixel(picture, 100, 150), [192, 128, 64, 255]);
        assert_eq!(pixel(picture, 100, 1)[3], 255);
    }
    assert_eq!((round.corners(), bitten.corners().is_none()), (pplay_draw::Corners::circular(12.0), true));
    // Nine points are eighteen pixels.
    assert_eq!((pixel(&two, 16, 0)[3], pixel(&two, 19, 0)[3]), (0, 255));
}

#[test]
fn the_border_lies_inside_the_picture() {
    let folder = Folder::new();
    let pictures = Pictures::new(folder.0.clone(), gives(Some(poster("#000000"))));
    let cut = Cut { corner: 6.0, border: Some(Border { width: 2.0, tone: tone("#FFF3DC") }), ..cut(100.0, 150.0, 2.0) };
    let picture = get(&pictures, &address(), cut).unwrap();
    assert_eq!(pixel(&picture, 1, 150), [255, 243, 220, 255]);
    assert_eq!(pixel(&picture, 6, 150), [0, 0, 0, 255]);
    // It goes round the corner. Outside of that, the view cuts it off.
    assert_eq!(pixel(&picture, 5, 5), [255, 243, 220, 255]);
}

#[test]
fn a_dark_poster_has_an_edge_on_a_dark_page() {
    let folder = Folder::new();
    let pictures = Pictures::new(folder.0.clone(), gives(Some(poster("#000000"))));
    let (room, theme) = (size(100.0, 150.0), |name| Theme::new(name, None, None));
    let cut = Cut::poster(room, 2.0, &theme(ThemeName::Blackout));
    let picture = get(&pictures, &address(), cut).unwrap();
    let edge = pixel(&picture, 0, 150);
    assert!((20..=32).contains(&edge[0]) && edge[3] == 255, "{edge:?}");
    assert_eq!(pixel(&picture, 1, 150), [0, 0, 0, 255]);
    // Drive-in's frame is a thicker one, and Ticket stub's paper needs none.
    assert_eq!(Cut::poster(room, 2.0, &theme(ThemeName::Drivein)).border, theme(ThemeName::Drivein).poster_border);
    assert_eq!(Cut::poster(room, 2.0, &theme(ThemeName::Ticket)).border, None);
    let mut bolder = cut;
    bolder.border.as_mut().unwrap().tone.opacity = 0.2;
    assert_ne!(bolder.key(), cut.key());
    assert_ne!(bolder, cut);
}

#[test]
fn what_was_made_comes_back_without_asking() {
    let folder = Folder::new();
    let cuts = [cut(116.0, 174.0, 2.0).with_corner(8.0), Cut { notch: 9.0, ..cut(116.0, 174.0, 2.0) }, Cut { melts: true, ..cut(300.0, 200.0, 1.0) }];
    let first = Pictures::new(folder.0.clone(), gives(Some(poster("#2F6FB0"))));
    let made = cuts.map(|cut| get(&first, &address(), cut).unwrap());
    let tint = run_until(first.tint(&address())).unwrap();
    assert!(tint.blue > tint.red);
    // It writes a moment later.
    wait("nothing is kept", || stored(&folder) == cuts.len() && folder.0.join("tints.json").exists());
    let second = Pictures::new(folder.0.clone(), gives(None));
    assert_eq!(second.known_tint(Some(&address())), Some(tint));
    for (cut, made) in cuts.iter().zip(made) {
        let picture = get(&second, &address(), *cut).unwrap();
        assert_eq!((picture.width, picture.height), (made.width, made.height));
        for (x, y) in [(0, 0), (116, 100), (230, 170), (100, 190)] { is_near(pixel(&picture, x, y), pixel(&made, x, y)) }
    }
}

/// Bars on an empty picture of 800 by 300, in the place of letters.
fn lettering(tone: Tone, is_whole: bool) -> Bytes {
    let pixels: Vec<u8> = (0..800 * 300).flat_map(|at| {
        let (x, y) = (at % 800, at / 800);
        let is_there = is_whole || (100..200).contains(&y) && (200..600).contains(&x) && (x - 200) % 40 < 20;
        if is_there { [tone.red, tone.green, tone.blue, 255] } else { [0; 4] }
    }).collect();
    png(800, 300, &pixels)
}

#[test]
fn lettering_loses_the_empty_room_around_it_and_fills_its_box() {
    let folder = Folder::new();
    let pictures = Pictures::new(folder.0.clone(), gives(Some(lettering(tone("#E0B040"), false))));
    let logo = get(&pictures, &address(), Cut::logo(size(200.0, 150.0), 2.0)).unwrap();
    // The bars are 380 by 100.
    assert!(logo.width == 400 && (100..=112).contains(&logo.height), "{logo:?}");
    is_near(pixel(&logo, 12, 50), [224, 176, 64, 255]);
    assert_eq!(pixel(&logo, 32, 50)[3], 0);
    // It isn't made much larger than it is.
    let large = get(&pictures, &address(), Cut::logo(size(900.0, 900.0), 2.0)).unwrap();
    assert!((600..=630).contains(&large.width), "{large:?}");
    // On disk it keeps its opacity.
    wait("nothing is kept", || stored(&folder) == 2);
    let again = get(&Pictures::new(folder.0.clone(), gives(None)), &address(), Cut::logo(size(200.0, 150.0), 2.0)).unwrap();
    assert_eq!(again.pixels, logo.pixels);
}

#[test]
fn dark_lettering_turns_white() {
    let folder = Folder::new();
    let logo = get(&Pictures::new(folder.0.clone(), gives(Some(lettering(tone("#0E1628"), false)))), &address(), Cut::logo(size(200.0, 150.0), 2.0)).unwrap();
    assert_eq!(pixel(&logo, 12, 50), [255, 255, 255, 255]);
    assert_eq!(pixel(&logo, 32, 50)[3], 0);
}

#[test]
fn a_picture_with_a_background_is_no_lettering() {
    let cut = Cut::logo(size(200.0, 150.0), 2.0);
    for data in [lettering(Tone::BLACK, true), poster("#2F6FB0")] {
        let folder = Folder::new(); assert!(get(&Pictures::new(folder.0.clone(), gives(Some(data))), &address(), cut).is_none())
    }
    assert!(TitleLettering::look_at(&[0; 400], 10).is_none());
    assert!(TitleLettering::look_at(&[], 0).is_none());
}

#[test]
fn a_broken_answer_is_no_picture() {
    let folder = Folder::new();
    assert!(get(&Pictures::new(folder.0.clone(), gives(Some(Bytes::from_static(b"<html>")))), &address(), cut(10.0, 10.0, 1.0)).is_none());
    assert!(get(&Pictures::new(folder.0.clone(), gives(None)), &address(), cut(10.0, 10.0, 1.0)).is_none());
    assert!(run_until(Pictures::new(folder.0.clone(), gives(None)).tint(&address())).is_none());
}

#[test]
fn a_wide_picture_keeps_the_part_that_was_asked_for() {
    // The left half is red, the right one blue.
    let data = png(200, 100, &(0..200 * 100).flat_map(|at| if at % 200 < 100 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect::<Vec<u8>>());
    let middle = |x: f64| { let (width, _, pixels) = cut(50.0, 100.0, 1.0).with_anchor(point(x, 0.5)).make(&data).unwrap();
        pixels[((50 * width + 25) * 4) as usize..][..4].to_vec() };
    assert_eq!(middle(0.0), [255, 0, 0, 255]);
    assert_eq!(middle(1.0), [0, 0, 255, 255]);
    // A poster in the place of something wide shows what is below its upper edge.
    let wide = cut(200.0, 100.0, 1.0).with_anchor(point(0.5, 0.0));
    assert_eq!((wide.anchor_of(Size { w: 2.0, h: 3.0 }).y, wide.anchor_of(Size { w: 3.0, h: 2.0 }).y), (0.4, 0.0));
}

#[test]
fn the_themes_give_their_pictures_their_shapes() {
    let (cinema, daylight, room) = (Theme::new(ThemeName::Cinema, None, None), Theme::new(ThemeName::Daylight, None, None), size(100.0, 150.0));
    let cut = |shape, theme: &Theme| Cut::artwork(room, shape, 2.0, point(0.5, 0.0), theme);
    assert_eq!((cut(ArtShape::Poster, &cinema).corner, cut(ArtShape::Still, &cinema).corner, cut(ArtShape::SmallStill, &cinema).corner), (8.0, 10.0, 8.0));
    assert_eq!((cut(ArtShape::Card, &cinema).corner, cut(ArtShape::Card, &cinema).border, cut(ArtShape::Plain, &cinema).corner), (16.0, None, 0.0));
    assert!(cut(ArtShape::Melting, &cinema).melts && cut(ArtShape::Poster, &cinema).anchor.y == 0.0);
    assert_eq!(Cut::inside_of_poster(room, 2.0, &cinema).size, size(80.0, 104.0));
    assert_eq!(Cut::inside_of_poster(room, 2.0, &daylight).size, size(80.0, 130.0));
}

#[test]
fn what_nobody_looked_at_for_longest_goes_first() {
    let folder = Folder::new();
    let pictures = Pictures::new(folder.0.clone(), gives(None));
    std::fs::create_dir_all(&folder.0).unwrap();
    for age in 0..10u64 {
        std::fs::write(folder.0.join(format!("{age}.cut")), [0; 100]).unwrap();
        std::fs::File::options().append(true).open(folder.0.join(format!("{age}.cut"))).unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(age * 1000)).unwrap();
    }
    std::fs::write(folder.0.join("tints.json"), "{}").unwrap();
    pictures.tidy_to(800);
    wait("nothing goes", || stored(&folder) == 6);
    assert!(folder.0.join("5.cut").exists() && !folder.0.join("6.cut").exists() && folder.0.join("tints.json").exists());
}
