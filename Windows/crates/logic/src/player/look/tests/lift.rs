use super::*;
use rustc_hash::FxHashMap;

fn near(one: f32, other: f32) -> bool { (one / other - 1.0).abs() < 0.01 }

/// What films that exist in both have in HDR for these greys, in nits. Here 1 is 100 nits.
#[test]
fn looks_like_an_hdr_release() {
    let steps = [0.1, 0.2, 0.3, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
    for (recipe, all) in [(HDRRecipe::ANIME, [0.631, 2.9, 7.07, 21.8, 32.5, 45.6, 61.2, 79.3, 100.0]), (HDRRecipe::OTHERS, [0.749, 3.42, 8.51, 30.6, 53.3, 91.9, 158.0, 268.0, 450.0])] {
        for (step, nits) in steps.into_iter().zip(all) { assert!(near(recipe.light(step) * 100.0, nits), "{step}: {}", recipe.light(step)) }
    }
}

/// By the title where its two versions, or those of its studio's other films, were compared, or else by whether it is anime.
#[test]
fn each_title_gets_the_recipe_that_comes_closest() {
    let list = br#"[{"imdb": "tt0000007", "recipe": [2.3, 0.85, 0.02, 0.13, 4, 2.7]}, {"imdb": "tt0000008", "recipe": [2.3, 1]}, {"imdb": "tt0000009", "recipe": [2.2, 5, 0, 1, -4.5, 1]}, {"imdb": "tt0000010", "studio": true, "recipe": [2.4, 1, 0, 1, 0, 1]}]"#;
    let titles = HDRRecipe::read(list);
    let mut keys: Vec<&str> = titles.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["tt0000007", "tt0000010"], "the others are broken: figures missing, and white darker than grey");
    assert_eq!(HDRRecipe::best_of(Some("tt0000007"), true, &titles).kind, RecipeKind::Title);
    assert_eq!(HDRRecipe::best_of(Some("tt0000010"), false, &titles).kind, RecipeKind::Studio, "borrowed from other films of its studio");
    assert!(HDRRecipe::best_of(Some("tt0000001"), true, &titles) == HDRRecipe::ANIME && HDRRecipe::best_of(None, false, &FxHashMap::default()) == HDRRecipe::OTHERS);
    // Its colours come as text, and are left out where some are missing.
    for (count, is_kept) in [(6591, true), (6590, false)] {
        use base64::Engine;
        let tints = base64::prelude::BASE64_STANDARD.encode(vec![3u8; count]);
        let one = HDRRecipe::read(format!(r#"[{{"imdb": "tt0000007", "recipe": [2.3, 0.85, 0.02, 0.13, 4, 2.7], "tints": "{tints}"}}]"#).as_bytes());
        assert_eq!(one["tt0000007"].tints.as_ref().map(|tints| tints.len()), is_kept.then_some(6591));
    }
    assert!(HDRRecipe::read(b"").is_empty() && HDRRecipe::ANIME.is_sound() && HDRRecipe::OTHERS.is_sound());
    let own = places::resource("HDRRecipes.json").unwrap();
    let all: Vec<serde_json::Value> = serde_json::from_slice(&own).unwrap();
    assert!(HDRRecipe::titles().len() == all.len() && !all.is_empty());
}

/// Nobody knows how bright the HDR version of a title would be that has none, so the viewer says it.
#[test]
fn hdr_goes_as_far_as_the_viewer_wants() {
    let glow = |brightness, highlights| HDRGlow { brightness, highlights };
    for recipe in [HDRRecipe::ANIME, HDRRecipe::OTHERS] {
        assert_eq!(recipe.with(HDRGlow::default()), recipe);
        let (bright, dim) = (recipe.with(glow(50, 0)), recipe.with(glow(-50, 0)));
        for tone in [0.2, 0.5, 1.0] { assert!(near(bright.light(tone), 2.0 * recipe.light(tone)) && near(dim.light(tone), recipe.light(tone) / 2.0)) }
        let (lights, soft) = (recipe.with(glow(0, 50)), recipe.with(glow(0, -50)));
        assert!(near(lights.light(1.0), 2.0 * recipe.light(1.0)) && near(soft.light(1.0), recipe.light(1.0) / 2.0));
        assert!((lights.light(0.25) / recipe.light(0.25) - 1.0).abs() < 0.05, "shade stays as it was");
        for one in HDRGlow::RANGE.step_by(10) {
            for other in HDRGlow::RANGE.step_by(10) { assert!(recipe.with(glow(one, other)).is_sound()) }
        }
    }
    assert!(HDRLift::Natural.peak(true, glow(0, 50)) == 3.0 && HDRLift::Natural.peak(true, glow(50, 0)) == 2.0);
    for lift in [HDRLift::Natural, HDRLift::Strong] { assert!(lift.peak(false, HDRGlow::default()) < lift.peak(true, HDRGlow::default())) }
    // What was kept before there was such a thing.
    let old = r#"{"preset":"plain","colours":{"brightness":0,"contrast":0,"saturation":0,"gamma":0,"hue":0},"shape":"auto","reducesNoise":false,"lift":"release"}"#;
    assert_eq!(serde_json::from_str::<PictureLook>(old).unwrap().glow, None);
}
