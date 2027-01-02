use super::*;
use pplay_draw::geom::{Size, size};

const SIZE: Size = Size { w: 2752.0, h: 1548.0 };

/// How a film is drawn in the Swift tests: 24 pictures a second, 8 megabits.
struct Shown<'a> { film: Film, look: &'a PictureLook, known: KnownTitle<'a>, shows_hdr: bool, room: FilmRoom, grain: FilmGrain, fps: f64 }

fn shown(film: Film, look: &PictureLook) -> Shown<'_> {
    Shown { film, look, known: KnownTitle::default(), shows_hdr: false, room: FilmRoom::Bright, grain: FilmGrain::Off, fps: 24.0 }
}

impl<'a> Shown<'a> {
    fn anime(mut self, is: bool) -> Shown<'a> { self.known.is_anime = Some(is); self }
    fn drawn(mut self, is: bool) -> Shown<'a> { self.known.is_drawn = Some(is); self }
    fn hdr(mut self) -> Shown<'a> { self.shows_hdr = true; self }
    fn room(mut self, room: FilmRoom) -> Shown<'a> { self.room = room; self }
    fn grain(mut self, grain: FilmGrain) -> Shown<'a> { self.grain = grain; self }
    fn wish(self) -> Wish {
        let effects = FilmEffects { known: self.known, shows_hdr: self.shows_hdr, ..FilmEffects::new(self.film, self.fps, 8.0, self.look) };
        effects.wish_in(SIZE, self.room, self.grain)
    }
}

fn wish(film: Film, look: &PictureLook) -> Wish { shown(film, look).wish() }
fn plain_drawing() -> Vec<Vec<String>> { vec![vec![]] }
fn fits() -> Film { Film { width: 2752, height: 1548, ..h264() } }
fn lifted(lift: HDRLift) -> PictureLook { PictureLook { lift: Some(lift), ..preset(PicturePreset::Plain) } }

#[test]
fn only_ordinary_films_get_the_contrast_of_the_room() {
    world(1.0);
    let plain = preset(PicturePreset::Plain);
    assert!(wish(fits(), &plain).is_empty());
    let dark = shown(fits(), &plain).room(FilmRoom::Dark).wish();
    assert!(dark.sizes == plain_drawing() && dark.room == FilmRoom::Dark, "it has to be drawn for that");
    assert_eq!(shown(h264(), &plain).room(FilmRoom::Dim).wish().names(), wish(h264(), &plain).names());
    assert!(shown(hevc(1920, 1080, true), &plain).room(FilmRoom::Dark).wish().is_empty(), "HDR says itself how bright it is");
    assert_eq!(shown(fits(), &lifted(HDRLift::Natural)).hdr().room(FilmRoom::Dark).wish().room, FilmRoom::Dark);
    assert_eq!(shown(fits(), &lifted(HDRLift::Release)).hdr().room(FilmRoom::Dark).wish().room, FilmRoom::Bright, "releases have their own");
    // The usual one draws no film that is left alone for want of time or power. Whoever chose another has it everywhere.
    for (kind, fps, room) in [(PicturePreset::Plain, 24.0, FilmRoom::USUAL), (PicturePreset::Plain, 50.0, FilmRoom::Bright), (PicturePreset::Saver, 24.0, FilmRoom::Bright)] {
        let look = preset(kind);
        assert_eq!(Shown { fps, ..shown(fits(), &look) }.room(FilmRoom::USUAL).wish().room, room, "{kind:?}");
        assert_eq!(Shown { fps, ..shown(fits(), &look) }.room(FilmRoom::Dark).wish().room, FilmRoom::Dark);
    }
}

