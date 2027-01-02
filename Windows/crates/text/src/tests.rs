use std::collections::HashMap;

use pplay_draw::text::{Cut, Face, Run};
use pplay_draw::{Color, point};
use skrifa::MetadataProvider;

use super::*;

macro_rules! font { ($name:literal) => { ($name, include_bytes!(concat!("../../../../App/Look/Fonts/", $name, ".ttf")) as &'static [u8]) }; }

const FONTS: [(&str, &[u8]); 8] = [
    font!("PPlayCinema-Regular"), font!("PPlayCinema-SemiBold"), font!("PPlayCinema-Bold"), font!("PPlayCinema-Title"), font!("PPlayBlackout-Regular"), font!("PPlayTicket-Title"),
    font!("PPlayDriveIn-Regular"), font!("PPlayDaylight-Medium"),
];

fn add_all() { for (name, data) in FONTS { add_font(name, data); } }

fn cinema(size: f64) -> Setting { add_all(); Setting { font: Font::named("PPlayCinema-Regular", size), ..Setting::default() } }

fn lay(text: &str, setting: &Setting, width: Option<f64>) -> Rc<Laid> { lay_out(&text.into(), setting, width, None, 2.0) }

/// The letters as one sees them, from what would be drawn: each line by itself, without spaces.
fn read(laid: &Laid, font: &str) -> Vec<String> {
    let data = FONTS.iter().find(|one| one.0 == font).unwrap().1;
    let letters: HashMap<u32, char> = skrifa::FontRef::new(data).unwrap().charmap().mappings().filter_map(|(code, glyph)| Some((glyph.to_u32(), char::from_u32(code)?))).collect();
    let mut all: Vec<(f32, f32, char)> = laid.runs.iter().flat_map(|run| run.glyphs.iter().map(|glyph| (glyph.y, glyph.x, letters.get(&glyph.id).copied().unwrap_or('?')))).collect();
    all.sort_by(|one, other| one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1)));
    let mut lines: Vec<(f32, String)> = vec![];
    for (y, _, letter) in all {
        match lines.last_mut() { Some(line) if (line.0 - y).abs() < 1.0 => line.1.push(letter), _ => lines.push((y, letter.to_string())) }
    }
    lines.into_iter().map(|line| line.1).collect()
}

const LONG: &str = "A retired stage magician and his estranged daughter cross the country in a stolen ambulance to win back the theatre he lost at cards.";

#[test]
fn a_line_is_as_high_as_the_font_says() {
    for (name, _) in FONTS {
        add_all();
        // The app's fonts are made so.
        if !name.ends_with("Title") { assert!((line_height(&Font::named(name, 17.0)) - 22.1).abs() < 0.03, "{name}: {}", line_height(&Font::named(name, 17.0))); }
    }
    let laid = lay("Continue watching", &cinema(17.0), None);
    // What is above the line's foot and what is below it are each a whole number of pixels, as on the Mac.
    assert_eq!(laid.size.h, 22.0);
    assert_eq!(laid.line_count, 1);
    assert!(laid.first_baseline > 12.0 && laid.first_baseline < 19.0);
    assert_eq!(lay("one\ntwo", &cinema(17.0), None).size.h, 44.0);
    let gap = Setting { line_gap: 4.0, ..cinema(17.0) };
    let two = lay("one\ntwo", &gap, None);
    assert_eq!(two.size.h, 48.0);
    assert!((two.last_baseline - two.first_baseline - 26.0).abs() < 0.03);
    assert_eq!(lay_out(&"one".into(), &cinema(17.0), None, None, 1.0).size.h, 22.0);
    // Two measured in pictures of the Mac app.
    assert_eq!([14.0, 16.0].map(|size| lay_out(&"one".into(), &cinema(size), None, None, 1.0).size.h), [18.0, 21.0]);
}

#[test]
fn nothing_has_no_size_and_a_place_kept_has() {
    assert_eq!(lay("", &cinema(17.0), None).size, Size::ZERO);
    let kept = Setting { lines: Some(2), keeps_lines: true, ..cinema(17.0) };
    assert_eq!(lay("", &kept, None).size.h, 44.0);
    assert_eq!(lay("One", &kept, None).size.h, 44.0);
    assert_eq!(lay("One", &kept, None).line_count, 1);
}

#[test]
fn words_go_on_lines() {
    let setting = cinema(15.0);
    let one = lay(LONG, &setting, None);
    assert_eq!(one.line_count, 1);
    assert!((one.size.w - width(LONG, &setting.font)).abs() <= 0.5);
    let laid = lay(LONG, &setting, Some(200.0));
    assert!(laid.line_count > 3 && !laid.is_cut);
    assert!(laid.size.w <= 200.0 && laid.size.w > 150.0);
    let lines = read(&laid, "PPlayCinema-Regular");
    assert_eq!(lines.len(), laid.line_count);
    assert_eq!(lines.concat(), LONG.replace(' ', ""));
    // Every line would have been too wide with the next word, and is a row of whole words.
    let mut words = LONG.split(' ').peekable();
    for (number, line) in lines.iter().enumerate() {
        let mut row = String::new();
        while row.replace(' ', "") != *line { if !row.is_empty() { row.push(' ') } row.push_str(words.next().unwrap()); }
        assert!(width(&row, &setting.font) <= 200.01);
        if number + 1 < lines.len() { assert!(width(&format!("{row} {}", words.peek().unwrap()), &setting.font) > 200.0); }
    }
    // The size that comes out is enough room for the same lines.
    assert_eq!(lay(LONG, &setting, Some(laid.size.w)).line_count, laid.line_count);
}

#[test]
fn a_word_that_is_too_wide_is_broken() {
    let setting = cinema(20.0);
    let laid = lay("Bundesverfassungsgericht", &setting, Some(100.0));
    assert!(laid.line_count >= 3 && laid.size.w <= 100.0);
    assert_eq!(read(&laid, "PPlayCinema-Regular").concat(), "Bundesverfassungsgericht");
    // Even without room for anything each letter gets its line, and it ends.
    assert_eq!(lay("abc", &setting, Some(0.0)).line_count, 3);
    assert_eq!(lay("abc", &setting, Some(-5.0)).line_count, 3);
}

#[test]
fn what_has_no_room_is_cut_off() {
    let setting = |lines, cut| Setting { lines: Some(lines), cut, ..cinema(15.0) };
    for lines in 1..=3 {
        let laid = lay(LONG, &setting(lines, Cut::Tail), Some(300.0));
        assert!(laid.is_cut && laid.line_count == lines && laid.size.w <= 300.0, "{:?}", laid.size);
        let seen = read(&laid, "PPlayCinema-Regular").concat();
        let kept = seen.strip_suffix('…').unwrap();
        assert!(LONG.replace(' ', "").starts_with(kept) && laid.size.w > 250.0);
    }
    let whole = LONG.replace(' ', "");
    let head = read(&lay(LONG, &setting(1, Cut::Head), Some(200.0)), "PPlayCinema-Regular").concat();
    assert!(head.starts_with('…') && whole.ends_with(head.trim_start_matches('…')) && head.len() > 20, "{head}");
    let middle = read(&lay(LONG, &setting(1, Cut::Middle), Some(200.0)), "PPlayCinema-Regular").concat();
    let (before, after) = middle.split_once('…').unwrap();
    assert!(whole.starts_with(before) && whole.ends_with(after) && before.len() > 8 && after.len() > 8, "{middle}");

    // A space before the sign goes.
    let all = lay("wide world", &setting(1, Cut::Tail), Some(width("wide w…", &setting(1, Cut::Tail).font) - 0.5));
    assert!((all.size.w - width("wide…", &setting(1, Cut::Tail).font)).abs() <= 0.5);
    // More paragraphs than lines.
    let first = lay("One\nTwo", &setting(1, Cut::Tail), None);
    assert!(first.is_cut);
    assert_eq!(read(&first, "PPlayCinema-Regular"), ["One…"]);
    // No room at all is not a fault.
    assert_eq!(read(&lay("abc def", &setting(1, Cut::Tail), Some(0.0)), "PPlayCinema-Regular"), ["…"]);
    for cut in [Cut::Head, Cut::Middle] { assert_eq!(lay("abc def", &setting(1, cut), Some(1.0)).line_count, 1); }
    assert!(!lay("fits", &setting(1, Cut::Tail), Some(300.0)).is_cut);
}

#[test]
fn a_limited_height_drops_lines() {
    let setting = cinema(17.0);
    let all = lay_out(&LONG.into(), &setting, Some(300.0), None, 2.0);
    assert!(all.line_count > 3);
    let some = lay_out(&LONG.into(), &setting, Some(300.0), Some(50.0), 2.0);
    assert_eq!((some.line_count, some.size.h, some.is_cut), (2, 44.0, true));
    let least = lay_out(&LONG.into(), &setting, Some(300.0), Some(3.0), 2.0);
    assert_eq!((least.line_count, least.is_cut), (1, true));
    assert!(!lay_out(&LONG.into(), &setting, Some(300.0), Some(all.size.h), 2.0).is_cut);
}

#[test]
fn it_gets_smaller_before_anything_is_cut() {
    let setting = Setting { lines: Some(1), least_scale: 0.6, ..cinema(20.0) };
    let wide = width("Continue watching", &setting.font);
    let full = lay("Continue watching", &setting, Some(wide + 1.0));
    assert_eq!(full.runs[0].size, 20.0);
    for part in [0.95, 0.8, 0.65] {
        let laid = lay("Continue watching", &setting, Some(wide * part));
        assert!(!laid.is_cut && laid.size.w <= wide * part + 0.5 && laid.size.w > wide * (part - 0.02), "{part}: {:?} of {wide}", laid.size);
        assert!((laid.runs[0].size as f64 / 20.0 - part).abs() < 0.0101);
        assert!((laid.size.h - 26.0 * laid.runs[0].size as f64 / 20.0).abs() < 0.6);
    }
    let cut = lay("Continue watching", &setting, Some(wide * 0.4));
    assert!(cut.is_cut && (cut.runs[0].size - 12.0).abs() < 1e-4 && cut.size.w <= wide * 0.4);
    // On two lines, and so that no word is broken.
    let two = lay("Extraordinary adventures", &Setting { lines: Some(2), ..setting.clone() }, Some(width("Extraordinary", &setting.font) * 0.9));
    assert_eq!((two.line_count, two.is_cut), (2, false));
    assert_eq!(read(&two, "PPlayCinema-Regular"), ["Extraordinary", "adventures"]);
    // For a height too.
    let low = lay_out(&"Low".into(), &setting, None, Some(20.0), 2.0);
    assert!(!low.is_cut && low.size.h <= 20.0 && low.runs[0].size > 14.5);
}

#[test]
fn lines_are_aligned_within_the_widest() {
    let left = |align| { let laid = lay("wide line\ni", &Setting { align, ..cinema(20.0) }, Some(500.0)); let last = *laid.runs[0].glyphs.last().unwrap(); (last.x as f64, laid.size.w) };
    let narrow = width("i", &cinema(20.0).font);
    assert!(left(H::Leading).0 < 1.0);
    let (center, all) = left(H::Center);
    assert!((center - (all - narrow) / 2.0).abs() < 0.01);
    let (right, all) = left(H::Trailing);
    assert!((right - (all - narrow)).abs() < 0.01);
}

use pplay_draw::H;

#[test]
fn capitals_and_tracking() {
    let capitals = Setting { capitals: true, ..cinema(20.0) };
    assert_eq!(read(&lay("Große Straße, привет", &capitals, None), "PPlayCinema-Regular").concat(), "GROSSESTRASSE,ПРИВЕТ".chars().filter(|letter| covers("PPlayCinema-Regular", &letter.to_string())).collect::<String>());
    let font = cinema(20.0).font;
    let apart = Font { tracking: 2.0, ..font.clone() };
    // No joined letters in either, so that only the room differs.
    assert!((width("Theatre", &apart) - width("Theatre", &font) - 14.0).abs() < 0.01);
}

#[test]
fn digits_of_one_width() {
    add_all();
    for (name, _) in FONTS {
        let font = Font { even_digits: true, ..Font::named(name, 24.0) };
        let one = width("1", &font);
        for digits in ["0", "4", "7", "8"] { assert!((width(digits, &font) - one).abs() < 0.001, "{name} {digits}"); }
        assert!((width("11:11:11", &font) - width("20:47:58", &font)).abs() < 0.01, "{name}: {} {}", width("11:11:11", &font), width("20:47:58", &font));
    }
}

#[test]
fn parts_have_their_own_look() {
    let setting = cinema(15.0);
    let red = Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };
    let words = Words::from(vec![
        Run { text: "12".into(), font: Some(Font::named("PPlayCinema-Bold", 40.0)), ..Run::default() },
        Run { text: " hours".into(), color: Some(red), underline: true, ..Run::default() },
        Run { text: " gone".into(), strike: true, ..Run::default() },
    ]);
    let laid = lay_out(&words, &setting, None, None, 2.0);
    assert_eq!(laid.runs.len(), 3);
    assert_eq!((laid.runs[0].size, laid.runs[1].size, laid.runs[1].color), (40.0, 15.0, Some(red)));
    // They stand on one line, which is as high as the largest.
    assert!(laid.runs.iter().all(|run| run.glyphs[0].y == laid.first_baseline as f32));
    assert_eq!(laid.size.h, 52.0);
    assert_eq!(laid.strokes.len(), 2);
    assert!(laid.strokes[0].y as f64 > laid.first_baseline && laid.strokes[0].color == Some(red));
    assert!((laid.strokes[1].y as f64) < laid.first_baseline);
    assert!((laid.strokes[0].width as f64 - width(" hours", &setting.font)).abs() < 0.1);
    // A smaller part on a line of its own makes it lower.
    let lines = Words::from(vec![Run { text: "12\n".into(), font: Some(Font::named("PPlayCinema-Bold", 40.0)), ..Run::default() }, Run { text: "hours".into(), ..Run::default() }]);
    assert_eq!(lay_out(&lines, &setting, None, None, 2.0).size.h, 71.5);
    // The sign for what is cut looks like what is beside it.
    let cut = lay_out(&words, &Setting { lines: Some(1), ..setting.clone() }, Some(laid.size.w - 10.0), None, 2.0);
    assert!(cut.is_cut && cut.runs.len() == 3);
    assert_eq!(cut.runs[2].color, None);
}

