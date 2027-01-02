//! The viewer's shaders on a card: what comes of them, and that a film which goes through one that does nothing stays as it is (ShaderDrawTests).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pplay_reel::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::card_tests::{Card, Dots, film, layout, save};
use crate::tests::{ORDINARY, bright, hdr10};
use crate::*;

const SIZE: (u32, u32) = (192, 108);

/// Every test has the same folder, as the files in it are called by what is in them.
fn own(text: &str, name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("pplay-files-{}", std::process::id()));
    pplay_base::places::use_root(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join(name);
    std::fs::write(&path, text).unwrap();
    path
}
fn of_the_app(name: &str) -> PathBuf {
    own("", "none.glsl");
    // On another computer than the one that made this program they lie where this says.
    let folder = std::env::var_os("PPLAY_SHADERS").map_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Resources/mpv/shaders"), PathBuf::from);
    folder.join(name)
}
/// Something round, some lines, a slope and a little colour.
fn drawing(colour: Colour) -> Frame {
    film(layout(10, false, (1, 1), true), SIZE, colour, |part, x, y| {
        let scale = if part == 0 { 1.0 } else { 2.0 };
        let (x, y) = (x as f32 * scale, y as f32 * scale);
        let round = ((x - 60.0).hypot(y - 54.0) - 30.0).clamp(-1.5, 1.5) / 3.0 + 0.5;
        let line = if (x - 120.0 - y * 0.3).abs() < 1.2 { 0.0 } else { 1.0 };
        match part { 0 => 90.0 + (260.0 + x * 1.5 + 200.0 * round) * (0.25 + 0.75 * line), 1 => 512.0 + 90.0 * (1.0 - round), _ => 512.0 - 60.0 * round }
    })
}
fn wait(card: &mut Card, frame: &Arc<Frame>, look: &Look, size: (u32, u32), screen: Screen, place: Placing) -> Result<Dots, String> {
    card.painter.set(look);
    let begin = Instant::now();
    loop {
        let dots = card.show(frame, size, screen, DXGI_FORMAT_R16G16B16A16_UNORM, place);
        let state = card.painter.state();
        if let Some(problem) = state.problem { return Err(problem) }
        if look.sets.is_empty() || state.set.is_some() { return Ok(dots) }
        assert!(begin.elapsed() < Duration::from_secs(90), "it takes too long");
        std::thread::sleep(Duration::from_millis(5));
    }
}
/// Of 1023: at most, and in the mean.
fn apart(a: &Dots, b: &Dots) -> (f32, f32) { let (most, mean) = crate::card_tests::apart(a, b); (most * 1023.0, mean * 1023.0) }
fn with(files: &[PathBuf]) -> Look { Look { sets: if files.is_empty() { Vec::new() } else { vec![files.iter().cloned().map(Effect::File).collect()] }, eases_off: false, ..Look::default() } }

