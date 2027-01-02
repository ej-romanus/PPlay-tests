use super::*;
use pplay_base::Settings;
use pplay_draw::{Insets, size};

fn tone(hex: &str) -> Tone { Tone::read(hex).unwrap() }
fn theme(name: ThemeName) -> Theme { Theme::new(name, None, None) }
fn with_accent(name: ThemeName, accent: Tone) -> Theme { Theme::new(name, None, Some(accent)) }
fn with_tint(name: ThemeName, tint: Tone) -> Theme { Theme::new(name, Some(tint), None) }

/// What the design's own `theme-maths.mjs` gives for every theme, with a few tints and accents. Only the colours over artwork are
/// brighter than there, where a line would not show how far someone is.
#[test]
fn colours_are_the_designs() {
    for line in include_str!("design.csv").lines() {
        let values: Vec<&str> = line.split(',').collect();
        let theme = Theme::new(ThemeName::from_raw(values[0]).unwrap(), Tone::read(values[1]), Tone::read(values[2]));
        let mut found: Vec<String> = [
            theme.background,
            theme.text,
            theme.muted,
            theme.line,
            theme.surface,
            theme.sheet,
            theme.bar,
            theme.accent,
            theme.on_accent,
            theme.ink,
            theme.selected,
            theme.hero_play,
            theme.on_hero_play,
            theme.hero_button,
            theme.on_hero_button,
            theme.dock_accent,
        ]
        .map(Tone::hex)
        .to_vec();
        found.push(theme.edge.map(Tone::hex).unwrap_or_default());
        assert_eq!(found, values[3..], "{line}");
    }
}

#[test]
fn the_bar_at_the_top_takes_the_artworks_colour() {
    for tint in ["#111B1C", "#1C0F0A", "#0A1A2B", "#280809", "#0E1C08", "#1A1220"] {
        let theme = with_tint(ThemeName::Cinema, tone(tint));
        assert!(theme.glow.luminance() > theme.background.luminance() * 2.0);
        assert!(theme.text.contrast(theme.glow) >= 7.0);
        // What is chosen stands in the page's colour on the text's.
        assert!(theme.background.contrast(theme.text) >= 7.0);
    }
    for name in ThemeName::ALL { assert_eq!(theme(*name).glow, theme(*name).background) }
    assert_eq!(with_tint(ThemeName::Drivein, tone("#280809")).glow, theme(ThemeName::Drivein).background);
}

/// Blue and red would be several times as loud as a green otherwise.
#[test]
fn no_hue_shouts_around_the_artwork() {
    fn chroma(tone: Tone) -> f64 {
        // The strongest that is let through unchanged.
        let (mut low, mut high) = (0.0, 0.4);
        for _ in 0..24 {
            let middle = (low + high) / 2.0;
            if tone.softened(middle) == tone { high = middle } else { low = middle }
        }
        high
    }
    /// The colour of a title's artwork, as its pictures give it: of this hue, and as bright as said.
    fn tint(hue: f64, strength: f64, brightness: f64) -> Tone {
        let (mut low, mut high, mut found) = (0.0, 0.5, Tone::BLACK);
        for _ in 0..16 {
            let middle = (low + high) / 2.0;
            let (most, least) = (middle * (1.0 + strength), middle * (1.0 - strength));
            let part = |shift: f64| {
                let place = (hue + shift + 1.0) % 1.0 * 6.0;
                let value = if place < 1.0 {
                    least + (most - least) * place
                } else if place < 3.0 {
                    most
                } else if place < 4.0 {
                    least + (most - least) * (4.0 - place)
                } else {
                    least
                };
                (value * 255.0).round() as u8
            };
            found = Tone::new(part(1.0 / 3.0), part(0.0), part(-1.0 / 3.0));
            if found.luminance() < brightness { low = middle } else { high = middle }
        }
        found
    }
    for place in 0..24 {
        let theme = with_tint(ThemeName::Cinema, tint(f64::from(place) / 24.0, 0.55, 0.0095));
        assert!(chroma(theme.glow) <= 0.115);
        assert!(theme.text.contrast(theme.glow) >= 7.0);
        assert!(theme.glow.luminance() > theme.background.luminance() * 2.0);
    }
    // A quiet one stays exactly as it is, and a softened one keeps its hue.
    assert_eq!(with_tint(ThemeName::Cinema, tone("#111B1C")).glow, tone("#111B1C").lit(2.1, 1.3));
    assert_eq!(tone("#808080").softened(0.0), tone("#808080"));
    let blue = tone("#1C1C9A").softened(0.11);
    assert!(blue.blue > 90 && blue.blue < 130 && blue.blue > blue.green && blue.green > blue.red);
}