#[test]
fn the_same_again_costs_nothing_and_another_thread_has_the_fonts() {
    let setting = cinema(15.0);
    let (one, two) = (lay(LONG, &setting, Some(200.0)), lay(&format!("{LONG}"), &setting, Some(200.0)));
    assert!(Rc::ptr_eq(&one, &two));
    assert!(!Rc::ptr_eq(&one, &lay(LONG, &setting, Some(201.0))));
    assert!(Rc::ptr_eq(&lay(LONG, &setting, None), &lay(LONG, &setting, Some(f64::INFINITY))));
    let size = one.size;
    std::thread::spawn(move || assert_eq!(lay(LONG, &cinema(15.0), Some(200.0)).size, size)).join().unwrap();
}

#[test]
fn a_font_that_comes_late_is_used() {
    let setting = Setting { font: Font::named("Late", 20.0), ..Setting::default() };
    let before = lay("Hello", &setting, None);
    add_font("Late", FONTS[5].1);
    let after = lay("Hello", &setting, None);
    assert_eq!(read(&after, "PPlayTicket-Title"), ["Hello"]);
    assert!(!Rc::ptr_eq(&before, &after));
    add_font("Broken", b"this is no font");
    lay("Hello", &Setting { font: Font::named("Broken", 20.0), ..Setting::default() }, None);
}

