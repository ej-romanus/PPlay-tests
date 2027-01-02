//! The cases of Tests/SubtitleTests.mm, and what this player has besides.

use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use pplay_reel::ff::{self, Parameters, ffi, ffi::AVCodecID};

use crate::ass::Library;
use crate::files::{self, File};
use crate::look::{Force, Look, Part as Order};
use crate::pictures::Pictures;
use crate::track::{Drawn, Frame, Plain, Track};
use crate::*;

// Help

/// Where the system has no fonts of its own, as in most Wines, PPLAY_FONTS says where some are. DejaVu Sans has to be among them.
fn folders() -> Vec<std::path::PathBuf> { std::env::var_os("PPLAY_FONTS").map(Into::into).into_iter().collect() }
fn library() -> Rc<Library> {
    let library = Library::new().unwrap();
    for file in folders().iter().flat_map(std::fs::read_dir).flatten()
        .flatten() { library.add_font(&file.file_name().to_string_lossy(), &std::fs::read(file.path()).unwrap()) }
    library
}

fn style() -> Style { Style { font: "DejaVu Sans".into(), ..Style::default() } }
fn look(change: impl FnOnce(&mut Look)) -> Look {
    let style = Style { colour: 0xFFFFFFFF, edge_colour: 0xFF, back_colour: 0, edge: 2.0, shadow: 0.0, ..style() };
    let mut look = Look { style, part: Order::Alone, other: 1.0, is_old: false, force: Force::No };
    change(&mut look);
    look
}
const WHOLE: Frame = Frame { w: 1920, h: 1080, top: 0, bottom: 0, left: 0, right: 0, film: (1920, 1080) };
const PLAIN: Plain = Plain { is_plain: false, is_quiet: false };
const QUIET: Plain = Plain { is_plain: false, is_quiet: true };

fn of_file(file: &File, plain: Plain, look: &Look) -> Track {
    let mut track = Track::open(file.codec, 0, file.setup.as_ref(), plain, look, &library()).unwrap();
    for line in &file.lines { track.add(line.packet.bytes(), line.start, line.length, line.key); }
    track.set_frame(WHOLE);
    track
}
fn read(text: &[u8], name: &str, plain: Plain, look: &Look) -> Track { of_file(&files::read(text, name, None).unwrap(), plain, look) }
fn plain_track(codec: u32, plain: Plain) -> Track {
    Track::open(codec, 0, None, plain, &look(|_| {}), &library()).unwrap()
}
fn lines(track: &Track) -> Vec<String> { track.lines().iter().map(|line| String::from_utf8(line.text.to_vec()).unwrap()).collect() }

#[derive(Clone, Copy, Debug)]
struct Rect { x: f64, y: f64, w: f64, h: f64 }
fn rects(drawn: &Drawn) -> Vec<Rect> { drawn.parts.iter().map(|part| { let b = part.bounds().map(f64::from);
    Rect { x: b[0], y: b[1], w: b[2] - b[0], h: b[3] - b[1] } }).collect() }
fn is_same(a: &Drawn, b: &Drawn) -> bool { a.parts.len() == b.parts.len() && a.parts.iter().zip(&b.parts)
    .all(|(a, b)| Arc::ptr_eq(&a.page, &b.page) && a.patches == b.patches) }
fn near(a: f64, b: f64, by: f64) { assert!((a - b).abs() <= by, "{a} isn't {b}") }

// Pictures of discs

/// One segment of a Blu-ray subtitle, as a .sup file has it. The time is in milliseconds.
fn segment(file: &mut Vec<u8>, time: i64, kind: u8, body: &[u8]) {
    file.extend_from_slice(b"PG");
    file.extend_from_slice(&((time * 90) as u32).to_be_bytes());
    file.extend_from_slice(&[0; 4]);
    file.push(kind);
    file.extend_from_slice(&(body.len() as u16).to_be_bytes());
    file.extend_from_slice(body);
}
/// Shows a white box of 64 by 16 on a disc of 1920 by 1080, or nothing. Some programs give all but the first part an earlier time.
fn white_box(file: &mut Vec<u8>, time: i64, parts: i64, y: u16, is_shown: bool) {
    let twos = |all: &[u16]| all.iter().flat_map(|one| one.to_be_bytes()).collect::<Vec<u8>>();
    let mut composition = [&twos(&[1920, 1080])[..], &[0x10, 0, 1, 0x80, 0, 0, is_shown as u8]].concat();
    if is_shown { composition.extend(twos(&[0, 0, 928, y])) }
    let window = [&[1, 0][..], &twos(&[928, y, 64, 16])].concat();
    let line = [0, 0xC0, 64, 1, 0, 0];
    let object = [&[0, 0, 0, 0xC0][..], &(line.len() as u32 * 16 + 4).to_be_bytes()[1..], &twos(&[64, 16]), &line.repeat(16)].concat();
    segment(file, time, 0x16, &composition);
    segment(file, parts, 0x17, &window);
    if is_shown { segment(file, parts, 0x14, &[0, 0, 1, 235, 128, 128, 255]); segment(file, parts, 0x15, &object) }
    segment(file, parts, 0x80, &[]);
}
fn disc(file: &[u8], pos: f64, scale: f64, force: Force) -> Pictures {
    let file = files::read(file, "a.sup", None).unwrap();
    let mut pictures = Pictures::open(file.codec, None, false, &look(|look| { (look.style.pos, look.style.scale, look.force) = (pos, scale, force) })).unwrap();
    pictures.set_frame(WHOLE);
    for line in &file.lines { pictures.add(&line.packet, line.start, line.length); }
    pictures
}