#[test]
fn what_does_nothing_leaves_the_film() {
    let mut card = Card::new();
    let (ordinary, hdr) = (Arc::new(drawing(Colour::default())), Arc::new(drawing(hdr10())));
    let mut dolby = drawing(hdr10());
    dolby.dolby = Some(Arc::new(crate::card_tests::dolby(crate::card_tests::straight())));
    let dolby = Arc::new(dolby);
    for hook in ["LUMA", "CHROMA", "MAIN", "LINEAR", "SIGMOID", "PREKERNEL", "POSTKERNEL", "SCALED", "OUTPUT"] {
        for is_worked_out in [false, true] {
            let body = if is_worked_out { "//!COMPUTE 8 8\nvoid hook() { imageStore(out_image, ivec2(gl_GlobalInvocationID.xy), HOOKED_tex(HOOKED_map(gl_GlobalInvocationID.xy))); }" } else { "vec4 hook() { return HOOKED_tex(HOOKED_pos); }" };
            let same = own(&format!("//!HOOK {hook}\n//!BIND HOOKED\n//!DESC same\n{body}\n"), &format!("{hook}-{is_worked_out}.glsl"));
            for (name, frame, size, screen, place) in [
                ("same", &ordinary, SIZE, ORDINARY, Placing::whole(SIZE)), ("larger", &ordinary, (400, 225), ORDINARY, Placing::whole((400, 225))), ("smaller", &ordinary, (120, 66), ORDINARY, Placing::whole((120, 66))),
                ("close", &ordinary, (200, 120), ORDINARY, Placing { zoom: 1.7, moved: (13.0, -9.0), ..Placing::whole((200, 120)) }), ("hdr", &hdr, SIZE, bright(600.0), Placing::whole(SIZE)),
                ("dolby", &dolby, SIZE, bright(600.0), Placing::whole(SIZE)),
            ] {
                // Two sums of half floats and another order of sizing and colours.
                let plain = wait(&mut card, frame, &with(&[]), size, screen, place).unwrap();
                let after = wait(&mut card, frame, &with(std::slice::from_ref(&same)), size, screen, place).unwrap();
                let (most, mean) = apart(&plain, &after);
                println!("{hook} {is_worked_out} {name}: {most:.2} at most, {mean:.3} in the mean, of 1023");
                let limit = if name == "smaller" { 2.5 } else { 1.5 };
                assert!(mean < limit, "{hook} {name}: {mean}");
            }
        }
    }
}
#[test]
fn settings_sums_and_tables_count() {
    let mut card = Card::new();
    let frame = Arc::new(drawing(Colour::default()));
    let mut show = |files: &[PathBuf]| wait(&mut card, &frame, &with(files), SIZE, ORDINARY, Placing::whole(SIZE));
    let plain = show(&[]).unwrap();
    let half = own("//!PARAM amount\n//!TYPE float\n//!MINIMUM 0\n//!MAXIMUM 1\n0.5\n\n//!HOOK MAIN\n//!BIND HOOKED\n//!DESC darker\nvec4 hook() { vec4 c = HOOKED_texOff(vec2(0.0)); return vec4(c.rgb * amount, c.a); }\n", "half.glsl");
    let dots = show(std::slice::from_ref(&half)).unwrap();
    assert!(dots.iter().zip(&plain).all(|(a, b)| (0..3).all(|k| (a[k] - b[k] / 2.0).abs() < 0.004)));
    // What is kept is used by a later pass, a pass that isn't wanted is passed over, and a table is looked up between its dots.
    let long = own("//!HOOK LUMA\n//!BIND HOOKED\n//!SAVE small\n//!WIDTH HOOKED.w 2 /\n//!HEIGHT HOOKED.h 2 /\n//!COMPONENTS 1\nvec4 hook() { return vec4(0.25); }\n\
        //!HOOK LUMA\n//!BIND HOOKED\n//!WHEN OUTPUT.w HOOKED.w 2 * >\nvec4 hook() { return vec4(1.0); }\n\
        //!HOOK LUMA\n//!BIND nowhere\nvec4 hook() { return nowhere_tex(vec2(0.0)); }\n\
        //!HOOK LUMA\n//!BIND HOOKED\n//!BIND small\n//!BIND steps\nvec4 hook() { return vec4(small_tex(HOOKED_pos).r + float(small_size == HOOKED_size / 2.0) * 0.25 + texture(steps, vec2(0.5, 0.5)).g); }\n\
        //!TEXTURE steps\n//!SIZE 2 1\n//!FORMAT rg8\n//!FILTER LINEAR\n00000033\n", "long.glsl");
    let dots = show(&[long]).unwrap();
    // 0.25 + 0.25 + 0.1, where black is 16 and white 235 of 255 as the shader sees it already.
    let light = |dot: &[f32; 4]| 0.2126 * dot[0] + 0.7152 * dot[1] + 0.0722 * dot[2];
    assert!(dots.iter().all(|dot| (light(dot) - 0.6).abs() < 0.004), "{:?}", dots[5000]);
    // One after the other, each where it belongs: the one for light goes first wherever it stands.
    let white = own("//!HOOK LUMA\n//!BIND HOOKED\nvec4 hook() { return vec4(1.0); }\n", "white.glsl");
    let dots = show(&[half, white]).unwrap();
    assert!(dots.iter().all(|dot| (light(dot) - 0.5).abs() < 0.004), "{:?}", dots[5000]);
}
#[test]
fn a_broken_one_says_so_and_the_film_goes_on() {
    let mut card = Card::new();
    let frame = Arc::new(drawing(Colour::default()));
    let plain = wait(&mut card, &frame, &with(&[]), SIZE, ORDINARY, Placing::whole(SIZE)).unwrap();
    for (text, words) in [("//!HOOK MAIN\n//!BIND HOOKED\n//!DESC no\nvec4 hook() { return nothing; }\n", "mistake"), ("nothing", "for films"), ("//!HOOK MAIN\n//!BIND HOOKED\n//!WIDTH 0\nvec4 hook() { return vec4(1); }\n", "mistake")] {
        let problem = wait(&mut card, &frame, &with(&[own(text, &format!("broken-{words}-{}.glsl", text.len()))]), SIZE, ORDINARY, Placing::whole(SIZE)).unwrap_err();
        assert!(problem.contains(words), "{problem}");
        assert!(apart(&plain, &card.show(&frame, SIZE, ORDINARY, DXGI_FORMAT_R16G16B16A16_UNORM, Placing::whole(SIZE))).0 < 1.0);
    }
    assert!(wait(&mut card, &frame, &with(&[PathBuf::from("nowhere.glsl")]), SIZE, ORDINARY, Placing::whole(SIZE)).unwrap_err().contains("gone"));
}
/// They draw the same film, a little sharper, and nowhere anything else.
#[test]
fn those_of_the_app_draw() {
    let mut card = Card::new();
    let frame = Arc::new(drawing(Colour::default()));
    let size = (384, 216);
    let plain = wait(&mut card, &frame, &with(&[]), size, ORDINARY, Placing::whole(size)).unwrap();
    save("files-plain", &plain, size);
    for names in [&["FSRCNNX_x2_16-0-4-1.glsl"][..], &["ravu-zoom-ar-r3.glsl"], &["SSimSuperRes.glsl"], &["Anime4K_Restore_CNN_M.glsl", "Anime4K_Upscale_CNN_x2_M.glsl"], &["CfL_Prediction.glsl"], &["KrigBilateral.glsl"], &["adaptive-sharpen.glsl"],
        &["nnedi3-nns64-win8x4.glsl"], &["Anime4K_Clamp_Highlights.glsl", "Anime4K_Darken_HQ.glsl", "Anime4K_Thin_HQ.glsl"], &["Anime4K_Denoise_Bilateral_Mode.glsl"]] {
        let begin = Instant::now();
        let dots = wait(&mut card, &frame, &with(&names.iter().map(|name| of_the_app(name)).collect::<Vec<_>>()), size, ORDINARY, Placing::whole(size)).unwrap();
        let (most, mean) = apart(&plain, &dots);
        println!("{names:?}: {most:.1} at most, {mean:.2} in the mean, of 1023, after {:.1} s", begin.elapsed().as_secs_f64());
        save(&format!("files-{}", names[0]), &dots, size);
        assert!(mean > 0.05 && mean < 25.0, "{names:?}: {mean}");
    }
}
#[test]
fn what_was_made_is_kept() {
    let pass = ("#version 450\nlayout(location=0) out vec4 pass_out;\nvoid main(){pass_out=vec4(0.123);}\n".to_string(), false);
    own("", "none.glsl");
    let wanted = std::sync::atomic::AtomicBool::new(true);
    let first = super::make::all(std::slice::from_ref(&pass), &wanted).unwrap();
    assert!(super::make::is_known(&pass));
    assert_eq!(super::make::all(std::slice::from_ref(&pass), &wanted).unwrap(), first);
    super::make::forget(&pass);
    assert!(!super::make::is_known(&pass));
    // Nobody waits for it any more.
    assert!(super::make::all(&[pass], &std::sync::atomic::AtomicBool::new(false)).is_err());
}
