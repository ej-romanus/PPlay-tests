use pplay_reel::dolby::layers;
use pplay_reel::{Fields, Frame, Pixels, Seconds};

use crate::clips::{Clip, Whole, clip, worked};
use crate::{PictureWish, Pictures, Way, before};

fn processor() -> PictureWish { PictureWish { uses_card: false, ..PictureWish::default() } }

/// Everything of a film from one packet on.
fn all(pictures: &mut Pictures, film: &Whole, places: impl Iterator<Item = usize>, serial: u32) -> Vec<Frame> {
    let mut frames = Vec::new();
    for place in places { pictures.give(Some(film.packet(place, serial))).unwrap(); while let Some(frame) = pictures.take().unwrap() { frames.push(frame) } }
    pictures.give(None).unwrap();
    while let Some(frame) = pictures.take().unwrap() { frames.push(frame) }
    frames
}
fn dots(frame: &Frame) -> Vec<u8> {
    #[allow(irrefutable_let_patterns)]
    let Pixels::Memory(planes) = &frame.pixels else { return Vec::new() };
    let wide = if planes.layout.bits > 8 { 2 } else { 1 };
    planes.planes.iter().flat_map(|plane| (0..plane.height as isize).flat_map(move |y| unsafe { std::slice::from_raw_parts(plane.bytes.offset(y * plane.stride), plane.width as usize * wide) })).copied().collect()
}
fn times(frames: &[Frame]) -> Vec<i64> { frames.iter().map(|frame| (frame.at * 1000.0).round() as i64).collect() }

fn moving(name: &str, seconds: u32, encoder: &str) -> Option<Clip> { clip(name, &format!("-f lavfi -i testsrc2=s=320x180:r=24:d={seconds} {encoder}")) }

#[test]
fn every_codec_gives_every_picture() {
    for (name, encoder) in [
        ("a.mkv", "-c:v libx264 -preset fast"), ("b.mkv", "-c:v libx264 -pix_fmt yuv420p10le"), ("c.mkv", "-c:v libx264 -pix_fmt yuv444p -qp 0"), ("d.mkv", "-c:v libx265 -pix_fmt yuv420p10le -x265-params log-level=none"),
        ("e.mkv", "-c:v libx265 -pix_fmt yuv422p12le -x265-params log-level=none"), ("f.mkv", "-c:v libx265 -pix_fmt yuv444p10le -x265-params log-level=none"), ("g.mkv", "-c:v libvpx -b:v 1M"), ("h.mkv", "-c:v libvpx-vp9 -b:v 1M -cpu-used 8"),
        ("j.ts", "-c:v mpeg2video -b:v 2M -bf 2"), ("k.avi", "-c:v mpeg4 -bf 2"), ("l.mov", "-c:v prores_ks"), ("m.avi", "-c:v mjpeg -pix_fmt yuvj420p"), ("n.mkv", "-c:v ffv1 -pix_fmt bgr0"), ("o.mov", "-c:v rawvideo -pix_fmt uyvy422"),
        ("p.mkv", "-c:v libaom-av1 -cpu-used 8 -b:v 500k"), ("q.avi", "-c:v msmpeg4v2"), ("r.ogv", "-c:v libtheora"), ("s.mov", "-c:v png"),
    ] {
        let Some(clip) = moving(name, 1, encoder) else { return };
        let film = Whole::open(&clip.file);
        let mut pictures = Pictures::open(&film.streams[0], None, processor()).unwrap();
        let frames = all(&mut pictures, &film, film.of(0), 0);
        assert_eq!(frames.len(), 24, "{encoder}");
        assert!(frames.windows(2).all(|two| (two[1].at - two[0].at - 1.0 / 24.0).abs() < 0.002), "{encoder}: {:?}", times(&frames));
        assert!(frames[0].at.abs() < 0.05 && frames.iter().all(|frame| frame.size == (320, 180) && (frame.length - 1.0 / 24.0).abs() < 0.002), "{encoder}");
        assert!(frames[0].is_key);
    }
}