#[test]
fn parts_of_a_blu_ray_subtitle_can_have_earlier_times() {
    for early in [0, 20] {
        let mut file = Vec::new();
        for i in 1..=3 { white_box(&mut file, i * 10000, i * 10000 - early, 1000, true);
            white_box(&mut file, i * 10000 + 3000, i * 10000 + 3000 - early, 1000, false) }
        let mut pictures = disc(&file, 96.0, 1.0, Force::No);
        for i in 1..=3 {
            let shown = pictures.draw(i * 10000 + 1000);
            assert_eq!((shown.parts.len(), shown.from, shown.to), (1, i * 10000, i * 10000 + 3000), "{early} ms early");
            let (page, patch) = (&shown.parts[0].page, shown.parts[0].patches[0]);
            assert_eq!(patch.from, [1, 1, 64, 16]);
            assert!(page.bytes.iter().all(|byte| *byte == 255), "all white, also around it");
            assert!(pictures.draw(i * 10000 + 4000).parts.is_empty());
        }
    }
}

#[test]
fn pictures_stay_where_the_disc_puts_them() {
    let mut file = Vec::new();
    white_box(&mut file, 10000, 10000, 1000, true);
    white_box(&mut file, 20000, 20000, 40, true);
    near(rects(&disc(&file, 96.0, 1.0, Force::No).draw(11000))[0].y, 1000.0, 0.01);
    let larger = rects(&disc(&file, 96.0, 2.0, Force::Size).draw(11000))[0];        // larger, around the same place
    near(larger.x, 896.0, 0.01); near(larger.y, 992.0, 0.01); near(larger.w, 128.0, 0.01);
    let mut moved = disc(&file, 90.0, 1.0, Force::Light);                           // the viewer moves speech, not what is at the top
    near(rects(&moved.draw(11000))[0].y, 892.0, 0.01);
    near(rects(&moved.draw(21000))[0].y, 40.0, 0.01);
    // Anywhere, and never off the screen.
    for (x, y) in [(0.5, 1.0), (0.0, 0.0), (1.0, 0.5)] {
        moved.set_look(&look(|look| look.style.free = Some(Free { x, y, roof: 0.0, floor: 0.0, wide: 0.0 })));
        let place = rects(&moved.draw(11000))[0];
        near(place.x + 32.0, (x * 1920.0).clamp(51.0, 1869.0), 1.0);
        near(place.y, 19.44 + y * (1080.0 - 2.0 * 19.44 - 16.0), 1.0);
        near(rects(&moved.draw(21000))[0].y, 40.0, 0.01);
    }
}

#[test]
fn a_picture_is_gone_after_a_long_skip() {
    let mut file = Vec::new();
    white_box(&mut file, 10000, 10000, 1000, true);
    let mut pictures = disc(&file, 96.0, 1.0, Force::No);
    assert_eq!(pictures.draw(40000).parts.len(), 1);
    assert_eq!(pictures.draw(3000000).parts.len(), 0);
    assert_eq!(pictures.draw(9999).parts.len(), 0);
}

// Letters

#[test]
fn one_damaged_letter_loses_nothing_else() {
    let mut file = vec![0xFF, 0xFE];
    for letter in "1\n00:00:01,000 --> 00:00:02,000\nWo#rld\n\n2\n00:00:03,000 --> 00:00:04,000\nFine\n\n3\n00:00:05,000 --> 00:00:06,000\nLast\n".bytes() {
        if letter == b'#' { file.extend([0x3D, 0xD8]) } else { file.extend([letter, 0]) }       // half of a letter that takes two places
    }
    let all = lines(&read(&file, "a.srt", PLAIN, &look(|_| {})));
    assert!(all.len() == 3 && all[2] == "Last", "{all:?}");
}

/// Old films sometimes keep their lines in the letters of one country, although Matroska asks for UTF-8.
#[test]
fn lines_in_old_letters_of_a_film_are_read() {
    let mut track = plain_track(AVCodecID::AV_CODEC_ID_SUBRIP, PLAIN);
    for (at, line) in [&b"Fine"[..], b"Caf\xE9 noir", b"Caf\xC3\xA9 noir"].iter().enumerate() { track.add(line, 1000 + at as i64 * 1000, 900, 2); }
    assert_eq!(lines(&track), ["Fine", "Café noir", "Café noir"]);
}

/// Many series only have subtitles that also tell what can be heard.
#[test]
fn sounds_and_names_can_be_left_out() {
    for (line, want) in [
        ("[door creaks]", ""), ("ANNA: Wait. (sighs)", "Wait."), ("- [gasps]\n- Who is it?", "Who is it?"), ("[tense\nmusic]", ""), ("\u{266A}\u{266A}", ""),
        ("\u{266A} Happy birthday \u{266A}", "\u{266A} Happy birthday \u{266A}"), ("AT 10:30", "AT 10:30"), ("- ANNA: Wait.\n- TOM: No.", "- Wait.\\N- No."),
        ("No (and I believe him completely now) no", "No (and I believe him completely now) no"), ("Mr. Smith: hello", "Mr. Smith: hello"),
        // Japanese has wide brackets. Those of names on the picture stay, and so does what somebody thinks.
        ("\u{FF08}\u{30C9}\u{30A2}\u{306E}\u{97F3}\u{FF09}", ""), ("\u{FF08}\u{592A}\u{90CE}\u{FF09}\u{306F}\u{3044}", "\u{306F}\u{3044}"),
            ("\u{FF3B}\u{97F3}\u{697D}\u{FF3D}\n\u{306F}\u{3044}", "\u{306F}\u{3044}"),
        ("\u{3010}\u{5341}\u{5E74}\u{524D}\u{3011}", "\u{3010}\u{5341}\u{5E74}\u{524D}\u{3011}"), ("\u{FF08}never", "\u{FF08}never"),
        // Written as names.
        ("&#9834;&#9834;", ""), ("&#91;door&#93; Hi", "Hi"), ("Tom &amp; Jerry", "Tom & Jerry"), ("it&#39;s &#x201C;it&#x201D;", "it's \u{201C}it\u{201D}"),
        ("Plain & simple; &unknown; &#0;", "Plain & simple; &unknown; &#0;"), ("&#123;x&#125;", "&#123;x&#125;"),
    ] {
        let mut track = plain_track(AVCodecID::AV_CODEC_ID_SUBRIP, QUIET);
        track.add(line.as_bytes(), 1000, 1000, 2);
        assert_eq!(lines(&track), if want.is_empty() { vec![] } else { vec![want] }, "{line}");
    }
}