#[test]
fn titles_know_which_letters_they_have() {
    add_all();
    assert!(covers("PPlayCinema-Title", "The Godfather: Part II – 1974!"));
    assert!(covers("PPlayCinema-Title", "Amélie"));
    assert!(covers("PPlayCinema-Title", "Ame\u{301}lie"));
    assert!(!covers("PPlayCinema-Title", "千と千尋の神隠し"));
    assert!(covers("nobody", "千と千尋の神隠し"));
}

#[test]
fn letters_of_other_scripts_come_from_the_system() {
    let setting = cinema(17.0);
    for text in ["千と千尋の神隠し", "기생충", "霸王别姬", "Сталкер", "Ελληνικά", "★ 8.1", "مرحبا"] {
        let is_there = with(|state| text.chars().all(|letter| letter.is_whitespace() || state.fonts.has_any(letter) || state.fonts.named("PPlayCinema-Regular").is_some_and(|own| state.fonts.get(own).has(letter))));
        if !is_there { eprintln!("No font for {text} here"); continue }
        let laid = lay(text, &setting, None);
        assert!(laid.runs.iter().all(|run| run.glyphs.iter().all(|glyph| glyph.id != 0)), "{text}");
        // As high as if they were the app's own.
        assert_eq!(laid.size.h, 22.0, "{text}");
        assert!(laid.size.w > 20.0);
        let mixed = lay(&format!("Film {text}"), &setting, None);
        assert!(mixed.runs.iter().all(|run| run.glyphs.iter().all(|glyph| glyph.id != 0)));
    }
    // Japanese breaks between its signs.
    let laid = lay("千と千尋の神隠し", &setting, Some(60.0));
    assert!(laid.line_count >= 2);
}