/// Whatever draws a film gets it as it is stored, and a phone stores it lying on its side.
#[test]
fn a_turned_video_is_never_drawn() {
    world(1.0);
    let (turned, plain, mine) = (Film { is_turned: true, ..h264() }, preset(PicturePreset::Plain), own(&["CfL_Prediction.glsl"]));
    seed();
    assert!(!shown(h264(), &plain).room(FilmRoom::Dim).grain(FilmGrain::Fine).wish().is_empty());
    assert!(shown(turned, &plain).room(FilmRoom::Dim).grain(FilmGrain::Fine).wish().is_empty());
    assert!(!shown(turned, &plain).room(FilmRoom::Dim).wish().is_lying, "nobody asked for anything");
    let bright = PictureLook { colours: PictureColours { brightness: 30, ..PictureColours::default() }, ..PictureLook::default() };
    assert!(wish(turned, &mine).is_empty() && wish(turned, &mine).is_lying && wish(turned, &bright).is_lying);
    assert!(matches!(wish(turned, &mine).first_state(turned), PictureState::Elsewhere(_)));
}

#[test]
fn only_filmed_ones_get_grain() {
    world(1.0);
    let plain = preset(PicturePreset::Plain);
    let fine = || shown(fits(), &plain).grain(FilmGrain::Fine);
    assert!(fine().wish().grain == FilmGrain::Fine && fine().wish().sizes == plain_drawing(), "it has to be drawn for that");
    assert_eq!(shown(h264(), &plain).grain(FilmGrain::Strong).wish().names(), wish(h264(), &plain).names());
    assert!(fine().anime(true).wish().is_empty() && fine().drawn(true).wish().is_empty());
    assert!(shown(hevc(1920, 1080, true), &plain).grain(FilmGrain::Fine).wish().is_empty() && wish(fits(), &plain).grain == FilmGrain::Off);
}