#[test]
fn web_subtitles_stand_where_they_belong() {
    let text = "WEBVTT\n\n00:01.000 --> 00:02.000 line:5% align:start\nabove\n\n00:03.000 --> 00:04.000 line:0\nfirst row\n\n00:05.000 --> 00:06.000 line:50%\nmiddle\n\n\
        00:07.000 --> 00:08.000 line:-1\nlast row\n\n00:09.000 --> 00:10.000 line:84%\nlow\n\n00:11.000 --> 00:12.000\nusual\n";
    assert_eq!(lines(&read(text.as_bytes(), "a.vtt", PLAIN, &look(|_| {}))), ["{\\an8}above", "{\\an8}first row", "{\\an5}middle", "last row", "low", "usual"]);
}

#[test]
fn the_viewers_font_counts_in_plain_subtitles() {
    let mut track = plain_track(AVCodecID::AV_CODEC_ID_SUBRIP, PLAIN);
    for line in ["<font face=\"Arial\" size=\"24\">Big</font>", "<font size=\"24\" color=\"#ff0000\">Red</font>",
        "{\\fscx90\\fs20}Wide {note}"] { track.add(line.as_bytes(), 1000, 1000, 2); }
    let all = lines(&track);
    assert_eq!(all.len(), 3);
    for line in &all { assert!(!line.contains("\\fn") && !line.contains("\\fs2") && !line.contains("{}"), "{line}") }
    assert!(all[1].contains("\\c&H") && all[2].contains("{note}"), "{all:?}");
}

#[test]
fn wide_letters_need_no_mark() {
    let text = "1\n00:00:01,000 --> 00:00:02,000\nHello\n\n2\n00:00:03,000 --> 00:00:04,000\nLast\n";
    for is_first in [false, true] {
        let file: Vec<u8> = text.bytes().flat_map(|letter| if is_first { [0, letter] } else { [letter, 0] }).collect();
        assert_eq!(lines(&read(&file, "a.srt", PLAIN, &look(|_| {}))), ["Hello", "Last"]);
    }
}

/// Without numbers, with odd times, and in the two old kinds that count pictures or tenths of a second.
#[test]
fn files_that_no_reader_takes_are_read_too() {
    for (text, want) in [
        ("00:00:01,000 --> 00:00:02,000\n1984\n\n00:00:03,000 --> 00:00:04,000\nTwo\n", ["1984", "Two"]),
        ("00:00:01,000 --> 00:00:02,000\n[door]\n{x}\n\n00:00:03,000 --> 00:00:04,000\nTwo\n", ["[door]\\N{x}", "Two"]),
        ("1\n00:01,000 --> 00:02,000\nOne\n\n2\n00:03,000 --> 00:04,000\nTwo\n", ["One", "Two"]),
        ("1\n00:00:01:000-->00:00:02:000\nOne\n\n2\n00:00:03:000-->00:00:04:000\nTwo\n", ["One", "Two"]),
        ("{1}{1}25.000\n{25}{50}One|more\n{75}{100}Two\n", ["One\\Nmore", "Two"]),
        ("[10][20]One|more\n[30][40]Two\n", ["One\\Nmore", "Two"]),
    ] {
        let track = read(text.as_bytes(), "a.srt", PLAIN, &look(|_| {}));
        assert_eq!((lines(&track), track.lines().iter().map(|line| line.start).collect::<Vec<_>>()), (want.map(String::from).to_vec(), vec![1000, 3000]),
            "{text}");
    }
    assert!(files::read(b"<html>404 --> not found</html>\n", "a.srt", None).is_none());
    assert!(files::read(b"", "a.srt", None).is_none() && files::read(b"PG", "a.sup", None).is_none());
}

/// SubtitleFitTests.readsEveryKindOfFile, and the kinds that FFmpeg or this crate reads besides.
#[test]
fn reads_every_kind_of_file() {
    let starts = |bytes: &[u8]| read_lines(bytes, "", false).iter().map(|line| line.from).collect::<Vec<_>>();
    assert_eq!(starts(b"1\r\n00:01:02,500 --> 00:01:04,000\r\nCaf\xe9\r\n"), [62.5]);
    assert_eq!(starts(b"WEBVTT\n\n01:02.250 --> 01:04.000 line:80%\nA\n\n1:00:00.000 --> 1:00:01.000\nB"), [62.25, 3600.0]);
    let styled = "[Script Info]\n\n[Events]\nFormat: Layer, Start, End, Text\nDialogue: 0,0:00:09.10,0:00:10.00,B\nDialogue: 0,0:00:02.05,0:00:03.00,A\n";
    assert_eq!(starts(styled.as_bytes()), [2.05, 9.1]);
    for (order, mark) in [(true, [0xFF, 0xFE]), (false, [0xFE, 0xFF])] {
        let wide = "1\n00:00:01,000 --> 00:00:02,000\n中文".encode_utf16().flat_map(|letter| if order { letter.to_le_bytes() } else { letter.to_be_bytes() })
            .collect::<Vec<_>>();
        assert_eq!(read_lines(&wide, "", false)[0].text, "中文");
        assert_eq!(read_lines(&[&mark[..], &wide].concat(), "", false)[0].text, "中文");
    }
    assert!(starts(b"<html>404</html>").is_empty());
    let markup = b"<?xml version=\"1.0\"?><tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"00:00:01.000\" end=\"00:00:02.000\">One<br/>two</p></div></body></tt>";
    assert_eq!(read_lines(markup, "a.ttml", false), [Said { from: 1.0, to: 2.0, text: "One\ntwo".into() }]);
    let smi = b"<SAMI><HEAD></HEAD><BODY>\n<SYNC Start=1000><P Class=ENCC>Hello\n<SYNC Start=2000><P Class=ENCC>&nbsp;\n</BODY></SAMI>";
    let all = read_lines(smi, "a.smi", false);
    assert!(all.first().is_some_and(|line| line.from == 1.0 && line.text.contains("Hello")), "{all:?}");
    assert_eq!(read_lines(b"1\n00:00:01,000 --> 00:00:02,000\n[door]\n\n2\n00:00:03,000 --> 00:00:04,000\nANNA: Hi\n", "", true),
        [Said { from: 3.0, to: 4.0, text: "Hi".into() }]);
}