#[test]
fn a_jump_gives_the_picture_that_shows_there() {
    for encoder in ["-c:v libx264 -g 48 -bf 3", "-c:v libx265 -pix_fmt yuv420p10le -x265-params log-level=none:keyint=48:b-pyramid=1", "-c:v libx265 -x265-params log-level=none:keyint=48:temporal-layers=3:bframes=7", "-c:v libvpx-vp9 -cpu-used 8 -g 48",
        "-c:v mpeg2video -g 48 -bf 2 -b:v 3M"] {
        let Some(clip) = moving("a.mkv", 6, encoder) else { return };
        let film = Whole::open(&clip.file);
        let mut pictures = Pictures::open(&film.streams[0], None, processor()).unwrap();
        let whole = all(&mut pictures, &film, film.of(0), 0);
        for (serial, place) in [(1, 100), (2, 0), (3, 48), (4, 47), (5, 143), (6, 95)] {
            // Right on it, between two, and the one before.
            for (goal, wanted) in [(whole[place].at, place), (whole[place].at + 0.02, place), (before(whole[place].at), place.saturating_sub(1))] {
                let from = film.key_before(0, goal);
                // Whether somebody says that there was a jump or not.
                if serial % 2 == 0 { pictures.clear() }
                pictures.skip_until(Some(goal));
                let found = all(&mut pictures, &film, film.of(0).filter(|at| *at >= from), serial * 10 + place as u32);
                assert_eq!(times(&found), times(&whole[wanted..]), "{encoder}, {place}, {goal}");
                assert!(found.iter().zip(&whole[wanted..]).all(|(a, b)| dots(a) == dots(b)), "{encoder}: others were needed for what was left out");
            }
        }
        // After the last one it stays.
        pictures.clear();
        pictures.skip_until(Some(7.0));
        let found = all(&mut pictures, &film, film.of(0).filter(|at| *at >= film.key_before(0, 7.0)), 99);
        assert_eq!(times(&found), times(&whole[143..]));
    }
}

#[test]
fn pictures_before_one_are_there_for_going_back() {
    let Some(clip) = moving("a.mkv", 4, "-c:v libx264 -g 48 -bf 3") else { return };
    let film = Whole::open(&clip.file);
    let mut pictures = Pictures::open(&film.streams[0], None, processor()).unwrap();
    let whole = all(&mut pictures, &film, film.of(0), 0);
    pictures.clear();
    pictures.keep_skipped(4);
    pictures.skip_until(Some(before(whole[70].at)));
    let found = all(&mut pictures, &film, film.of(0).filter(|at| *at >= 48), 1);
    assert_eq!(times(&found)[0], times(&whole)[69]);
    let back: Vec<Frame> = std::iter::from_fn(|| pictures.skipped()).collect();
    assert_eq!(times(&back), [68, 67, 66, 65].map(|place| times(&whole)[place]));
    assert!(dots(&back[0]) == dots(&whole[68]));
}

#[test]
fn the_processor_goes_on_where_the_card_stopped() {
    for encoder in ["-c:v libx264 -g 30 -bf 3", "-c:v libx265 -x265-params log-level=none:keyint=30"] {
        let Some(clip) = moving("a.mkv", 5, encoder) else { return };
        let film = Whole::open(&clip.file);
        let mut pictures = Pictures::open(&film.streams[0], None, processor()).unwrap();
        let whole = all(&mut pictures, &film, film.of(0), 0);
        for count in [0, 1, 29, 30, 31, 33, 77, 119] {
            let mut pictures = Pictures::open(&film.streams[0], None, processor()).unwrap();
            pictures.main.pretends = Some(count);
            assert!(pictures.is_on_card());
            let found = all(&mut pictures, &film, film.of(0), 0);
            assert!(!pictures.is_on_card() && pictures.news().is_some() && pictures.news().is_none());
            assert!(matches!(pictures.way(), Way::Processor { .. }));
            assert_eq!(times(&found), times(&whole), "{encoder} after {count}");
            assert!(found.iter().zip(&whole).all(|(a, b)| dots(a) == dots(b)), "{encoder} after {count}");
        }
        // And after a jump.
        let mut pictures = Pictures::open(&film.streams[0], None, processor()).unwrap();
        pictures.main.pretends = Some(20);
        pictures.skip_until(Some(whole[75].at));
        let found = all(&mut pictures, &film, film.of(0).filter(|at| *at >= film.key_before(0, whole[75].at)), 3);
        assert_eq!(times(&found), times(&whole[75..]));
    }
}

#[test]
fn broken_packets_cost_only_what_they_break() {
    let Some(clip) = moving("a.mkv", 4, "-c:v libx264 -g 24 -bf 2") else { return };
    let film = Whole::open(&clip.file);
    let mut pictures = Pictures::open(&film.streams[0], None, processor()).unwrap();
    let mut frames: Vec<Frame> = Vec::new();
    let mut random = 7u32;
    for place in film.of(0) {
        let mut packet = film.packet(place, 0);
        if (30..40).contains(&place) { for byte in packet.data.bytes_mut().unwrap() { random = random.wrapping_mul(1664525).wrapping_add(1013904223); *byte ^= (random >> 24) as u8 } }
        if place == 50 { packet.data.shorten(5) }
        pictures.give(Some(packet)).unwrap();
        while let Some(frame) = pictures.take().unwrap() { frames.push(frame) }
    }
    pictures.give(None).unwrap();
    while let Some(frame) = pictures.take().unwrap() { frames.push(frame) }
    assert!(frames.windows(2).all(|two| two[1].at > two[0].at));
    assert!(frames.len() > 75 && frames.iter().filter(|frame| frame.at >= 2.99).count() == 24, "{}", frames.len());
}

