use super::*;
use std::collections::BTreeSet;

const TABLET: Display = Display { width: 2752.0, height: 2064.0, speed: 0.95, is_charging: false, saves_power: false, neural: 0.0, has_extras: false };
const LARGE: Display = Display { has_extras: true, neural: 1.8, ..TABLET };
const FILM: Source = Source { width: 1920, height: 1080, bits: 8, fps: 24.0, megabits: 8.0, kind: Kind::Film, hdr: false, dense: false };
const POOR_ANIME: Source = Source { width: 1280, height: 720, megabits: 1.5, kind: Kind::Anime, ..FILM };
const RAVU: &str = "ravu-zoom-ar-r3.glsl";

fn make(preset: PicturePreset, source: &Source, display: &Display) -> PicturePlan { PicturePlan::make(preset, source, display, Wants::default()) }
fn names(list: &[&str]) -> Vec<String> { list.iter().map(|name| (*name).to_owned()).collect() }

#[test]
fn a_film_gets_the_network_when_there_is_time_for_it() {
    Settings::alone();
    assert_eq!(make(PicturePreset::Automatic, &FILM, &TABLET).luma, Luma::Ravu);
    assert_eq!(make(PicturePreset::Automatic, &FILM, &Display { is_charging: true, ..TABLET }).luma, Luma::Network);
    // Someone who says what it is gets more.
    assert_eq!(make(PicturePreset::Film, &FILM, &TABLET).luma, Luma::Network);
}

#[test]
fn leaves_alone_what_needs_nothing() {
    Settings::alone();
    let plain = PicturePlan::default();
    assert_eq!(make(PicturePreset::Film, &Source { hdr: true, ..FILM }, &TABLET), plain);
    assert_eq!(make(PicturePreset::Film, &Source { width: 3840, height: 2160, ..FILM }, &TABLET), plain);
    assert_eq!(make(PicturePreset::Plain, &FILM, &TABLET), plain);
    assert_eq!(make(PicturePreset::Automatic, &FILM, &Display { saves_power: true, ..TABLET }), plain);
    assert!(plain.shaders().is_empty());
}

#[test]
fn anime_is_restored_and_films_keep_their_colours() {
    Settings::alone();
    assert_eq!(make(PicturePreset::Automatic, &POOR_ANIME, &TABLET).chroma, Chroma::FromLuma);
    assert_eq!(make(PicturePreset::Automatic, &FILM, &TABLET).chroma, Chroma::Plain);
    let restored = make(PicturePreset::AnimeRepair, &POOR_ANIME, &TABLET);
    assert!(restored.luma == Luma::Anime4K && restored.size == 1 && restored.bands == Bands::Strong);
    assert!(restored.shaders().contains(&"Anime4K_Restore_CNN_L.glsl".to_owned()));
}

/// Over the film there is time for more, and a neural engine that does it beside the drawing.
#[test]
fn the_engine_gets_the_large_networks() {
    world(1.0);
    let poor = Source { megabits: 2.0, ..FILM };
    assert!(make(PicturePreset::Film, &poor, &LARGE).luma == Luma::Film && make(PicturePreset::Film, &FILM, &LARGE).luma == Luma::Film);
    assert_eq!(make(PicturePreset::Film, &poor, &TABLET).luma, Luma::Network);
    // For anime it is closer than ArtCNN too, and only who wants it repaired gets that.
    let shaders: Vec<String> = make(PicturePreset::Anime, &POOR_ANIME, &LARGE).shaders().into_iter().filter(|name| !name.starts_with("Deband")).collect();
    assert_eq!(shaders, ["ArtCNN_C4F16_Film.glsl"]);
    assert_eq!(make(PicturePreset::AnimeRepair, &POOR_ANIME, &LARGE).luma, Luma::ArtCNN32Sharp);
    assert_eq!(make(PicturePreset::Cinema, &FILM, &LARGE).shaders(), ["ArtCNN_C4F16_Film.glsl"]);
    assert_eq!(make(PicturePreset::Cinema, &FILM, &TABLET).shaders(), [RAVU]);
    assert!(make(PicturePreset::Saver, &FILM, &LARGE).shaders().is_empty());
    assert_eq!(make(PicturePreset::Saver, &POOR_ANIME, &LARGE).luma, Luma::Ravu);
    // It would need more memory than there is.
    assert_eq!(make(PicturePreset::AnimeRepair, &Source { megabits: 2.0, kind: Kind::Anime, ..FILM }, &LARGE).luma, Luma::ArtCNN16Sharp);
}