// Styled lines

fn head(across: i32, down: i32, style: &str) -> String {
    format!("[Script Info]\nScriptType: v4.00+\nPlayResX: {across}\nPlayResY: {down}\nWrapStyle: 2\n\n[V4+ Styles]\n\
        Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, \
        ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
        {style}\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n")
}
const HD_STYLE: &str = "Style: Default,DejaVu Sans,60,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,20,20,40,1";

/// What people say goes where the viewer wants it, and a sign stays at what it belongs to.
#[test]
fn styled_lines_move_and_signs_stay() {
    let text = head(1920, 1080,
        HD_STYLE) + "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello\nDialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{\\pos(960,800)}Hello\n";
    // Where they stand usually, lifted by half the screen, and with the controls over the lower 29 hundredths.
    let top = [(96.0, 0.0), (46.0, 0.0), (71.0, 29.0), (46.0, 29.0)].map(|(pos, covered)| {
        let mut track = read(text.as_bytes(), "a.ass", PLAIN, &look(|look| (look.style.pos, look.style.covered) = (pos, covered)));
        [1500, 3500].map(|now| { let all = rects(&track.draw(now)); assert_eq!(all.len(), 1); all[0].y })
    });
    assert!(top[0][0] > 900.0);
    // libass counts the hundredths over the height without the line's own margin.
    near(top[0][0] - top[1][0], 520.0, 25.0);
    near(top[0][0] - top[2][0], 302.0, 15.0);
    near(top[3][0], top[1][0], 1.0);           // it is above the controls already
    for other in &top[1..] { near(other[1], top[0][1], 1.0) }
}

#[test]
fn lines_go_to_the_side_and_signs_stay() {
    let styled = head(640, 360, "Style: Default,DejaVu Sans,20,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,20,20,14,1")
        + "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello\nDialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{\\pos(320,100)}Hello\n";
    for (text, name) in [("1\n00:00:01,000 --> 00:00:02,000\nHello\n", "a.srt"), (&styled, "a.ass")] {
        let mut track = read(text.as_bytes(), name, PLAIN, &look(|_| {}));
        for side in [0.0, 0.25, -0.25, 0.1, 0.0] {
            track.set_look(&look(|look| look.style.side = side));
            let all = rects(&track.draw(1500));
            near(all[0].x + all[0].w / 2.0, 960.0 + side * 1920.0, 12.0);
            if name == "a.srt" { continue }
            let all = rects(&track.draw(3500));
            near(all[0].x + all[0].w / 2.0, 960.0, 12.0);
        }
    }
}

/// Anywhere on the screen, never cut off, and near a side in more and shorter lines. Signs stay.
#[test]
fn a_width_puts_them_on_one_line() {
    let text = "1\n00:00:01,000 --> 00:00:02,000\nAnother\n5.0 Proline.\n\n2\n00:00:03,000 --> 00:00:04,000\n- Is it far?\n- Not very.\n\n3\n00:00:05,000 --> 00:00:06,000\nANNA: Is it far?\nBEN: Not very.\n";
    let mut track = read(text.as_bytes(), "a.srt", PLAIN, &look(|_| {}));
    let [narrow, wide] = [(0.1, 0.0), (0.31, 0.6)].map(|(x, wide)| {
        track.set_look(&look(|look| look.style.free = Some(Free { x, y: 1.0, roof: 0.0, floor: 0.0, wide })));
        [0, 1, 2].map(|which| {
            let one = rects(&track.draw(1500 + 2000 * which))[0];
            assert!(one.x >= 0.0 && one.x + one.w <= 1920.0 && one.y + one.h <= 1080.0);
            one
        })
    });
    assert!(wide[0].h < narrow[0].h * 0.7 && wide[0].w > narrow[0].w * 1.3);
    // Two people keep a line each.
    assert!(wide[1].h > wide[0].h * 1.5 && wide[2].h > wide[0].h * 1.5);
}

#[test]
fn lines_go_anywhere_and_fit_in() {
    let styled = head(1920, 1080, HD_STYLE) + "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\pos(300,300)}Shop\n\
        Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,We should have left before\\Nthe storm reached the harbour.\n";
    let plain = "1\n00:00:01,000 --> 00:00:02,000\nWe should have left before\nthe storm reached the harbour.\n";
    for (kind, text, name) in [(0, plain, "a.srt"), (1, &styled, "a.ass")] { for scale in [1.0, 6.0] {
        let mut track = read(text.as_bytes(), name, PLAIN, &look(|_| {}));
        let (mut usual, mut sign) = (None, None);
        for (x, y) in [(0.5, 1.0), (0.5, 0.5), (0.5, 0.0), (0.4, 0.33), (1.0, 0.5), (0.0, 1.0)] {
            track.set_look(&look(|look| {
                look.style.scale = scale;
                look.force = if scale == 1.0 { Force::No } else { Force::Size };
                look.style.free = Some(Free { x, y, roof: 0.0, floor: 0.0, wide: 0.0 });
            }));
            let drawn = track.draw(1500);
            let all = rects(&drawn);
            assert_eq!(all.len(), kind + 1);
            let line = all[kind];
            assert!(line.x >= 0.0 && line.y >= 0.0 && line.x + line.w <= 1920.0 && line.y + line.h <= 1080.0, "{kind} at {x} {y}, size {scale}: {line:?}");
            if kind == 1 { assert_eq!(all[0].x, *sign.get_or_insert(all[0].x)) }
            assert!(is_same(&drawn, &track.draw(1510)), "nothing changed");
            if scale > 1.0 { continue }
            let usual = *usual.get_or_insert(line.w);
            if x > 0.0 && x < 1.0 {
                near(line.x + line.w / 2.0, x * 1920.0, 12.0);
                near(line.y / (1080.0 - line.h), y, 0.05);
            } else {
                assert!(line.w < usual * 0.5 && line.h > 200.0);
                assert!(if x > 0.0 { 1920.0 - line.x - line.w } else { line.x } < 30.0);
            }
        }
    } }
}

/// The second language stands below the first, whatever both say, and both fit in.
#[test]
fn two_languages_share_their_room() {
    for y in [0.0, 0.4, 1.0] {
        let place = |part: Order, other: f64, scale: f64, text: &str| {
            let style = look(|look| { (look.part, look.other, look.style.scale) = (part, other, scale);
                look.style.free = Some(Free { x: 0.5, y, roof: 0.0, floor: 0.0, wide: 0.0 }) });
            rects(&read(format!("1\n00:00:01,000 --> 00:00:02,000\n{text}\n").as_bytes(), "a.srt", PLAIN, &style).draw(1500))[0]
        };
        for (first, second) in [("One", "Eins"), ("One\nline\nmore", "Eine\nmehr"), ("One", "Eine\nmehr")] {
            let (above, below) = (place(Order::Above, 0.8, 1.0, first), place(Order::Below, 1.25, 0.8, second));
            assert!(above.y >= 0.0 && above.y + above.h <= below.y + 12.0 && below.y + below.h <= 1080.0, "{above:?} {below:?}");
            assert!(below.y - above.y - above.h < 40.0, "{above:?} {below:?}");
        }
    }
}

/// A sign is drawn in layers, and without its look they are the same words.
#[test]
fn a_sign_in_layers_is_one_line_of_plain_text() {
    let head = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, Alignment\nStyle: Default,DejaVu Sans,20,2\n\n\
        [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
    let one = "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\bord3}SHOP OPEN\n";
    let plain = Plain { is_plain: true, is_quiet: false };
    let high = [String::new(), format!("Dialogue: 1,0:00:01.00,0:00:02.00,Default,,0,0,0,,{{\\blur2}}SHOP OPEN\n{one}")].map(|more| {
        let mut track = read(format!("{head}{one}{more}").as_bytes(), "a.ass", plain, &look(|_| {}));
        assert!(track.draw(500).parts.is_empty());
        let high = rects(&track.draw(1500))[0].h;
        // A line that comes back is drawn again.
        assert!(track.draw(2500).parts.is_empty());
        assert_eq!(rects(&track.draw(1600))[0].h, high);
        high
    });
    assert!(high[0] > 0.0 && high[0] == high[1]);
}

/// What people say gets the viewer's look, and signs in the same style keep theirs.
#[test]
fn only_what_is_said_looks_like_the_viewers() {
    let text = head(1920, 1080,
        HD_STYLE) + "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello\nDialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{\\pos(960,800)}Hello\n";
    let mut track = read(text.as_bytes(), "a.ass", PLAIN, &look(|_| {}));
    let has = |drawn: &Drawn, blue: bool| drawn.parts[0].page.bytes.chunks(4).any(|dot| dot[3] == 255 && dot[0] == 255 && (dot[2] == 0) == blue);
    for _ in 0..2 {
        track.set_look(&look(|_| {}));
        let own = [track.draw(1500), track.draw(3500)];
        assert!(!has(&own[0], true) && !has(&own[1], true));
        track.set_look(&look(|look| { look.force = Force::Spoken; look.style.colour = 0x0000FFFF; look.style.font = "DejaVu Sans".into() }));
        let mine = [track.draw(1500), track.draw(3500)];
        assert!(has(&mine[0], true));
        assert_eq!((&own[1].parts[0].page.bytes, &own[1].parts[0].patches), (&mine[1].parts[0].page.bytes, &mine[1].parts[0].patches));
    }
}

#[test]
fn a_line_stays_over_a_short_gap() {
    let text = "1\n00:00:01,000 --> 00:00:02,000\nOne\n\n2\n00:00:02,120 --> 00:00:03,000\nTwo\n";
    let mut track = read(text.as_bytes(), "a.srt", PLAIN, &look(|look| look.style.closes_gaps = true));
    let (one, gap) = (track.draw(1900), track.draw(2050));
    assert!(is_same(&one, &gap) && (gap.from, gap.to) == (2000, 2120));
    track.set_look(&look(|_| {}));
    assert!(track.draw(2050).parts.is_empty());
}

#[test]
fn captions_go_on_and_start_anew_after_a_jump() {
    let threes = |all: &[[u8; 2]]| all.iter().flat_map(|two| [0xFC, two[0], two[1]]).collect::<Vec<u8>>();
    let mut track = plain_track(AVCodecID::AV_CODEC_ID_EIA_608, PLAIN);
    track.set_frame(WHOLE);
    let paint = |word: &[u8; 2]| threes(&[[0x14, 0x20], [0x14, 0x20], [0x14, 0x70], [0x14, 0x70], *word, [0x14, 0x2F], [0x14, 0x2F]]);
    assert_eq!(track.add(&paint(b"He"), 1000, 100, 2), Some((1000, i64::MAX)));
    assert_eq!(track.draw(1500).parts.len(), 1);
    assert_eq!(track.add(&paint(b"He"), 1000, 100, 2), None);
    track.add(&paint(b"Yo"), 60_000, 100, 2);
    // What lies between comes after a jump back.
    track.add(&threes(&[[0x14, 0x2C], [0x14, 0x2C]]), 2000, 100, 2);
    assert!(track.draw(2500).parts.is_empty());
    assert_eq!((track.draw(1500).parts.len(), track.draw(61_000).parts.len()), (1, 1));
    assert_eq!(track.lines().iter().filter(|line| line.end > line.start).map(|line| (line.start, line.end)).collect::<Vec<_>>(),
        [(1000, 2000), (60_000, 76_000)]);
}

// All of it

pub(crate) fn stream(index: usize, codec: u32, extra: &[u8]) -> ff::Stream {
    let setup = Parameters::made(|raw| { raw.codec_type = ffi::AVMediaType::AVMEDIA_TYPE_SUBTITLE; raw.codec_id = codec }).with_extra(extra);
    ff::Stream { index, id: index as i64, kind: ff::Kind::Words, setup, time_base: ff::AVRational { num: 1, den: 1000 }, language: String::new(),
        name: String::new(), flags: ff::Flags::default(), fps: 0.0, dot: 1.0,
        bit_rate: 0, second_layer_of: None }
}
fn packet(stream: usize, at: f64, length: f64, text: &str) -> Packet { Packet { stream, at, decoded_at: at, length, is_key: true, serial: 0,
    data: ff::Packet::from_bytes(text.as_bytes()) } }
fn words() -> (Words, mpsc::Receiver<News>) {
    let (tell, news) = mpsc::channel();
    let words = Words::new(folders(), move |one| { let _ = tell.send(one); });
    words.set_style(&style());
    words.set_screen(&WordsScreen { size: (1920, 1080), picture: [0.0, 0.0, 1920.0, 1080.0], film: (1920, 1080), is_ordinary_hd: false });
    (words, news)
}
fn wait(news: &mpsc::Receiver<News>, one: News) { while news.recv_timeout(Duration::from_secs(20)).expect("it comes") != one {} }
/// What the last question or one that waits gives.
fn asked(words: &Words, news: &mpsc::Receiver<News>, at: f64) -> Arc<Sheet> {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(sheet) = words.at(at) { return sheet }
        assert!(Instant::now() < until, "nothing came");
        let _ = news.recv_timeout(Duration::from_millis(50));
    }
}

#[test]
fn a_film_shows_its_words() {
    let (words, news) = words();
    words.set_film(&[stream(2, AVCodecID::AV_CODEC_ID_SUBRIP, b""), stream(3, AVCodecID::AV_CODEC_ID_SUBRIP, b"")], Vec::new());
    for at in 0..4 { words.give(&packet(2, 1.0 + at as f64 * 2.0, 1.0, &format!("Line {at}")));
        words.give(&packet(3, 1.0 + at as f64 * 2.0, 1.0, &format!("Zeile {at}"))) }
    assert_eq!(words.starts(3), [1.0, 3.0, 5.0, 7.0]);
    words.show(Place::First, Some(Choice::of(What::Stream(2))));
    wait(&news, News::Ready(Place::First));
    assert!(asked(&words, &news, 0.0).patches.is_empty());
    assert!(words.at(0.04).is_none(), "the same as before");
    let one = asked(&words, &news, 1.5);
    assert_eq!(one.patches.len(), 1);
    assert!(words.at(1.55).is_none() && words.at(1.5).is_none());
    // The next one is there before anybody asks, once the film gets near.
    for at in 0..24 { words.at(1.6 + at as f64 / 24.0); std::thread::sleep(Duration::from_millis(2)) }
    std::thread::sleep(Duration::from_millis(100));
    assert!(words.at(2.9).is_none());
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(words.at(3.0).expect("it was ready").patches.len(), 1);
    assert_eq!(words.said(Place::First, 2.0, 6.0).iter().map(|line| (line.from, line.to, line.text.as_str())).collect::<Vec<_>>(),
        [(3.0, 4.0, "Line 1"), (5.0, 6.0, "Line 2")]);
    // A second language, and a delay for the first.
    while news.try_recv().is_ok() {}
    words.show(Place::Second, Some(Choice { height: 96.0, ..Choice::of(What::Stream(3)) }));
    wait(&news, News::Ready(Place::Second));
    wait(&news, News::Changed);
    assert!(asked(&words, &news, 3.0).patches.len() <= 2);
    words.show(Place::First, Some(Choice { delay: 1.0, ..Choice::of(What::Stream(2)) }));
    let second = asked(&words, &news, 3.0);
    assert_eq!((second.patches.len(), words.said(Place::First, 3.5, 4.5)[0].from), (1, 4.0));
    // A packet that comes while its moment shows is there at once, and one that came before changes nothing.
    words.show(Place::First, None);
    words.show(Place::Second, None);
    assert!(asked(&words, &news, 20.5).patches.is_empty());
    words.show(Place::First, Some(Choice::of(What::Stream(2))));
    wait(&news, News::Ready(Place::First));
    words.at(20.5);
    while news.recv_timeout(Duration::from_millis(200)).is_ok() {}
    words.give(&packet(2, 1.0, 1.0, "Line 0"));
    assert!(news.recv_timeout(Duration::from_millis(200)).is_err());
    words.give(&packet(2, 20.0, 1.0, "Late"));
    wait(&news, News::Changed);
    assert_eq!(asked(&words, &news, 20.5).patches.len(), 1);
    // Another film.
    words.set_film(&[], Vec::new());
    assert!(asked(&words, &news, 20.5).patches.is_empty() && words.starts(2).is_empty());
}

#[test]
fn files_come_or_are_missed() {
    let folder = std::env::temp_dir().join(format!("pplay-words-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("Käse & Brot.srt");
    std::fs::write(&file, "1\n00:00:01,000 --> 00:00:02,000\n[door]\nHello\n").unwrap();
    let (words, news) = words();
    words.show(Place::First, Some(Choice::of(What::File(folder.join("none.srt").to_string_lossy().into_owned()))));
    wait(&news, News::Missed(Place::First));
    words.show(Place::First, Some(Choice::of(What::File(file.to_string_lossy().into_owned()))));
    wait(&news, News::Ready(Place::First));
    assert_eq!(words.said(Place::First, 0.0, 9.0)[0].text, "[door]\nHello");
    // It isn't read again for this.
    std::fs::remove_dir_all(&folder).unwrap();
    let before = asked(&words, &news, 1.5);
    words.set_style(&Style { hides_sounds: true, brightness: 0.5, ..style() });
    wait(&news, News::Changed);
    let after = asked(&words, &news, 1.5);
    assert!(after.page.height < before.page.height && after.brightness == 0.5);
    assert_eq!(words.said(Place::First, 0.0, 9.0)[0].text, "Hello");
    // Only less bright: the same page.
    words.set_style(&Style { hides_sounds: true, brightness: 0.7, ..style() });
    wait(&news, News::Changed);
    assert_eq!(asked(&words, &news, 1.5).page.id, after.page.id);
    words.show(Place::First, Some(Choice { is_hidden: true, ..Choice::of(What::File(file.to_string_lossy().into_owned())) }));
    wait(&news, News::Changed);
    assert!(asked(&words, &news, 1.5).patches.is_empty());
}

/// Every picture of the film finds what moves, and the thread isn't woken for each.
#[test]
fn what_moves_is_there_for_each_picture() {
    let (words, news) = words();
    let header = head(1920, 1080, HD_STYLE);
    words.set_film(&[stream(0, AVCodecID::AV_CODEC_ID_ASS, header.as_bytes())], Vec::new());
    words.give(&packet(0, 0.0, 10.0, "0,0,Default,,0,0,0,,{\\move(300,300,1500,800)}Going along"));
    words.show(Place::First, Some(Choice::of(What::Stream(0))));
    wait(&news, News::Ready(Place::First));
    asked(&words, &news, 0.0);
    std::thread::sleep(Duration::from_millis(300));
    let mut came = 0;
    for at in 1..=48 { came += words.at(at as f64 / 24.0).is_some() as i32; std::thread::sleep(Duration::from_millis(20)) }
    assert!(came >= 46, "{came}");
}

/// The films of HiddenSubtitleTests, each of two seconds and with one line that is stored in another way: as on a DVD, as TTML and as text. Apple's player
/// passes over the first two.
#[test]
fn every_kind_in_an_mp4_shows() {
    for (film, said, packets) in [(&include_bytes!("../data/pictures.mp4")[..], "", 1), (include_bytes!("../data/markup.mp4"), "Hi", 1),
        (include_bytes!("../data/text.mp4"), "Hi", 2)] {
        assert_eq!(files::read(film, "a.mp4", None).unwrap().lines.iter().filter(|line| line.length > 0).count(), packets);
        let mut file = ff::FormatContext::open("a.mp4", Some(Box::new(files::Source { bytes: film.into(), at: 0 })), None, Box::new(|| false), None,
            ff::Dictionary::new(), |_| {}).unwrap();
        let (words, news) = words();
        // SAFETY: the file is open, and with it its streams.
        let setups = file.streams().iter().map(|stream| unsafe { Parameters::copied(stream.codecpar) }).collect::<Vec<_>>();
        let streams = setups.into_iter().enumerate().map(|(at, setup)| {
            let kind = if setup.raw().codec_type == ffi::AVMediaType::AVMEDIA_TYPE_VIDEO { ff::Kind::Picture } else { ff::Kind::Words };
            ff::Stream { setup, kind, ..stream(at, AVCodecID::AV_CODEC_ID_NONE, b"") }
        }).collect::<Vec<_>>();
        words.set_film(&streams, Vec::new());
        words.show(Place::First, Some(Choice::of(What::Stream(1))));
        wait(&news, News::Ready(Place::First));
        let mut next = ff::Packet::new();
        while file.next(&mut next).is_ok() {
            let stream = next.raw().stream_index as usize;
            let base = ff::number(file.streams()[stream].time_base);
            let (at, length) = (next.pts().unwrap() as f64 * base, next.raw().duration as f64 * base);
            words.give(&Packet { stream, at, decoded_at: at, length, is_key: true, serial: 0, data: next.take() });
        }
        let (sheet, all) = (asked(&words, &news, 0.7), words.said(Place::First, 0.0, 2.0));
        assert!(!sheet.patches.is_empty(), "{all:?}");
        assert_eq!(all.iter().map(|line| line.text.as_str()).collect::<String>(), said);
    }
}

/// A font that is in the film, and one that the viewer added. Here "A" is a block that is twice as wide as high.
#[test]
fn fonts_of_the_film_and_of_folders_count() {
    let font: Arc<[u8]> = include_bytes!("../data/blocks.ttf")[..].into();
    let wide = |sheet: &Sheet| { let [_, _, w, h] = sheet.patches[0].to; w / h };
    let (one, news) = words();
    let header = head(1920, 1080, &HD_STYLE.replace("DejaVu Sans", "Blocks"));
    one.set_film(&[stream(0, AVCodecID::AV_CODEC_ID_ASS, header.as_bytes())], vec![Font { name: "blocks.ttf".into(), data: font.clone() }]);
    one.give(&packet(0, 0.0, 10.0, "0,0,Default,,0,0,0,,AAA"));
    one.show(Place::First, Some(Choice::of(What::Stream(0))));
    wait(&news, News::Ready(Place::First));
    let sheet = asked(&one, &news, 1.0);
    assert!(wide(&sheet) > 4.5, "{:?}", sheet.patches);

    let folder = std::env::temp_dir().join(format!("pplay-fonts-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("words.srt"), "1\n00:00:00,000 --> 00:00:09,000\nAAA\n").unwrap();
    let (tell, news) = mpsc::channel();
    let two = Words::new([folders(), vec![folder.clone()]].concat(), move |one| { let _ = tell.send(one); });
    two.set_screen(&WordsScreen { size: (1920, 1080), picture: [0.0, 0.0, 1920.0, 1080.0], film: (1920, 1080), is_ordinary_hd: false });
    two.show(Place::First, Some(Choice::of(What::File(folder.join("words.srt").to_string_lossy().into_owned()))));
    wait(&news, News::Ready(Place::First));
    assert!(asked(&two, &news, 1.0).patches.is_empty() || wide(&asked_again(&two, &news)) < 4.5);
    // Added while the film goes on.
    std::fs::write(folder.join("blocks.ttf"), &font).unwrap();
    two.set_style(&Style { font: "Blocks".into(), ..style() });
    wait(&news, News::Changed);
    assert!(wide(&asked(&two, &news, 1.0)) > 4.5);
    drop(two);
    std::fs::remove_dir_all(&folder).unwrap();
}
/// The same moment once more, also if nothing changed: with another brightness it is another sheet.
fn asked_again(words: &Words, news: &mpsc::Receiver<News>) -> Arc<Sheet> {
    words.set_style(&Style { brightness: 0.9, ..style() });
    asked(words, news, 1.0)
}

/// What comes from the net can be anything. PPLAY_ROUNDS asks for more of it.
#[test]
fn damaged_files_do_no_harm() {
    let mut disc = Vec::new();
    white_box(&mut disc, 1000, 1000, 1000, true);
    white_box(&mut disc, 3000, 3000, 1000, false);
    let styled = head(1920, 1080,
        HD_STYLE) + "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\move(1,2,300,400)\\t(0,500,\\frz90)\\blur2}Hello\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\k20}He{\\kf50}llo\n";
    let all: [(&[u8], &str); 9] = [
        (&disc, "a.sup"), (styled.as_bytes(), "a.ass"), (include_bytes!("../data/pictures.mp4"), "a.mp4"), (include_bytes!("../data/markup.mp4"), "a.mp4"),
            (include_bytes!("../data/text.mp4"), "a.mp4"),
        (b"1\n00:00:01,000 --> 00:00:02,000\n<i>It's &amp; me</i>\n\n2\n00:00:03,000 --> 00:00:04,000\n- [door] Two\n", "a.srt"),
            (b"WEBVTT\n\n00:01.000 --> 00:02.000 line:5% align:start\n<c.red>above</c>\n", "a.vtt"),
        (b"{1}{1}25.000\n{25}{50}{y:i}One|more\n{75}{100}Two\n", "a.sub"),
        (b"<tt xmlns=\"http://www.w3.org/ns/ttml\"><head><styling><style xml:id=\"s\" tts:color=\"#ff0000\"/></styling></head><body><p begin=\"1s\" end=\"2s\" style=\"s\">One<br/>two</p></body></tt>", "a.ttml"),
    ];
    let mut seed = 0x1234_5678_9ABC_DEF1u64;
    let mut any = |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 16) as usize % below.max(1) };
    let rounds = std::env::var("PPLAY_ROUNDS").ok().and_then(|rounds| rounds.parse().ok()).unwrap_or(40);
    for _ in 0..rounds { for (bytes, name) in all {
        let mut bytes = bytes.to_vec();
        for _ in 0..1 + any(6) {
            let (at, size) = (any(bytes.len()), 1 + any(12));
            match any(5) {
                0 => bytes[at] = any(256) as u8,
                1 => bytes[at] ^= 1 << any(8),
                2 => { bytes.drain(at..(at + size).min(bytes.len())); }
                3 => { let more = bytes[at..(at + size).min(bytes.len())].to_vec(); bytes.splice(at..at, more); }
                _ => bytes[at] = [0, 255, b'{', b'\\', b'<', b'&', b'-', b'9'][any(8)],
            }
            if bytes.is_empty() { break }
        }
        let Some(file) = files::read(&bytes, name, None) else { continue };
        let style = look(|look| { look.style.free = (any(2) == 0).then_some(Free { x: 0.2, y: 0.3, roof: 0.0, floor: 0.0, wide: 0.0 });
            look.style.softness = any(4) as f64; look.force = [Force::No, Force::Spoken, Force::Size][any(3)] });
        let moments = [500, 1000, 1500, 3500, 1200];
        if crate::decode::is_pictures(file.codec) {
            let Some(mut pictures) = Pictures::open(file.codec, file.setup.as_ref(), false, &style) else { continue };
            pictures.set_frame(WHOLE);
            for line in &file.lines { pictures.add(&line.packet, line.start, line.length); }
            for now in moments { pictures.draw(now); }
        } else {
            let plain = Plain { is_plain: any(2) == 0, is_quiet: any(2) == 0 };
            let Some(mut track) = Track::open(file.codec, 0, file.setup.as_ref(), plain, &style, &library()) else { continue };
            for line in &file.lines { track.add(line.packet.bytes(), line.start, line.length, line.key); }
            track.set_frame(WHOLE);
            for now in moments { let drawn = track.draw(now); assert!(drawn.from <= now && now < drawn.to, "{now}: {} {}", drawn.from, drawn.to) }
            for line in track.lines() { read_aloud(&line.text); }
        }
    } }
}
