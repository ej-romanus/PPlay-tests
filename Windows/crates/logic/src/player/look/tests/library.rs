use super::*;

const TEXT: &[u8] = b"//!HOOK LUMA\n//!BIND HOOKED\n//!DESC t\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n";

#[test]
fn only_a_shader_that_remembers_needs_mpv() {
    world(1.0);
    seed();
    let remembers = Shaders::add(b"//!HOOK MAIN\n//!BIND HOOKED\n//!BIND kept\n//!DESC r\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n//!TEXTURE kept\n//!SIZE 8 8\n//!FORMAT rgba16f\n//!STORAGE\n", "test remembers.glsl").unwrap();
    let film = PictureLook { colours: PictureColours { brightness: 5, ..PictureColours::default() }, shape: PictureShape::Classic, reduces_noise: true, ..preset(PicturePreset::Film) };
    assert!(!film.needs_mpv(false, None));
    assert!(!PictureLook { shaders: Some(ShaderSet::anime_4k(1, false)), ..preset(PicturePreset::Own) }.needs_mpv(false, None));
    let own = own(&[&remembers]);
    assert!(own.needs_mpv(false, None) && !PictureLook { shaders: own.shaders.clone(), ..preset(PicturePreset::Film) }.needs_mpv(false, None));
    // PPlay's network for anime goes before it, and that is only in Apple's player. It can't take 4K.
    PictureSettings::ANIME.set(false);
    assert!(own.needs_mpv(true, None));
    PictureSettings::ANIME.set(true);
    assert!(!own.needs_mpv(true, None) && own.needs_mpv(false, None) && own.needs_mpv(true, Some(hevc(3840, 2160, false))));
    assert_eq!(own.needs_mpv(true, Some(h264())), !Shaders::can_upscale_anime(h264()));
    assert!(!PictureLook { upscales: Some(true), ..own }.needs_mpv(false, None));
    assert!(Shaders::problem(&remembers).is_some_and(|problem| problem.needs_mpv) && Shaders::problem("FSRCNNX_x2_16-0-4-1.glsl").is_none());
    Shaders::delete(&remembers);
}

#[test]
fn a_title_keeps_its_own_shaders() {
    let look = own(&["a.glsl"]);
    assert_eq!(serde_json::from_slice::<PictureLook>(&serde_json::to_vec(&look).unwrap()).unwrap(), look);
    assert!(look.own_shaders() == Some(vec!["a.glsl".into()]) && PictureLook { shaders: look.shaders, ..preset(PicturePreset::Film) }.own_shaders().is_none());
    // From before there were any to keep.
    let old = r#"{"preset":"own","colours":{"brightness":0,"contrast":0,"saturation":0,"gamma":0,"hue":0},"shape":"auto","reducesNoise":false}"#;
    assert_eq!(serde_json::from_str::<PictureLook>(old).unwrap(), preset(PicturePreset::Own));
}

#[test]
fn adds_renames_and_deletes() {
    world(0.0);
    seed();
    let first = Shaders::add(TEXT, "test mine.glsl").unwrap();
    assert_eq!(Shaders::add(TEXT, "test mine.glsl").unwrap(), first);
    let other = Shaders::add(&[TEXT, b"// 2"].concat(), "test mine.glsl").unwrap();
    assert!(other == "test mine 2.glsl" && Shaders::is_own(&other) && !Shaders::is_own("CfL_Prediction.glsl"));
    assert_eq!(Shaders::rename(&other, "test mine"), Err(Problem::NameTaken));
    let next = Shaders::rename(&other, "test other").unwrap();
    assert!(Shaders::is_there(&next) && !Shaders::is_there(&other) && Shaders::group(&next) == Group::Yours);
    Shaders::delete(&next);
    assert!(!Shaders::is_there(&next));
    // The app's own stay.
    Shaders::delete("CfL_Prediction.glsl");
    assert!(Shaders::is_there("CfL_Prediction.glsl"));
    assert_eq!(Shaders::add(b"<html>", "a.glsl"), Err(Problem::NotShader));
    Shaders::delete(&first);
}

#[test]
fn a_page_on_git_hub_leads_to_its_file() {
    let link = |text| Shaders::link(text).map(|link| link.to_string());
    assert_eq!(link("https://github.com/a/b/blob/main/x/y.glsl").as_deref(), Some("https://raw.githubusercontent.com/a/b/main/x/y.glsl"));
    assert_eq!(link("https://example.com/y.glsl").as_deref(), Some("https://example.com/y.glsl"));
    assert_eq!(link("hello"), None);
}

#[test]
fn lighter_forms_are_the_same_shaders() {
    Settings::alone();
    let list = |files: &[&str]| -> Vec<String> { files.iter().map(|file| (*file).to_owned()).collect() };
    assert_eq!(ShaderSet::ladder(&ShaderSet::anime_4k(2, true)).len(), 3);
    assert_eq!(ShaderSet::ladder(&list(&["ArtCNN_C4F32_DS.glsl", "a.glsl"])), [list(&["ArtCNN_C4F16_DS.glsl", "a.glsl"]), list(&["ArtCNN_C4F32_DS.glsl", "a.glsl"])]);
    assert_eq!(ShaderSet::ladder(&list(&["a.glsl"])), [list(&["a.glsl"])]);
    // Max as it was kept until 27 December.
    for soft in [false, true] {
        let max = ShaderSet::anime_4k(3, soft);
        let old: Vec<String> = max.iter().map(|file| file.replace("x2_VL", "x2_UL")).collect();
        assert!(old != max && ShaderSet::today(old.clone()) == max && ShaderSet::today(max.clone()) == max);
        assert_eq!(PictureLook { shaders: Some(old.clone()), ..preset(PicturePreset::Own) }.own_shaders(), Some(max));
        let by_hand = [old, list(&["a.glsl"])].concat();
        assert_eq!(ShaderSet::today(by_hand.clone()), by_hand, "who put it together by hand keeps it");
    }
    let title = |files: &[String]| Shaders::title(files, true);
    assert_eq!(title(&ShaderSet::anime_4k(0, false)).as_deref(), Some("Anime4K Fast"));
    assert!(title(&list(&["Deband"])).as_deref() == Some("Smooth colours") && title(&[]).is_none());
}