#[test]
fn the_systems_own_fonts() {
    for face in [Face::System { weight: 400, width: 100 }, Face::System { weight: 900, width: 75 }, Face::System { weight: 800, width: 125 }, Face::Mono { weight: 400 }] {
        let setting = Setting { font: Font { face, ..Font::default() }, ..Setting::default() };
        let laid = lay("Hamburg 123", &setting, None);
        assert!(laid.size.w > 30.0 && laid.size.h > 15.0);
    }
    let mono = Font { face: Face::Mono { weight: 400 }, ..Font::default() };
    assert!((width("iii", &mono) - width("WWW", &mono)).abs() < 0.01);
    let leaning = lay("Hi", &Setting { font: Font { italic: true, ..cinema(20.0).font }, ..Setting::default() }, None);
    assert!(leaning.runs[0].leans > 5.0 && leaning.runs[0].bolder == 0.0);
}

#[test]
fn carets_in_plain_text() {
    let setting = cinema(17.0);
    let text = "Hello wide world";
    let places = carets(&text.into(), &setting, None, None, 2.0);
    for index in 0..=text.len() {
        let caret = places.caret(index);
        // Kerning with the letter after it aside.
        assert!((caret.x - width(&text[..index], &setting.font)).abs() < 1.5, "{index}");
        assert_eq!(places.index(point(caret.x, 5.0)), index);
        assert!((caret.h - 22.0).abs() < 0.03);
    }
    assert_eq!(places.index(point(-50.0, -50.0)), 0);
    assert_eq!(places.index(point(5000.0, 5000.0)), text.len());
    assert_eq!((places.next(0), places.next(15), places.next(16), places.previous(1), places.previous(0)), (1, 16, 16, 0, 0));
    assert_eq!((places.next_word(0), places.next_word(6), places.next_word(11)), (6, 11, 16));
    assert_eq!((places.previous_word(16), places.previous_word(11), places.previous_word(8), places.previous_word(0)), (11, 6, 6, 0));
    assert_eq!((places.word(8), places.word(5), places.word(16)), (6..10, 5..6, 11..16));
    let boxes = places.rects(0..5);
    assert_eq!(boxes.len(), 1);
    assert!((boxes[0].w - places.caret(5).x).abs() < 0.01 && boxes[0].x == 0.0);
    assert!(places.rects(3..3).is_empty());
}