#[test]
fn only_ordinary_films_are_lifted_to_hdr() {
    world(1.0);
    seed();
    let natural = lifted(HDRLift::Natural);
    assert!(shown(h264(), &natural).hdr().wish().lift == HDRLift::Natural && !shown(h264(), &natural).hdr().wish().is_empty());
    assert_eq!(wish(h264(), &natural).lift, HDRLift::Off, "this screen can't");
    assert_eq!(shown(h264(), &lifted(HDRLift::Release)).hdr().wish().lift, HDRLift::Release);
    // What was once a choice of its own, kept from an earlier version.
    assert!(HDRLift::from_kept("adaptive") == Some(HDRLift::Release) && HDRLift::from_kept("?").is_none());
    assert_eq!(serde_json::from_str::<Vec<HDRLift>>(r#"["adaptive", "strong"]"#).unwrap(), [HDRLift::Release, HDRLift::Strong]);
    let left = shown(hevc(1920, 1080, true), &natural).anime(true).hdr().wish();
    assert!(left.is_empty() && left.lift == HDRLift::Off && left.is_drawn, "it is in HDR already");
    // What was filmed is treated with more care, also while nobody knows what it is.
    assert!(shown(h264(), &natural).anime(true).hdr().wish().is_drawn && shown(h264(), &natural).drawn(true).hdr().wish().is_drawn);
    assert!(!shown(h264(), &natural).hdr().wish().is_drawn && !shown(h264(), &natural).anime(false).drawn(false).hdr().wish().is_drawn);
    // It goes on top of shaders.
    let look = PictureLook { lift: Some(HDRLift::Strong), ..own(&["CfL_Prediction.glsl"]) };
    let both = shown(h264(), &look).hdr().wish();
    assert!(both.lift == HDRLift::Strong && both.names() == ["CfL_Prediction.glsl"]);
    assert_eq!(both.words(both.names(), 3.0), "CfL Prediction, HDR, up to 3.0 times as bright as white");
}

#[test]
fn the_recipe_goes_with_the_title() {
    world(1.0);
    let look = lifted(HDRLift::Release);
    assert_eq!(shown(h264(), &look).anime(true).hdr().wish().recipe, HDRRecipe::ANIME);
    assert!(shown(h264(), &look).drawn(true).hdr().wish().recipe == HDRRecipe::OTHERS && shown(h264(), &look).hdr().wish().recipe == HDRRecipe::OTHERS);
    let (title, recipe) = HDRRecipe::titles().iter().next().unwrap();
    let known = KnownTitle { imdb: Some(title), is_anime: Some(true), is_drawn: None };
    assert_eq!(&Shown { known, ..shown(h264(), &look) }.hdr().wish().recipe, recipe);
    let glow = HDRGlow { brightness: 20, highlights: 0 };
    let bright = PictureLook { glow: Some(glow), ..look };
    let made = shown(h264(), &bright).hdr().wish();
    assert!(made.glow == glow && made.recipe == HDRRecipe::OTHERS.with(glow));
}

#[test]
fn steps_are_smoothed_where_eight_bits_leave_them() {
    world(0.0);
    seed();
    let mine = PictureLook { shaders: Some(ShaderSet::anime_4k(2, false)), ..preset(PicturePreset::Own) };
    let (plain, ten) = (preset(PicturePreset::Plain), hevc(1920, 1080, false));
    let tinted = PictureLook { colours: PictureColours { hue: 3, ..PictureColours::default() }, ..plain.clone() };
    assert!(wish(h264(), &mine).is_smooth && wish(h264(), &tinted).is_smooth);
    assert!(wish(h264(), &plain).is_smooth, "enlarged that much it is drawn here");
    assert!(!wish(fits(), &plain).is_smooth, "nothing is drawn");
    assert!(wish(Film { width: 2560, height: 1440, ..h264() }, &plain).is_smooth, "sized here, it gets that too");
    assert!(!wish(h264(), &preset(PicturePreset::Cinema)).is_smooth, "as it was made");
    assert!(!wish(h264(), &own(&["Deband"])).is_smooth, "it is done already");
    assert!(!wish(ten, &mine).is_smooth && !wish(hevc(1920, 1080, true), &mine).is_smooth);
}

#[test]
fn only_drawings_are_held() {
    world(0.0);
    seed();
    let (mine, plain) = (PictureLook { shaders: Some(ShaderSet::anime_4k(3, false)), ..preset(PicturePreset::Own) }, preset(PicturePreset::Plain));
    assert!(wish(h264(), &mine).is_held && shown(h264(), &plain).anime(true).wish().is_held && wish(h264(), &preset(PicturePreset::Anime)).is_held);
    assert!(!wish(h264(), &preset(PicturePreset::Film)).is_held && !wish(h264(), &PictureLook { reduces_noise: true, ..plain }).is_held);
    assert!(!wish(hevc(1920, 1080, true), &mine).is_held);
}

#[test]
fn the_setting_is_for_all_ordinary_films() {
    world(0.0);
    let look = PictureLook::default();
    PictureSettings::set_lift(HDRLift::Natural);
    assert!(look.lifted(false) == HDRLift::Natural && look.lifted(true) == HDRLift::Off);
    assert_eq!(lifted(HDRLift::Off).lifted(false), HDRLift::Off);
    assert_eq!(lifted(HDRLift::Strong).lifted(true), HDRLift::Strong);
    assert_eq!(shown(h264(), &look).anime(false).hdr().wish().lift, HDRLift::Natural);
    PictureSettings::set_lift(HDRLift::Off);
    assert_eq!(look.lifted(false), HDRLift::Off);
}

#[test]
fn films_in_4k_are_made_smaller_here() {
    world(1.0);
    PictureSettings::SHARP_HDR.set(false);
    for kind in [PicturePreset::Plain, PicturePreset::Automatic, PicturePreset::Film] {
        let wish = wish(hevc(3840, 2160, false), &preset(kind));
        assert!(wish.sizes == plain_drawing() && wish.is_quiet && !wish.is_left_alone, "{kind:?}");
    }
    assert!(wish(hevc(3840, 2160, false), &preset(PicturePreset::Saver)).is_empty());
    PictureSettings::SHARP_HDR.set(true);
    // Then nothing is drawn over them.
    for dolby_profile in [0, 8] {
        let (film, look) = (Film { dolby_profile, ..hevc(3840, 2160, true) }, PictureLook::default());
        assert!(wish(film, &preset(PicturePreset::Plain)).is_empty());
        let effects = FilmEffects::new(film, 24.0, 30.0, &look);
        assert!(effects.shrinks(SIZE) && !effects.shrinks(size(3840.0, 2160.0)));
        PictureSettings::SHARP_HDR.set(false);
        assert!(!effects.shrinks(SIZE), "not for who turned it off");
        PictureSettings::SHARP_HDR.set(true);
    }
}

/// Close to the size of the screen the plain way is at its softest.
#[test]
fn films_of_nearly_the_right_size_are_sized_here() {
    world(1.0);
    for (width, height) in [(2560, 1440), (2880, 1620), (4096, 2304)] {
        let film = Film { width, height, ..h264() };
        let plain = wish(film, &preset(PicturePreset::Plain));
        assert!(plain.sizes == plain_drawing() && plain.is_quiet && !plain.is_left_alone, "{width}");
        assert!(wish(film, &preset(PicturePreset::Saver)).is_empty(), "{width}");
    }
    assert!(wish(fits(), &preset(PicturePreset::Plain)).is_empty(), "it fits as it is");
    // On an iPad with 3.3 million dots: an M1 Pro and an M1 have the time for 60 pictures a second in HDR, a phone from 2020 hasn't.
    for speed in [1.0, 0.55] { assert!(FilmEffects::has_time(60.0, true, 3.3e6, speed) && FilmEffects::has_time(60.0, false, 3.3e6, speed)) }
    assert!(!FilmEffects::has_time(60.0, true, 3.3e6, 0.25) && !FilmEffects::has_time(60.0, false, 3.3e6, 0.25) && !FilmEffects::has_time(120.0, true, 3.3e6, 1.0));
    for is_hdr in [true, false] { assert!(FilmEffects::has_time(24.0, is_hdr, 3.3e6, 0.25)) }
    // A screen with 5K is for an M1 Pro, one with 4K for any.
    assert!(FilmEffects::has_time(24.0, true, 14.7e6, 1.0) && !FilmEffects::has_time(24.0, true, 14.7e6, 0.55));
    assert!(FilmEffects::has_time(24.0, true, 8.3e6, 0.25));
}

#[test]
fn films_with_fewer_bits_get_more_of_lights_detail() {
    let dense = |megabits| FilmEffects::colour_detail(hevc(3840, 2160, true), 24.0, megabits);
    let ordinary = |megabits| FilmEffects::colour_detail(Film { bits: 10, ..h264() }, 24.0, megabits);
    assert!(dense(0.0) == 1.0 && dense(80.0) == 1.0, "nobody said how many, or there are many");
    assert!((dense(15.0) - 2.3).abs() < 0.001 && dense(50.0) > 1.2 && dense(50.0) < 1.9);
    assert!((ordinary(5.0) - 3.0).abs() < 0.001 && ordinary(110.0) == 1.0);
}

#[test]
fn films_in_hdr_below_4k_are_enlarged_here() {
    let grows = |film: Film, fps: f64, width: f64| {
        let (size, look) = (size(width, width * film.height as f64 / film.width as f64), PictureLook::default());
        FilmEffects::new(film, fps, 8.0, &look).enlarges_hdr(size)
    };
    let film = hevc(1920, 804, true);
    for can in [true, false] {
        world(if can { 1.0 } else { 0.0 });
        PictureSettings::SHARP_HDR.set(true);
        assert_eq!(grows(film, 24.0, 2420.0), can);
        assert!(!grows(film, 50.0, 2420.0) && !grows(film, 24.0, 2000.0));
        // What the network can't take gets larger in the plain way, and a film with as many dots as its place gets better colour.
        for (width, is_hdr, to) in [(1920, true, 2420.0), (2560, true, 3840.0), (3840, true, 3840.0), (1920, false, 2420.0), (3840, true, 2420.0)] {
            let look = PictureLook::default();
            let effects = FilmEffects::new(hevc(width, width * 9 / 16, is_hdr), 24.0, 8.0, &look);
            assert_eq!(effects.grows_hdr(size(to, to * 9.0 / 16.0)), is_hdr && to >= width as f64, "{width} to {to}");
        }
        assert!(!grows(hevc(1920, 804, false), 24.0, 2420.0) && grows(hevc(2560, 1440, true), 24.0, 3840.0) == can);
        PictureSettings::SHARP_HDR.set(false);
        assert!(!grows(film, 24.0, 2420.0), "not for who turned it off");
        PictureSettings::SHARP_HDR.reset();
        assert_eq!(grows(film, 24.0, 2420.0), can, "on at first");
    }
}

#[test]
fn each_kind_of_film_gets_what_it_can_have() {
    let (bright, dolby) = (hevc(3840, 2160, true), Film { dolby_profile: 8, ..hevc(3840, 2160, true) });
    let (mine, plain) = (own(&["CfL_Prediction.glsl"]), preset(PicturePreset::Plain));
    for neural in [0.0, 1.0, 1.8] {
        world(neural);
        seed();
        assert!(!wish(h264(), &preset(PicturePreset::Film)).names().is_empty());
        // As it was made, it is still enlarged better than the plain way does, and one that needs no enlarging is left alone.
        let made = wish(h264(), &plain);
        assert!(made.sizes[0].is_empty() && made.sizes[1] == ["ravu-zoom-ar-r3.glsl"] && made.is_quiet);
        // The network comes on top where it is fast enough for that.
        assert!(made.sizes.len() == 2 || made.sizes.len() == 3 && made.names() == ["ArtCNN_C4F16_Film.glsl"] && neural > 0.0);
        assert!(!wish(h264(), &preset(PicturePreset::Film)).is_quiet && !wish(h264(), &mine).is_quiet);
        assert!(wish(fits(), &plain).is_empty());
        let coloured = |colours| PictureLook { colours, ..plain.clone() };
        assert_eq!(wish(fits(), &coloured(PictureColours { hue: 3, ..PictureColours::default() })).sizes, plain_drawing());
        // Presets leave it alone, and what the viewer picks by hand counts.
        assert!(wish(bright, &preset(PicturePreset::Film)).is_empty() && wish(bright, &preset(PicturePreset::Film)).is_left_alone);
        assert_eq!(wish(bright, &mine).names(), ["CfL_Prediction.glsl"]);
        assert_eq!(wish(bright, &own(&["Strong detail"])).effect, Some(1));
        assert_eq!(wish(bright, &coloured(PictureColours { brightness: 5, ..PictureColours::default() })).effect, Some(3));
        assert!(wish(dolby, &plain).is_empty() && wish(dolby, &plain).dolby.is_none());
        assert_eq!(wish(dolby, &mine).dolby, Some(PictureSettings::dolby()));
        let gone = own(&["not there.glsl"]);
        assert!(wish(dolby, &gone).is_empty());
        assert_eq!(FilmEffects::new(dolby, 24.0, 8.0, &gone).unused(), [("not there.glsl".to_owned(), "not there isn’t used. It isn’t there any more.".to_owned())]);
        // In HDR the noise comes off where the film is made smaller, unless something is drawn anyway.
        let less = |look: &PictureLook| PictureLook { reduces_noise: true, ..look.clone() };
        let quiet = wish(dolby, &less(&plain));
        assert!(quiet.is_empty() == quiet.quiets && (quiet.quiets || quiet.names() == [Shaders::LESS_NOISE]));
        assert_eq!(wish(dolby, &less(&mine)).names(), [Shaders::LESS_NOISE, "CfL_Prediction.glsl"]);
        assert_eq!(wish(h264(), &less(&plain)).names(), [Shaders::LESS_NOISE]);
    }
}

/// One switch for all anime. Where no neural engine runs the network, nothing changes with it.
#[test]
fn upscale_anime_is_only_for_anime() {
    let shaders = Some(ShaderSet::anime_4k(1, false));
    let mine = PictureLook { shaders: shaders.clone(), ..preset(PicturePreset::Own) };
    let looks = [preset(PicturePreset::Plain), preset(PicturePreset::Automatic), mine.clone(), preset(PicturePreset::AnimeRepair),
                 PictureLook { reduces_noise: true, ..preset(PicturePreset::Plain) }];
    let others = [hevc(1920, 1080, true), hevc(3840, 2160, false)];
    let all = |film: Film, is_anime: Option<bool>| -> Vec<Wish> {
        looks.iter().map(|look| Shown { known: KnownTitle { is_anime, ..KnownTitle::default() }, ..shown(film, look) }.wish()).collect()
    };
    for neural in [0.0, 1.0] {
        world(neural);
        seed();
        assert_eq!(PictureSettings::upscales_anime(), PictureSettings::USUALLY_UPSCALES_ANIME);
        PictureSettings::ANIME.set(false);
        let unsure = || [None, Some(false)].map(|is_anime| all(h264(), is_anime));
        let (off, films, left) = (all(h264(), Some(true)), unsure(), others.map(|film| all(film, Some(true))));
        assert!(!off.iter().any(|wish| wish.sizes.iter().flatten().any(|name| name == Shaders::FOR_ANIME)));
        assert_eq!(Some(off[2].names()), shaders.as_deref());

        PictureSettings::ANIME.set(true);
        assert_eq!(unsure(), films, "not anime, or nobody knows");
        assert_eq!(others.map(|film| all(film, Some(true))), left, "in HDR and in 4K");
        let on = all(h264(), Some(true));
        assert_eq!(Shaders::can_upscale_anime(h264()), neural > 0.0);
        if neural == 0.0 {
            assert_eq!(on, off);
            continue;
        }
        for index in [0, 2] {
            assert_eq!(on[index].sizes, [vec![], vec!["ravu-zoom-ar-r3.glsl".to_owned()], vec![Shaders::FOR_ANIME.to_owned()]]);
            assert!(!on[index].is_quiet && on[index].is_held);
        }
        for index in [1, 3] {
            let (last, rest) = on[index].names().split_last().unwrap();
            assert!(last == Shaders::FOR_ANIME && rest.iter().all(|name| name.starts_with("Deband")));
        }
        assert_eq!(on[4].names(), [Shaders::LESS_NOISE, Shaders::FOR_ANIME]);
        // Colours only go back to their place where the network draws the film.
        assert!(on.iter().all(|wish| wish.upscales) && !off.iter().chain(films.iter().flatten()).chain(left.iter().flatten()).any(|wish| wish.upscales));
        assert_eq!(shown(h264(), &PictureLook { reduces_noise: true, ..mine.clone() }).anime(true).wish().names(), [Shaders::LESS_NOISE, Shaders::FOR_ANIME]);
    }
}

/// Nobody says of a link what it is. What is known goes before the preset.
#[test]
fn the_preset_says_what_nobody_knows() {
    world(1.0);
    seed();
    let kinds = [(PicturePreset::Anime, Kind::Anime), (PicturePreset::AnimeRepair, Kind::Anime), (PicturePreset::Drawn, Kind::Drawn), (PicturePreset::Film, Kind::Film),
                 (PicturePreset::Plain, Kind::Film)];
    for (kind, is) in kinds {
        let look = preset(kind);
        let wanted = PictureLook { upscales: Some(true), ..look.clone() };
        assert_eq!(look.kind(KnownTitle::default()), is, "{kind:?}");
        assert!(!wish(h264(), &look).is_drawn, "as before while it is off");
        assert_eq!(look.kind(KnownTitle { is_anime: Some(true), ..KnownTitle::default() }), Kind::Anime);
        assert_eq!(look.kind(KnownTitle { is_drawn: Some(true), ..KnownTitle::default() }), Kind::Drawn);
        assert_eq!(look.kind(KnownTitle { is_drawn: Some(false), ..KnownTitle::default() }), Kind::Film);
        assert!(!shown(h264(), &wanted).anime(false).wish().upscales, "a film with actors");
        // One that leaves it open doesn't take the network away again.
        let on = wish(h264(), &wanted);
        assert!(on.upscales == (kind != PicturePreset::Film) && on.is_drawn == on.upscales, "{kind:?}");
    }
}

/// Nobody knows of a cartoon whether it is drawn with lines, so it only gets the network for anime if the viewer says so for it.
#[test]
fn a_cartoon_is_upscaled_when_it_is_wanted() {
    let (plain, wanted) = (preset(PicturePreset::Plain), PictureLook { upscales: Some(true), ..preset(PicturePreset::Plain) });
    for neural in [0.0, 1.0] {
        world(neural);
        seed();
        PictureSettings::ANIME.set(true);
        assert_eq!(serde_json::from_slice::<PictureLook>(&serde_json::to_vec(&wanted).unwrap()).unwrap(), wanted);
        assert!(!wanted.is_plain() && !wanted.needs_mpv(false, None));
        let usual = shown(h264(), &plain).anime(false).drawn(true).wish();
        assert!(!usual.sizes.iter().flatten().any(|name| name == Shaders::FOR_ANIME), "the switch for anime isn't for it");
        let cartoon = || shown(h264(), &wanted).anime(false).drawn(true).wish();
        if neural == 0.0 {
            assert_eq!(cartoon(), usual);
            continue;
        }
        for on in [true, false] {
            PictureSettings::ANIME.set(on);
            assert_eq!(cartoon().names(), [Shaders::FOR_ANIME]);
        }
        assert_eq!(shown(h264(), &wanted).anime(false).drawn(false).wish().names(), shown(h264(), &plain).anime(false).drawn(false).wish().names(), "a film with actors");
        for lines in AnimeLines::ALL {
            Settings::set("AnimeLines", lines.raw());
            assert!(PictureSettings::anime_lines() == lines && cartoon().names() == [Shaders::for_anime(lines)]);
        }
        Settings::set("AnimeLines", 9_i64);
        assert_eq!(PictureSettings::anime_lines(), AnimeLines::Natural);
    }
}

#[test]
fn what_follows_from_a_fault() {
    let mine = Wish { sizes: vec![vec!["mine.glsl".to_owned()]], ..Wish::default() };
    let after = DrawingFault::NoPictures.after(&mine, true, 2);
    assert!(after.state.is_none() && after.tries_again == Some(std::time::Duration::from_secs(6)));
    assert!(DrawingFault::NoPictures.after(&mine, true, 3).state == Some(PictureState::TooMuch));
    let slow = DrawingFault::TooSlow.after(&mine, true, 0);
    assert!(slow.state == Some(PictureState::TooMuch) && slow.notice.is_some() && slow.is_told_once);
    assert!(DrawingFault::TooSlow.after(&Wish { is_quiet: true, ..mine.clone() }, true, 0).notice.is_none());
    for (fault, keeps_size) in [(DrawingFault::TooWarm, false), (DrawingFault::Broken, false), (DrawingFault::TooLarge, false), (DrawingFault::Other, true)] {
        assert!(matches!(fault.after(&Wish { keeps_size, ..mine.clone() }, true, 0).state, Some(PictureState::Stopped(_))), "{fault:?}");
    }
}

/// Pictures in between give way to the network for anime without a word.
#[test]
fn what_is_used_next_to_what_was_wanted() {
    let (between, network) = (Shaders::BETWEEN_PICTURES.to_owned(), Shaders::FOR_ANIME.to_owned());
    let wanted = Wish { sizes: vec![vec![between.clone(), network.clone()]], upscales: true, ..Wish::default() };
    assert_eq!(state_of(wanted.names(), &wanted, false), PictureState::Working(wanted.names().to_vec()));
    assert_eq!(state_of(std::slice::from_ref(&network), &wanted, false), PictureState::Lighter(vec![network.clone()]));
    assert_eq!(state_of(&[between, network.clone()], &wanted, true), PictureState::WithoutBetweens(vec![network]));
    assert_eq!(state_of(&[], &wanted, true), PictureState::Lighter(vec![]));
}

#[test]
fn says_how_hard_it_is() {
    let load = |milliseconds, waiting| PictureLoad { milliseconds, limit: 41.7, waiting, ..PictureLoad::default() }.words();
    assert_eq!(load(11.2, 0), "Running smoothly, 12 of 41 ms a picture");
    assert!(load(38.0, 0).starts_with("Nearly all") && load(40.5, 0).starts_with("Too much") && load(40.5, 2).starts_with("Nearly all") && load(42.0, 2).starts_with("Too much"));
}