/// It was trained for 1080p on an 11-inch iPad, which is 1.26 times as large. The others begin at 1.3 times.
#[test]
fn own_network_begins_earlier() {
    world(1.0);
    let small = Display { width: 2420.0, height: 1668.0, ..LARGE };
    let (anime, film) = (Source { kind: Kind::Anime, ..FILM }, PicturePlan { luma: Luma::Film, ..PicturePlan::default() });
    assert!(make(PicturePreset::Film, &FILM, &small).luma == Luma::Film && make(PicturePreset::Anime, &anime, &small).luma == Luma::Film);
    assert!(film.cost(&FILM, &small) <= PicturePlan::allowance(&FILM, &small, false), "from the battery too");
    assert_eq!(film.lighter().luma, Luma::Ravu);
    // It makes the colour too, so a drawing needs no shader for that, unless someone asks for one.
    assert_eq!(make(PicturePreset::Anime, &Source { megabits: 2.0, ..anime }, &small).chroma, Chroma::Plain);
    let wants = Wants { steps: PictureSteps { chroma: Some(Chroma::Bilateral), ..PictureSteps::default() }, ..Wants::default() };
    assert_eq!(PicturePlan::make(PicturePreset::Anime, &anime, &small, wants).chroma, Chroma::Bilateral);
    let smaller = Display { width: 2240.0, ..small };
    assert_eq!(make(PicturePreset::Film, &FILM, &smaller).luma, Luma::Ravu);
    assert_eq!(make(PicturePreset::Film, &FILM, &Display { neural: 0.0, ..smaller }).luma, Luma::Ravu);
}

/// For who turned it on, PPlay's network for anime goes before all else that enlarges.
#[test]
fn anime_gets_its_own_network() {
    world(1.0);
    seed();
    let (anime, own, on) = (Source { megabits: 2.0, kind: Kind::Anime, ..FILM }, Shaders::FOR_ANIME, Wants { upscales_anime: true, ..Wants::default() });
    let make_on = |preset, source: &Source, display: &Display| PicturePlan::make(preset, source, display, on);
    let others = [FILM, Source { hdr: true, ..anime }, Source { width: 3840, height: 2160, ..anime }, Source { width: 2560, height: 1440, ..anime }];
    for &preset in PicturePreset::ALL {
        let plan = make_on(preset, &anime, &LARGE);
        let networks: Vec<String> = plan.shaders().into_iter().filter(|name| Shaders::group(name) == Group::Sharper).collect();
        assert_eq!(networks, [own], "{preset:?}");
        assert!(!make(preset, &anime, &LARGE).draws_anime);
        // What is too much for a device goes on as with the network for films.
        let ladder = plan.ladder();
        assert!(ladder[0].shaders().is_empty() && ladder.iter().any(|plan| plan.luma == Luma::Ravu && !plan.shaders().contains(&own.to_owned())), "{preset:?}");
        // Whatever isn't drawn, is in HDR, in 4K or as large as the screen stays as it was.
        for other in &others { assert_eq!(make_on(preset, other, &LARGE), make(preset, other, &LARGE), "{preset:?}, {other:?}") }
    }
    // Nothing else is done where nothing else was chosen, and the rest of a preset stays.
    for preset in [PicturePreset::Plain, PicturePreset::Own] {
        let ladder: Vec<Vec<String>> = make_on(preset, &anime, &LARGE).ladder().iter().map(PicturePlan::shaders).collect();
        assert_eq!(ladder, [vec![], names(&[RAVU]), names(&[own])]);
    }
    assert_eq!(make_on(PicturePreset::AnimeRepair, &anime, &LARGE).shaders(), ["Deband strong", own]);
    // A cartoon that somebody wants it for is like anime.
    assert_eq!(make_on(PicturePreset::Plain, &Source { kind: Kind::Drawn, ..anime }, &LARGE).shaders(), [own]);
    let steps = PictureSteps { luma: Some(Luma::Nnedi64), chroma: Some(Chroma::Bilateral), bands: Some(0), ..PictureSteps::default() };
    assert_eq!(PicturePlan::make(PicturePreset::Anime, &anime, &LARGE, Wants { steps, ..on }).shaders(), [own, "KrigBilateral.glsl"]);
    let small = Source { width: 1280, height: 720, ..anime };
    let filled = Wants { fills_in: true, ..on };
    assert_eq!(PicturePlan::make(PicturePreset::Plain, &small, &LARGE, filled).shaders(), [Shaders::BETWEEN_PICTURES, own]);
    // Pictures in between never take the network away. Whether there is time for both is measured while the film plays, and they go first then.
    for (neural, fps) in [(1.0, 24.0), (1.0, 30.0), (1.8, 30.0)] {
        let (plays, slower) = (Source { fps, ..small }, Display { neural, ..LARGE });
        assert_eq!(PicturePlan::make(PicturePreset::Plain, &plays, &slower, filled).shaders(), [Shaders::BETWEEN_PICTURES, own], "{neural}, {fps}");
        assert_eq!(make_on(PicturePreset::Plain, &plays, &slower).shaders(), [own]);
    }
    // Saving power takes away what nobody chose, and this was chosen.
    let saving = Display { saves_power: true, ..LARGE };
    assert!(make_on(PicturePreset::Automatic, &anime, &saving).shaders() == [own] && make_on(PicturePreset::Plain, &anime, &saving).shaders() == [own]);
    assert!(make_on(PicturePreset::Plain, &anime, &Display { neural: 0.0, ..saving }).shaders().is_empty(), "it is made for the neural engine");
}