/// Around the look back at a year, which is dark in the light themes too.
#[test]
fn the_bar_can_be_read_beside_a_dark_page() {
    Settings::alone();
    let look = Look::new();
    for name in ThemeName::ALL {
        look.set_name(*name);
        for page in ["#1F3B3B", "#5A2814"].map(tone) {
            look.bar_tone.set(Some(page));
            assert!(look.bar_theme().ink.contrast(page) >= 4.5 && look.bar_theme().text.contrast(page) >= 4.5, "{name:?}, {}", page.hex());
        }
    }
}

#[test]
fn a_look_is_kept() {
    Settings::alone();
    let look = Look::new();
    look.set_name(ThemeName::Ticket);
    look.set_accent(Some(tone("#4FD6B4")));
    look.set_poster_size(PosterSize::Larger);
    let next = Look::new();
    assert_eq!((next.name(), next.accent(), next.poster_size()), (ThemeName::Ticket, Some(tone("#4FD6B4")), PosterSize::Larger));
}

#[test]
fn words_can_be_read_with_any_accent() {
    for name in ThemeName::ALL {
        for accent in ["#000000", "#FFFFFF", "#808080", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#EEF4F1"] {
            let theme = with_accent(*name, tone(accent));
            for surface in [theme.background, theme.surface, theme.sheet, theme.bar] {
                assert!([theme.ink, theme.text, theme.muted].iter().all(|words| words.contrast(surface) >= 4.5), "{name:?}, {accent}");
            }
            assert!(theme.on_accent.contrast(theme.accent) >= 4.5);
        }
    }
}

#[test]
fn more_contrast_makes_quiet_words_clearer() {
    for name in ThemeName::ALL {
        let theme = theme(*name);
        let clearer = theme.clearer();
        assert!(clearer.muted.contrast(theme.background) >= 7.0 && clearer.muted.contrast(theme.surface) >= 7.0);
        assert!(clearer.muted.contrast(theme.background) > theme.muted.contrast(theme.background));
        assert!(clearer.line.contrast(theme.background) > theme.line.contrast(theme.background));
        // Quiet words are still quieter than the others.
        assert_ne!(clearer.muted, theme.text);
    }
}

/// Less transparency: what is written on has a colour of its own, and words over any picture can be read.
#[test]
fn less_transparency_leaves_nothing_showing_through() {
    for name in ThemeName::ALL {
        let theme = theme(*name);
        let (solid, film) = (theme.solid(), theme.solid().on_film());
        assert!(solid.is_solid() && !theme.is_solid());
        assert!(
            [solid.veil(0.3), solid.faint(0.1), solid.rest(), solid.dock_track, solid.dock_loaded, film.surface, film.muted]
                .iter()
                .all(|tone| tone.opacity == 1.0)
        );
        assert!(film.text.contrast(film.surface) >= 7.0 && film.muted.contrast(film.surface) >= 4.5);
        assert!(solid.rest().contrast(Tone::BLACK) >= 3.0);
        // The page itself stays as it is.
        assert!(solid.background == theme.background && solid.text == theme.text && solid.faint(0.1) != solid.background);
        let fades = |theme: &Theme| [vec![theme.hero_fade.clone()], theme.hero_wide_fades.to_vec(), vec![theme.poster_fade()]].concat();
        for (before, after) in fades(&theme).iter().zip(&fades(&solid)) {
            for (before, after) in before.stops.iter().zip(after.stops.iter()) {
                assert!(after.tone.opacity >= before.tone.opacity && (before.tone.opacity > 0.0) == (after.tone.opacity > 0.0));
            }
        }
        assert!(solid.clearer().is_solid() && theme.clearer().solid() == solid.clearer());
    }
}