#[test]
fn carets_on_several_lines() {
    let setting = cinema(17.0);
    let text = "one\n\ntwo words here";
    let places = carets(&text.into(), &setting, Some(width("two words", &setting.font) + 1.0), None, 2.0);
    assert_eq!(places.line_count(), 4);
    assert_eq!((places.caret(3).y, places.caret(4).x), (0.0, 0.0));
    assert!(places.caret(4).y > 20.0 && places.caret(5).y > 40.0 && places.caret(15).y > 60.0);
    assert_eq!((places.next(3), places.next(4), places.previous(5), places.previous(4), places.next(2)), (4, 5, 4, 3, 3));
    assert_eq!((places.line(0), places.line(4), places.line(7), places.line(16)), (0..3, 4..4, 5..14, 15..19));
    assert_eq!(places.rects(0..text.len()).len(), 3);
    // A click far right of the third line stays on it.
    assert_eq!(places.index(point(900.0, 50.0)), 14);
    assert_eq!(carets(&"a\n".into(), &setting, None, None, 2.0).caret(2).x, 0.0);
    let nothing = carets(&"".into(), &setting, None, None, 2.0);
    assert!((nothing.caret(0).h - 22.0).abs() < 0.03);
    assert_eq!((nothing.index(point(5.0, 5.0)), nothing.next(0), nothing.previous(0), nothing.word(0)), (0, 0, 0, 0..0));
}