/// Each place of the slider has a name of its own, and nothing else changes with it.
#[test]
fn lines_can_be_softer_and_bolder() {
    world(1.0);
    seed();
    let anime = Source { megabits: 2.0, kind: Kind::Anime, ..FILM };
    let make = |lines| PicturePlan::make(PicturePreset::Plain, &anime, &LARGE, Wants { upscales_anime: true, lines, ..Wants::default() });
    let plans = AnimeLines::ALL.map(make);
    let files: Vec<String> = plans.iter().flat_map(PicturePlan::shaders).collect();
    assert!(files.iter().collect::<BTreeSet<_>>().len() == 5 && plans.iter().all(|plan| plan.shaders().len() == 1 && plan.ladder().len() == plans[2].ladder().len()));
    assert!(plans[2].shaders() == [Shaders::FOR_ANIME] && plans[2] == make(AnimeLines::default()));
    for file in &files {
        assert!(Shaders::is_there(file) && Shaders::is_for_anime(file) && Shaders::name(file) == "Upscale anime", "{file}");
        assert_eq!(Shaders::all().contains(file), file == Shaders::FOR_ANIME, "one line in the list is enough");
    }
    assert!(!Shaders::is_for_anime("ArtCNN_C4F16_Film.glsl") && !Shaders::is_for_anime("ArtCNN_C4F16_Anime mine.glsl"), "a viewer's own file stays in the list");
}

/// The iPads that people have, from the battery: how fast their graphics chip and their neural engine are.
#[test]
fn an_ipad_on_battery_has_time_for_anime() {
    world(1.0);
    seed();
    let (anime, on) = (Source { megabits: 4.0, kind: Kind::Anime, ..FILM }, Wants { upscales_anime: true, ..Wants::default() });
    for (speed, neural) in [(0.55, 1.0), (0.75, 1.2), (0.85, 1.2), (0.95, 1.8)] {
        for (width, height) in [(2388.0, 1668.0), (2732.0, 2048.0)] {
            let display = Display { width, height, speed, neural, has_extras: true, ..TABLET };
            for &preset in PicturePreset::ALL { assert!(PicturePlan::make(preset, &anime, &display, on).draws_anime, "{preset:?}") }
            // There is no time for twice as many pictures, so all is as without it.
            let fast = Source { fps: 60.0, ..anime };
            assert_eq!(PicturePlan::make(PicturePreset::Anime, &fast, &display, on), make(PicturePreset::Anime, &fast, &display));
        }
    }
}

/// The neural engine and the graphics chip each have the time for themselves, up to 30 pictures a second.
#[test]
fn an_m1_has_time_for_anime_of_every_usual_pace() {
    world(1.0);
    for fps in [24000.0 / 1001.0, 24.0, 25.0, 30000.0 / 1001.0] {
        let anime = Source { megabits: 4.0, kind: Kind::Anime, fps, ..FILM };
        let draws = |speed, neural| {
            let display = Display { width: 2388.0, height: 1668.0, speed, neural, has_extras: true, ..TABLET };
            PicturePlan::make(PicturePreset::Plain, &anime, &display, Wants { upscales_anime: true, ..Wants::default() }).draws_anime
        };
        assert!(draws(0.55, 1.0));
        assert!(!draws(0.55, 0.5), "the neural engine is too slow");
        assert!(!draws(0.1, 1.0), "the graphics chip is");
    }
}