/// How dark the sheet with the tracks is over the film.
const TRACKS_SHADE: f64 = 0.72;

/// The film shows through that sheet, also a white one.
#[test]
fn words_can_be_read_over_the_film() {
    for name in ThemeName::ALL { assert!(theme(*name).on_film().text.contrast(Tone::WHITE.mixed(Tone::BLACK, TRACKS_SHADE)) >= 4.5) }
}

/// Also the film's white, dimmed around a panel, and a button of any colour.
#[test]
fn panels_over_the_film_can_be_read() {
    for name in ThemeName::ALL {
        for accent in [None, Some("#000000"), Some("#0A7B53"), Some("#1B1B4F"), Some("#FFFF00")] {
            let theme = Theme::new(*name, None, accent.map(tone)).on_panel();
            let bright = Tone::WHITE.mixed(Tone::BLACK, 0.4).mixed(Tone::BLACK, Theme::PANEL_SHADE);
            assert!(theme.text.contrast(bright) >= 7.0 && !theme.is_light());
            assert!(theme.accent.contrast(theme.background) >= 4.5 && theme.on_accent.contrast(theme.accent) >= 4.5);
        }
    }
}

/// Over artwork: how far someone is against the rest of the line on a dark picture, and the words on the button that plays.
#[test]
fn progress_stands_out_over_artwork() {
    let rest = Tone::BLACK.mixed(Tone::WHITE, theme(ThemeName::Cinema).rest().opacity);
    let own = Look::accents().map(|accent| Some(accent.1));
    for name in ThemeName::ALL {
        for accent in own.into_iter().chain([None, Some(tone("#0A7B53")), Some(tone("#7F7F7F"))]) {
            let theme = Theme::new(*name, None, accent);
            assert!(theme.hero_play.contrast(rest) >= 3.0, "{name:?} {accent:?}");
            assert!(theme.on_hero_play.contrast(theme.hero_play) >= 4.5 && theme.on_hero_main().contrast(theme.hero_main()) >= 4.5);
        }
        // The button beside it is quieter.
        let theme = theme(*name);
        assert!(theme.hero_main().luminance() > theme.hero_button.luminance() * 3.0);
        assert!(theme.on_hero_button.contrast(theme.hero_button) >= 4.5);
    }
}

/// Also while it can't be pressed: then it is quieter, but no field.
#[test]
fn the_main_button_is_seen_as_one() {
    for name in ThemeName::ALL {
        let theme = theme(*name);
        assert!(theme.on_main().contrast(theme.main_back()) >= 4.5);
        assert!(theme.main_off().contrast(theme.surface) >= 1.5 && theme.on_main_off().contrast(theme.main_off()) >= 3.0, "{name:?}");
        assert!(theme.main_off().contrast(theme.background) < theme.main_back().contrast(theme.background));
    }
    let amber = tone("#FFB931");
    assert!(with_accent(ThemeName::Cinema, amber).main_back() == Tone::WHITE && with_accent(ThemeName::Blackout, amber).main_back() == amber);
}

/// What is chosen among a few stands in the page's colour on the text's, also in a panel over the film.
#[test]
fn what_is_chosen_can_be_read() {
    for name in ThemeName::ALL {
        for theme in [theme(*name), theme(*name).on_panel(), theme(*name).solid().on_panel()] { assert!(theme.background.contrast(theme.text) >= 4.5) }
    }
}

