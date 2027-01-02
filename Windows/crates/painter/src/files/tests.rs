use super::reader::{Hook, program, read};
use super::translate::translate;
use super::{counts, is_crisp, problem};

const SAME: &str = "//!HOOK LUMA\n//!BIND HOOKED\n//!DESC t\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n";

#[test]
fn a_file_is_read() {
    let text = "// by me\r\n//!PARAM amount\r\n//!TYPE float\r\n//!MINIMUM 0\r\n2\r\n\r\n//!PARAM kind\n//!TYPE ENUM int\nSOFT\nHARD\n\n//!HOOK MAIN\n//!HOOK PREOUTPUT\n//!HOOK RGB\n//!BIND HOOKED\n//!BIND kept\n//!SAVE next\n//!DESC  a b \n//!WIDTH HOOKED.w amount *\n//!HEIGHT HOOKED.h 2 /\n//!WHEN OUTPUT.w LUMA.w / 1.2 >\n//!COMPONENTS 2\n//!OFFSET 0.5 -0.25\n//!COMPUTE 12 16 14 18\nvoid hook() { }\n//!TEXTURE kept\n//!SIZE 2 1\n//!FORMAT rg8\n//!FILTER NEAREST\n//!BORDER REPEAT\n00FF 80ff\n";
    let file = read(text).unwrap();
    let pass = &file.passes[0];
    assert_eq!((&pass.hooks[..], &pass.save[..], &pass.about[..], pass.components, pass.block, pass.shift), (&[Hook::Main, Hook::Scaled][..], "next", "a b", 2, Some([12, 16, 14, 18]), [0.5, -0.25]));
    let size = |name: &str| match name { "HOOKED" | "LUMA" => Some((100, 50)), "OUTPUT" => Some((200, 100)), _ => None };
    assert_eq!(pass.width.as_ref().unwrap().of(size), Some(200.0));
    assert_eq!(pass.height.as_ref().unwrap().of(size), Some(25.0));
    assert_eq!(pass.when.as_ref().unwrap().of(size), Some(1.0));
    assert!(pass.body.starts_with("const float amount = 2.0;\n#define SOFT 0\n#define HARD 1\n#define kind 0\n"), "{}", pass.body);
    let table = &file.tables[0];
    assert!((table.size, table.sides, table.is_nearest, table.repeats) == ([2, 1, 1], 2, true, true));
    assert_eq!(table.halves, [0, 0x3c00, 0, 0x3c00, 0x3804, 0x3c00, 0, 0x3c00]);
}
#[test]
fn sums_are_worked_out_from_the_back() {
    let of = |sum: &str| read(&SAME.replace("//!DESC t", &format!("//!WHEN {sum}"))).unwrap().passes[0].when.as_ref().unwrap().of(|name| (name == "A").then_some((7, 3)));
    for (sum, value) in [("A.w A.h +", Some(10.0)), ("A.w A.h %", Some(1.0)), ("A.w 0 /", None), ("A.w 7 =", Some(1.0)), ("A.w 7 = !", Some(0.0)), ("B.w", None), ("1 2", None), ("+", None), ("x", None), ("A.w A.h -", Some(4.0)), ("A.h A.w <", Some(1.0)), ("1e400", None)] {
        assert_eq!(of(sum), value, "{sum}");
    }
}
#[test]
fn what_cannot_be_used_says_why() {
    let why = |text: &str| problem(text.as_bytes()).map(|problem| (problem.why, problem.needs_mpv));
    assert_eq!(why(SAME), None);
    assert!(why("").is_some_and(|(_, needs)| !needs));
    assert!(why("//!HOOK RGB\n//!BIND HOOKED\nvec4 hook() { return vec4(0); }\n").is_some_and(|(why, needs)| why == "Nothing in it is for films." && !needs));
    assert!(why(&format!("{SAME}//!TEXTURE kept\n//!SIZE 8 8\n//!FORMAT rgba16f\n//!STORAGE\n")).is_some_and(|(_, needs)| needs));
    assert!(why(&format!("{SAME}//!TEXTURE kept\n//!SIZE 2 2\n//!FORMAT rgba8\n00\n")).is_some_and(|(_, needs)| needs), "too short");
    assert!(why(&format!("{SAME}//!TEXTURE kept\n//!SIZE 2000000 2\n//!FORMAT rgba8\n00\n")).is_some());
    assert!(why(&SAME.replace("LUMA", "NATIVE")).is_some_and(|(_, needs)| needs));
    assert!(why(&SAME.replace("//!DESC t", "//!COMPUTE 8")).is_some());
    assert!(why(&SAME.replace("//!DESC t", &"//!BIND x\n".repeat(17).trim_end().to_string())).is_some_and(|(_, needs)| needs));
    // Whatever is in a file, reading it ends.
    for end in 0..SAME.len() { let _ = why(&SAME[..end]); }
    let _ = problem(&[0xff, 0, b'\n', b'/', b'/', b'!']);
}
#[test]
fn a_mistake_is_found_when_it_is_translated() {
    let file = read("//!HOOK MAIN\n//!BIND HOOKED\n//!DESC no\nvec4 hook() { return nothing; }\n").unwrap();
    assert!(translate(&program(&file, &file.passes[0]), false).is_err());
}
/// Each of those that come with the app, and what the newest of them need: pictures of several sizes, tables, work in groups, and what compares neighbours.
#[test]
fn those_of_the_app_are_translated() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Resources/mpv/shaders");
    let Ok(all) = std::fs::read_dir(&folder) else { return };
    let (mut files, mut passes) = (0, 0);
    for path in all.flatten().map(|one| one.path()).filter(|path| path.extension().is_some_and(|end| end == "glsl")) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // Of a family with the same layers one is enough.
        if ["_UL", "_VL", "_L.", "C4F32", "_Anime", "nns128", "8x32", "_Film"].iter().any(|part| name.contains(part)) { continue }
        let file = read(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|problem| panic!("{name}: {problem:?}"));
        for pass in &file.passes {
            let made = translate(&program(&file, pass), pass.block.is_some()).unwrap_or_else(|problem| panic!("{name}, {}: {problem}", pass.about));
            assert!(made.contains(" main("), "{name}");
            passes += 1;
        }
        files += 1;
    }
    println!("{files} files with {passes} passes");
}
#[test]
fn what_makes_smaller_for_nothing_is_left_out() {
    let (upscale, smaller) = ("Anime4K_Upscale_CNN_x2_M.glsl", "Anime4K_AutoDownscalePre_x4.glsl");
    assert!(counts(&[upscale, smaller, upscale], 1) && counts(&[smaller, upscale], 0) && !counts(&[upscale, smaller], 1));
    assert!(is_crisp("ArtCNN_C4F16.glsl") == Some(true) && is_crisp("ArtCNN_C4F16_DS.glsl") == Some(false) && is_crisp("ArtCNN_C4F32_Chroma.glsl").is_none() && is_crisp("Mine.glsl").is_none());
}