#[test]
fn what_films_say_arrives() {
    let hdr = "-f lavfi -i testsrc2=s=640x360:r=24:d=1 -c:v libx265 -pix_fmt yuv420p10le -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc -chroma_sample_location topleft -x265-params \
        log-level=none:hdr10=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:chromaloc=2:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,50):max-cll=1200,300";
    let Some(made) = clip("a.mkv", hdr) else { return };
    let film = Whole::open(&made.file);
    let frames = all(&mut Pictures::open(&film.streams[0], None, processor()).unwrap(), &film, film.of(0), 0);
    let first = &frames[0];
    assert_eq!(format!("{:?}", first.colour), "Colour { matrix: Bt2020, primaries: Bt2020, transfer: Pq, is_full: false, place: TopLeft }");
    assert_eq!((first.light.mastering_most, first.light.mastering_least, first.light.content_most, first.light.content_average), (1000.0, 0.005, 1200.0, 300.0));
    assert_eq!(first.light.mastering_colours.unwrap()[0], [0.68, 0.32]);
    assert!(first.dolby.is_none() && first.plus.is_none());

    let clip = clip("b.mkv", "-f lavfi -i testsrc2=s=720x576:r=50:d=1 -vf interlace=scan=tff,setsar=16/11 -c:v mpeg2video -flags +ilme+ildct -b:v 4M").unwrap();
    let film = Whole::open(&clip.file);
    let frames = all(&mut Pictures::open(&film.streams[0], None, processor()).unwrap(), &film, film.of(0), 0);
    assert!(frames.len() == 25 && frames.iter().all(|frame| frame.fields == Fields::TopFirst && (frame.dot - 64.0 / 45.0).abs() < 1e-6));
    assert_eq!(format!("{:?}", frames[0].colour), "Colour { matrix: Bt601, primaries: Bt601_625, transfer: Bt709, is_full: false, place: Left }");
}