#[test]
fn words_that_take_something_away_can_be_read() {
    for name in ThemeName::ALL {
        for theme in [theme(*name), with_tint(*name, tone("#25150C")), theme(*name).on_panel()] {
            assert!(theme.danger().contrast(theme.background) >= 4.5);
            if theme.surface.opacity == 1.0 { assert!(theme.danger().contrast(theme.surface) >= 4.5, "{name:?}") }
            assert_ne!(theme.danger(), theme.ink);
        }
    }
}

#[test]
fn only_cinema_takes_the_tint_of_a_title() {
    let tint = tone("#0F1B1C");
    assert_eq!(with_tint(ThemeName::Cinema, tint).background, tint);
    for name in ThemeName::ALL.iter().filter(|name| **name != ThemeName::Cinema) { assert!(with_tint(*name, tint) == theme(*name)) }
}

#[test]
fn saved_colours_that_make_no_sense_are_ignored() {
    for odd in ["red", "#12345", "#GGGGGG", "", "#é123"] { assert_eq!(Tone::read(odd), None) }
    assert_eq!(tone("#0a7b53").hex(), "#0A7B53");
}

#[test]
fn titles_take_the_largest_size_that_fits_two_lines() {
    assert_eq!(TitleFit::new(&[100.0, 100.0], 10.0, 300.0), TitleFit::new(&[90.0], 10.0, 300.0));
    let two = TitleFit::new(&[180.0, 180.0], 10.0, 200.0);
    assert_eq!((two.size, two.first_line), (1.0, Some(1)));
    // The most even break, not the longest first line.
    let even = TitleFit::new(&[60.0, 100.0, 60.0, 100.0], 10.0, 250.0);
    assert_eq!((even.size, even.first_line), (1.0, Some(2)));
    let smaller = TitleFit::new(&[280.0], 10.0, 200.0);
    assert_eq!((smaller.size, smaller.first_line), (0.7, None));
    assert_eq!(TitleFit::new(&[900.0], 10.0, 200.0), TitleFit::new(&[901.0], 10.0, 200.0));
    assert_eq!(TitleFit::new(&[], 10.0, 200.0).size, 1.0);
}

// Sizes

fn measures(width: f64, height: f64) -> Measures { Measures::new(size(width, height), Insets { top: 24.0, leading: 0.0, bottom: 20.0, trailing: 0.0 }) }

#[test]
fn the_places_stand_at_the_top_where_there_is_room() {
    for (width, height) in [(1210.0, 834.0), (834.0, 1210.0), (1376.0, 1032.0), (744.0, 1133.0), (720.0, 480.0)] {
        assert!(measures(width, height).has_top_bar())
    }
    // A phone either way up, and a narrow window.
    for (width, height) in [(402.0, 874.0), (956.0, 440.0), (440.0, 956.0), (390.0, 1194.0)] { assert!(!measures(width, height).has_top_bar()) }
}

/// The bar at the top stands beside the window's buttons. Without it the page begins below them.
#[test]
fn a_narrow_window_begins_below_its_buttons() {
    let (mut narrow, mut wide, mut whole) = (measures(375.0, 1000.0), measures(1000.0, 800.0), measures(375.0, 1000.0));
    narrow.make_room(size(70.0, 60.0));
    assert_eq!((narrow.top(), narrow.buttons()), (60.0, 36.0));
    wide.make_room(size(70.0, 60.0));
    assert_eq!((wide.safe.top, wide.buttons()), (24.0, 0.0));
    whole.make_room(size(0.0, 0.0));
    assert_eq!((whole.top(), whole.buttons()), (24.0, 0.0));
}