#[test]
fn what_is_fixed_by_hand_stays() {
    Settings::alone();
    let steps = PictureSteps { luma: Some(Luma::Nnedi64), chroma: Some(Chroma::Bilateral), bands: Some(0), sharpens: true, ..PictureSteps::default() };
    let wants = Wants { steps, ..Wants::default() };
    assert_eq!(PicturePlan::make(PicturePreset::Film, &FILM, &TABLET, wants).shaders(), ["nnedi3-nns64-win8x4.glsl", "KrigBilateral.glsl", "adaptive-sharpen.glsl"]);
    assert!(PicturePlan::make(PicturePreset::Plain, &FILM, &TABLET, wants).shaders().is_empty());
    assert!(!steps.are_automatic() && PictureSteps::default().are_automatic());
}

/// What a device that can't keep up goes through.
#[test]
fn every_step_is_lighter_until_nothing_is_left() {
    Settings::alone();
    for source in [FILM, Source { width: 1280, height: 720, kind: Kind::Anime, ..FILM }, Source { width: 720, height: 480, kind: Kind::Drawn, ..FILM }] {
        for display in [TABLET, LARGE] {
            for &preset in PicturePreset::ALL {
                let plan = make(preset, &source, &display);
                assert!(plan.lighter_by(12).shaders().is_empty());
                assert!(plan.ladder()[0].shaders().is_empty() && plan.ladder().last() == Some(&plan));
                for step in 0..12 { assert!(plan.lighter_by(step + 1).cost(&source, &display) <= plan.lighter_by(step).cost(&source, &display)) }
            }
        }
    }
}

/// A name that isn't in the app would silently do nothing.
#[test]
fn all_shaders_are_there() {
    world(0.0);
    seed();
    let mut names: BTreeSet<String> = ShaderSet::ready().into_iter().flat_map(|set| set.files).collect();
    for &luma in Luma::ALL.iter().filter(|luma| !luma.needs_apple()) {
        names.extend(PicturePlan { luma, keeps_texture: true, sharpens: true, ..PicturePlan::default() }.shaders());
    }
    for &chroma in Chroma::ALL { names.extend(PicturePlan { chroma, ..PicturePlan::default() }.shaders()) }
    names.extend(PicturePlan { luma: Luma::Film, draws_anime: true, ..PicturePlan::default() }.shaders());
    let all: BTreeSet<String> = Shaders::all().into_iter().collect();
    assert!(names.contains(Shaders::FOR_ANIME));
    assert_eq!(names.difference(&all).collect::<Vec<_>>(), Vec::<&String>::new());
}

#[test]
fn a_shader_is_recognised() {
    Settings::alone();
    assert!(Shaders::is_shader_text(b"// by me\n//!HOOK LUMA\n"));
    assert!(!Shaders::is_shader_text(b"<html>"));
    assert_eq!(Shaders::name("Anime4K_Restore_CNN_M.glsl"), "Anime4K Restore CNN M");
    assert!(Shaders::name(Shaders::FOR_ANIME) == "Upscale anime" && Shaders::title(&["Deband", Shaders::FOR_ANIME], true).as_deref() == Some("Upscale anime"));
    assert_eq!(PictureState::Working(names(&[Shaders::FOR_ANIME])).short(false).as_deref(), Some("Upscale cartoon"), "the name of the switch that turned it on");
    assert!(Shaders::about(Shaders::FOR_ANIME) != Shaders::about("ArtCNN_C4F16.glsl") && Shaders::group(Shaders::FOR_ANIME) == Group::Sharper);
}

#[test]
fn chips() {
    assert_eq!(PicturePlan::speed_of_chip("Apple M4 GPU"), 0.95);
    assert_eq!(PicturePlan::speed_of_chip("Apple A17 Pro GPU"), 0.45);
    assert_eq!(PicturePlan::speed_of_chip("Apple A12 GPU"), 0.2);
}