#[test]
fn a_letter_of_several_signs_is_one() {
    let setting = cinema(17.0);
    let text = "e\u{301}👨‍👩‍👧x";
    let places = carets(&text.into(), &setting, None, None, 2.0);
    assert_eq!(places.next(0), 3);
    assert_eq!(places.next(3), text.len() - 1);
    assert_eq!(places.previous(text.len() - 1), 3);
    // With capitals the places are still those of the words that came in.
    let capitals = Setting { capitals: true, ..setting };
    let places = carets(&"Maß x".into(), &capitals, None, None, 2.0);
    assert_eq!((places.next(2), places.next(4), places.next_word(0)), (4, 5, 5));
    assert!((places.caret(4).x - width("MASS", &capitals.font)).abs() < 1.5);
}

#[test]
fn what_is_read_to_the_left() {
    let setting = cinema(17.0);
    let text = "שלום abc 12";
    let laid = lay(text, &setting, None);
    if laid.runs.iter().any(|run| run.glyphs.iter().any(|glyph| glyph.id == 0)) { return eprintln!("No Hebrew font here") }
    let places = carets(&text.into(), &setting, None, None, 2.0);
    // The first letter is at the right, and the Latin word goes its own way.
    assert!((places.caret(0).x - laid.size.w).abs() < 1.0);
    assert!(places.caret(2).x < places.caret(0).x);
    assert!(places.caret(9).x < places.caret(10).x);
    assert!(places.caret(11).x < places.caret(2).x);
    let all: f64 = places.rects(0..text.len()).iter().map(|area| area.w).sum();
    assert!((all - laid.size.w).abs() < 1.0);
    for lines in [1, 2] { assert!(lay(&text.repeat(5), &Setting { lines: Some(lines), ..setting.clone() }, Some(150.0)).size.w <= 150.0); }
}