/// Nothing changes on a tablet, a phone or a small laptop. Words grow half as much as pictures.
#[test]
fn everything_is_larger_in_a_very_large_window() {
    for (width, height) in [(1376.0, 1032.0), (1032.0, 1376.0), (1210.0, 834.0), (402.0, 874.0), (1280.0, 674.0), (800.0, 865.0), (1440.0, 900.0), (2560.0, 600.0)] {
        assert!(measures(width, height).growth() == 1.0 && measures(width, height).letters() == 1.0);
    }
    let (large, huge, step) = (measures(1920.0, 1050.0), measures(3840.0, 2100.0), measures(1925.0, 1052.0));
    assert!(large.growth() == 1.3 && (large.letters() - 1.15).abs() < 0.001 && step.growth() == large.growth());
    assert!(large.poster() == size(216.0, 324.0) && large.still().w == 354.0 && large.grid() == 1920.0);
    assert!(huge.growth() == 1.6 && huge.grid() == 2400.0);
    // Over a film everything keeps its size.
    let film = large.growing(false);
    assert!(film.growth() == 1.0 && film.poster().w == 166.0);
    // And more posters still fit beside each other than in a small one.
    let usual = measures(1280.0, 800.0);
    assert!(large.column() / large.poster().w > usual.column() / usual.poster().w);
}

/// The name, Play and its source lie in the artwork of every window on its side, also a low one, and the episodes begin right below.
#[test]
fn a_titles_artwork_holds_its_buttons() {
    for (width, height) in [(1280.0, 674.0), (1280.0, 800.0), (1512.0, 865.0), (1920.0, 1050.0), (1000.0, 600.0), (800.0, 500.0)] {
        let measures = measures(width, height);
        assert!(measures.has_wide_hero() && measures.has_top_bar() && measures.title_hero() >= 330.0);
        assert!(measures.top() + measures.title_hero() <= measures.page_height() * 0.83);
    }
}

#[test]
fn a_featured_card_leaves_the_first_row_in_sight() {
    for (width, height) in [(1210.0, 834.0), (834.0, 1210.0), (1376.0, 1032.0), (1032.0, 1376.0), (1133.0, 744.0), (744.0, 1133.0)] {
        let measures = measures(width, height);
        assert!(measures.page_height() - measures.top() - measures.home_hero() >= 190.0);
        assert!(measures.home_hero() >= 440.0);
    }
}

/// What was being watched can be read on a page that was just opened, and how much of it is left.
#[test]
fn a_featured_card_leaves_the_names_of_the_first_row_in_sight() {
    for (width, height) in [(1210.0, 834.0), (1180.0, 820.0), (1376.0, 1032.0), (1440.0, 900.0)] {
        let measures = measures(width, height);
        let hero = measures.home_hero_above(true);
        assert!(measures.top() + hero + 26.0 + 247.0 <= measures.page_height() && hero >= 420.0);
    }
    // A small window has no room for all of it, and nothing changes where the card is upright, in a narrow one or without such a row.
    assert_eq!(measures(1133.0, 744.0).home_hero_above(true), 420.0);
    for (width, height) in [(834.0, 1210.0), (402.0, 874.0), (956.0, 440.0)] {
        assert_eq!(measures(width, height).home_hero_above(true), measures(width, height).home_hero())
    }
    assert_eq!(measures(1210.0, 834.0).home_hero_above(false), measures(1210.0, 834.0).home_hero());
}

/// Its words are in the middle in a narrow upright window, and beside the picture's subject everywhere else.
#[test]
fn homes_card_fits_every_window() {
    for (width, height) in [(320.0, 568.0), (393.0, 852.0), (440.0, 956.0), (375.0, 1000.0)] {
        let measures = measures(width, height);
        assert!(measures.is_home_card_tall() && measures.home_card() == measures.column() && measures.home_hero() <= height * 0.6);
    }
    let aside = measures(852.0, 393.0);
    assert!(!aside.is_home_card_tall() && aside.home_card() == aside.column() && aside.home_hero() < 300.0);
}