#[test]
fn says_what_it_does() {
    assert_eq!(PictureState::Plain.words(), None);
    assert_eq!(PictureState::Working(names(&["Deband", "FSRCNNX_x2_16-0-4-1.glsl"])).words().as_deref(),
               Some("For this film PPlay enlarges it more finely and smooths bands in the sky and in shadows."));
    assert_eq!(PictureState::Working(names(&["mine.glsl"])).words().as_deref(), Some("Your shaders are on."));
}

/// Only what was left out for being much work can be kept on anyway.
#[test]
fn says_where_the_device_eased_off() {
    Settings::alone();
    let without = PictureState::WithoutBetweens(names(&[Shaders::FOR_ANIME]));
    for state in [PictureState::Lighter(vec![]), PictureState::Lighter(names(&["mine.glsl"])), without.clone(), PictureState::TooMuch] {
        assert!(state.eased_off() && state.words().is_some());
    }
    // The network itself does all that it can, so it isn't called lighter.
    assert_eq!(without.short(true).as_deref(), Some("Upscale anime"));
    assert_eq!(without.words().as_deref(), Some("For this film PPlay enlarges it more finely. This device can’t do more with it."));
    for state in [PictureState::Plain, PictureState::LeftAlone { hdr: true }, PictureState::Preparing(vec![]), PictureState::Working(vec![]),
                  PictureState::Working(names(&["mine.glsl"])), PictureState::Stopped("Too warm".into()), PictureState::Elsewhere(String::new())] {
        assert!(!state.eased_off());
    }
}

/// Pictures in between give way without a word, and then nothing may say that they are made.
#[test]
fn doesnt_name_pictures_in_between_that_gave_way() {
    Settings::alone();
    let (between, network) = (Shaders::BETWEEN_PICTURES, "ArtCNN_C4F16_Film.glsl");
    let film = PictureState::Working(names(&[between, "Deband light", network]));
    assert_eq!(film.words().as_deref(), Some("For this film PPlay enlarges it more finely, smooths bands in the sky and in shadows and makes a picture between every two."));
    assert_eq!(film.leaving_out_betweens(), PictureState::Working(names(&["Deband light", network])));
    assert_eq!(film.leaving_out_betweens().words().as_deref(), Some("For this film PPlay enlarges it more finely and smooths bands in the sky and in shadows."));
    assert_eq!(film.leaving_out_betweens().short(true), film.short(true));
    // Where they were all there was.
    let alone = PictureState::Working(names(&[between]));
    assert!(alone.short(true).as_deref() == Some("Smoother motion") && alone.leaving_out_betweens().short(true).is_none());
    assert_eq!(alone.leaving_out_betweens().words().as_deref(), Some("This was too much work for this device, so the film plays as it was made."));
    // It was eased off before, and stays so.
    assert_eq!(PictureState::Lighter(names(&[between, network])).leaving_out_betweens(), PictureState::Lighter(names(&[network])));
    for state in [PictureState::Plain, PictureState::Preparing(names(&[between])), PictureState::Working(vec![]), PictureState::WithoutBetweens(names(&[Shaders::FOR_ANIME])),
                  PictureState::TooMuch, PictureState::Stopped("Too warm".into())] {
        assert_eq!(state.leaving_out_betweens(), state);
    }
}

/// Few enough to see at a glance, and never without the one that is on.
#[test]
fn a_few_come_first() {
    use PicturePreset::*;
    assert_eq!(PicturePreset::few(Kind::Film, None), [Plain, Automatic, Film, Saver]);
    assert_eq!(PicturePreset::few(Kind::Anime, Some(Anime)), [Plain, Automatic, Anime, Saver]);
    assert_eq!(PicturePreset::few(Kind::Drawn, Some(Cinema)), [Plain, Automatic, Drawn, Saver, Cinema]);
    assert_eq!(PicturePreset::few(Kind::Film, Some(Own)).last(), Some(&Own));
}

#[test]
fn only_the_preset_is_on_the_first_page() {
    let mut look = PictureLook { preset: Some(PicturePreset::Film), ..PictureLook::default() };
    assert!(!look.is_plain() && look.is_plain_apart_from_preset());
    look.upscales = Some(true);
    assert!(look.is_plain_apart_from_preset());
    let changes: [fn(&mut PictureLook); 4] = [|look| look.reduces_noise = true, |look| look.colours.contrast = 5, |look| look.shape = PictureShape::Wide, |look| look.lift = Some(HDRLift::Off)];
    for change in changes {
        let mut other = look.clone();
        change(&mut other);
        assert!(!other.is_plain_apart_from_preset());
    }
}