#[test]
fn letters_as_pixels() {
    let laid = lay("H", &cinema(40.0), None);
    let (run, glyph) = (&laid.runs[0], laid.runs[0].glyphs[0].id);
    let mask = glyph::raster(&run.font, glyph, 40.0, 0, 0.0, 0.0).unwrap();
    assert!(!mask.is_colored && mask.data.len() == (mask.width * mask.height) as usize);
    // It stands on its foot.
    assert_eq!(mask.top, mask.height as i32);
    assert!(mask.data.contains(&255));
    let ink = |shift, bolder| glyph::raster(&run.font, glyph, 40.0, shift, bolder, 0.0).unwrap().data.iter().map(|&byte| byte as f64 / 255.0).sum::<f64>();
    assert!((ink(0, 0.0) - ink(2, 0.0)).abs() < 1.0);
    let path = glyph::outline(&run.font, glyph, 40.0, 0.0, 0.0).unwrap();
    let area = path.bounds();
    assert!(area.max_y().abs() < 0.5 && (area.h - mask.height as f64).abs() < 1.5 && (area.x - mask.left as f64).abs() < 1.5);
    let bold = glyph::outline(&run.font, glyph, 40.0, 2.0, 0.0).unwrap().bounds();
    assert!((bold.w - area.w - 2.0).abs() < 0.05 && ink(0, 2.0) > ink(0, 0.0) * 1.2, "{bold:?} {area:?}");
    let leaning = glyph::outline(&run.font, glyph, 40.0, 0.0, 14.0).unwrap().bounds();
    assert!(leaning.max_x() > area.max_x() + 5.0 && (leaning.x - area.x).abs() < 0.5);
    let space = with(|state| state.fonts.named("PPlayCinema-Regular").map(|own| state.fonts.get(own).file.clone())).unwrap();
    assert!(glyph::raster(&space, 999_999, 40.0, 0, 0.0, 0.0).is_none() && glyph::raster(&space, glyph, 0.0, 0, 0.0, 0.0).is_none() && glyph::raster(&space, glyph, f32::NAN, 0, 0.0, 0.0).is_none());
}

#[test]
fn emoji_have_colours() {
    let laid = lay("🍿", &cinema(20.0), None);
    let run = &laid.runs[0];
    if !run.is_colored { return eprintln!("No emoji here") }
    assert_eq!(laid.size.h, 26.0);
    for (size, shift) in [(20.0, 0), (40.0, 3), (200.0, 1)] {
        let mask = glyph::raster(&run.font, run.glyphs[0].id, size, shift, 0.0, 0.0).unwrap();
        assert!(mask.is_colored && mask.data.len() == (mask.width * mask.height * 4) as usize);
        // The popcorn is narrower in Windows' own font than in the one on Linux.
        assert!(mask.width as f32 > size * 0.6 && (mask.width as f32) < size * 1.5, "{} at {size}", mask.width);
        assert!(mask.data.chunks_exact(4).all(|pixel| pixel[..3].iter().all(|&part| part <= pixel[3])));
        assert!(mask.data.chunks_exact(4).any(|pixel| pixel[3] == 255 && pixel[0].abs_diff(pixel[2]) > 40));
    }
}

#[test]
fn nothing_strange_is_a_fault() {
    let setting = cinema(17.0);
    for text in ["\n", "\r\n\r\n", " ", "   \n  ", "\u{200D}", "\u{0}\u{7}\t", "a\u{2028}b", "\u{FE0F}", "🇩🇪🇩", "\u{202E}abc", "\u{301}", "a\u{AD}b", &"ab ".repeat(3000)] {
        for width in [None, Some(0.0), Some(40.0), Some(f64::NAN)] {
            for lines in [None, Some(0), Some(1), Some(2)] {
                for cut in [Cut::Head, Cut::Middle, Cut::Tail] {
                    let setting = Setting { lines, cut, least_scale: 0.5, ..setting.clone() };
                    let laid = lay_out(&text.into(), &setting, width, Some(100.0), 2.0);
                    assert!(laid.size.w.is_finite() && laid.size.h.is_finite());
                }
            }
            let places = carets(&text.into(), &setting, width, None, 2.0);
            let (mut index, mut count) = (0, 0);
            while index < text.len() { let next = places.next(index); assert!(next > index && text.is_char_boundary(next)); index = next; count += 1; }
            while index > 0 { let next = places.previous(index); assert!(next < index && text.is_char_boundary(next), "{text:?} {index} {next}"); index = next; count -= 1; }
            assert_eq!(count, 0, "{text:?}");
            places.rects(0..text.len());
        }
    }
    for size in [0.0, -3.0, f64::NAN] { lay("abc", &cinema(size), Some(20.0)); }
}