/// Two layers as a 4K Blu-ray has them: the second one in units of their own, in the same packets. As `scripts/converter-tests` makes them.
#[test]
fn both_layers_come_together() {
    // The same pattern in both, so that the packets of one belong to those of the other.
    let encoder = "-c:v libx265 -pix_fmt yuv420p10le -x265-params log-level=none:keyint=24:scenecut=0:b-adapt=0:repeat-headers=1:bframes=3";
    let (Some(first), Some(other)) = (clip("a.mkv", &format!("-f lavfi -i testsrc2=s=320x192:r=24:d=3 {encoder}")), clip("b.mkv", &format!("-f lavfi -i testsrc2=s=160x96:r=24:d=3 {encoder}"))) else { return };
    let (one, two) = (Whole::open(&first.file), Whole::open(&other.file));
    for (slope, is_mel) in [(0.01, false), (0.0, true)] {
        let unit = crate::dolby::tests::film(slope, is_mel).unit();
        let mut film = Whole { streams: one.streams.clone(), packets: Vec::new() };
        for (first, second) in one.packets.iter().zip(&two.packets) {
            assert_eq!(first.1, second.1);
            let mut bytes = first.4.bytes().to_vec();
            let mut put = |head: &[u8], unit: &[u8]| { bytes.extend(((head.len() + unit.len()) as u32).to_be_bytes()); bytes.extend(head); bytes.extend(unit) };
            let mut rest = second.4.bytes();
            while let Some((size, next)) = rest.split_first_chunk::<4>() { let (unit, next) = next.split_at(u32::from_be_bytes(*size) as usize); put(&[0x7e, 1], unit); rest = next }
            put(&[], &unit);
            let mut packet = pplay_reel::ff::Packet::from_bytes(&bytes);
            (packet.raw_mut().pts, packet.raw_mut().dts, packet.raw_mut().duration, packet.raw_mut().flags) = (first.4.raw().pts, first.4.raw().dts, first.4.raw().duration, first.4.raw().flags);
            film.packets.push((0, first.1, first.2, first.3, packet));
        }
        let mut wish = processor();
        let alone = all(&mut Pictures::open(&film.streams[0], None, PictureWish { adds_layer: false, ..wish.clone() }).unwrap(), &film, film.of(0), 0);
        assert!(alone.len() == 72 && alone.iter().all(|frame| frame.layer.is_none()));
        let dolby = alone[0].dolby.as_ref().unwrap();
        crate::dolby::tests::is_like_theirs(dolby, &unit);
        assert_eq!(dolby.mapping.layer.is_some(), !is_mel);
        assert!(alone.windows(2).all(|two| std::sync::Arc::ptr_eq(&two[0].dolby.as_ref().unwrap().mapping, &two[1].dolby.as_ref().unwrap().mapping)));
        assert!(layers::Tables::new(&dolby.mapping, false).is_some());
        // This file has no word about Dolby Vision.
        wish.adds_layer = true;
        let mut pictures = Pictures::open(&film.streams[0], None, wish).unwrap();
        pictures.expects_layer();
        let whole = all(&mut pictures, &film, film.of(0), 0);
        assert_eq!(times(&whole), times(&alone));
        assert_eq!(pictures.adds_layer(), !is_mel, "{:?}", pictures.news());
        assert!(whole.iter().all(|frame| frame.layer.is_some() != is_mel), "{}", whole.iter().filter(|frame| frame.layer.is_some()).count());
        if is_mel { continue }
        assert!(whole.iter().all(|frame| frame.layer.as_ref().is_some_and(|layer| layer.size == (160, 96) && (layer.at - frame.at).abs() < 0.001)));
        // It is the second film, picture by picture.
        let alone = Whole::open(&other.file);
        let alone = all(&mut Pictures::open(&alone.streams[0], None, processor()).unwrap(), &alone, alone.of(0), 0);
        assert!(whole.iter().zip(&alone).all(|(frame, alone)| dots(frame.layer.as_ref().unwrap()) == dots(alone)));
        // And after a jump, and when the card stops.
        for stops in [None, Some(5)] {
            pictures.clear();
            pictures.main.pretends = stops;
            pictures.skip_until(Some(whole[40].at));
            let found = all(&mut pictures, &film, film.of(0).filter(|at| *at >= film.key_before(0, whole[40].at)), 1);
            assert_eq!(times(&found), times(&whole[40..]), "{stops:?}");
            assert!(found.iter().zip(&whole[40..]).all(|(a, b)| dots(a.layer.as_ref().unwrap()) == dots(b.layer.as_ref().unwrap())));
        }
    }
}
/// Not a test of right or wrong: how fast it is here. `cargo test --release -p pplay-decode speed -- --ignored --nocapture`
#[test] #[ignore]
fn speed() {
    for (size, rate) in [("1920x1080", 24), ("3840x2160", 24)] {
        let Some(clip) = clip("a.mkv", &format!("-f lavfi -i testsrc2=s={size}:r={rate}:d=10,noise=alls=12:allf=t -c:v libx265 -preset ultrafast -crf 24 -pix_fmt yuv420p10le -x265-params log-level=none:keyint=48:bframes=3")) else { return };
        let film = Whole::open(&clip.file);
        let bytes: usize = film.packets.iter().map(|one| one.4.bytes().len()).sum();
        let mut pictures = Pictures::open(&film.streams[0], None, processor()).unwrap();
        let (began, before) = (std::time::Instant::now(), worked());
        let mut count = 0;
        for place in film.of(0) { pictures.give(Some(film.packet(place, 0))).unwrap(); while pictures.take().unwrap().is_some() { count += 1 } }
        pictures.give(None).unwrap();
        while pictures.take().unwrap().is_some() { count += 1 }
        println!("{size} HEVC 10 bit, {:.0} Mbit/s, {:?}: {:.0} pictures a second, and {:.0} for each core that does nothing else", bytes as f64 * 8e-6 / 10.0, pictures.way(),
            f64::from(count) / began.elapsed().as_secs_f64(), f64::from(count) / (worked() - before));
        let whole: Seconds = 9.9;
        for goal in [whole, 8.02] {
            let from = film.key_before(0, goal);
            let began = std::time::Instant::now();
            pictures.clear();
            pictures.skip_until(Some(goal));
            let mut given = 0;
            let first = 'found: { for place in film.of(0).filter(|at| *at >= from) { pictures.give(Some(film.packet(place, 1))).unwrap(); given += 1; if let Some(frame) = pictures.take().unwrap() { break 'found Some(frame) } } pictures.give(None).unwrap(); pictures.take().unwrap() };
            println!("  a jump to {goal}: {:.0} ms with {given} packets, at {:.3}", began.elapsed().as_secs_f64() * 1000.0, first.unwrap().at);
        }
    }
}
