//! The themes: one flat set of values for everything that has a colour, a corner or a letter.

use super::tone::{Tone, tone};
use pplay_base::{kept_enum, tr_str};
use pplay_draw::{Fill, Unit};
use std::rc::Rc;

kept_enum!(pub enum ThemeName { Cinema = "cinema", Blackout = "blackout", Daylight = "daylight", Drivein = "drivein", Ticket = "ticket" });

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop { pub tone: Tone, pub at: f64 }

/// A shade over a picture. Its steps are eased, so that no band shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Fade {
    pub stops: Rc<[Stop]>,
    /// From left to right, or else from top to bottom.
    pub across: bool,
}

impl Fade {
    /// As it is drawn.
    pub fn fill(&self) -> Fill { Fade::fill_of(&self.stops, self.across) }

    pub fn fill_of(stops: &[Stop], across: bool) -> Fill {
        let (from, to) = if across { (Unit::LEADING, Unit::TRAILING) } else { (Unit::TOP, Unit::BOTTOM) };
        Fill::Linear { stops: stops.iter().map(|stop| pplay_draw::Stop { color: stop.tone.color(), at: stop.at as f32 }).collect(), from, to }
    }

    fn thicker(&self) -> Fade { Fade { stops: thicker_stops(&self.stops), across: self.across } }
}

/// The titles' lettering. The rest of the text is measured in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lettering {
    /// The first part of the names of its fonts.
    pub family: &'static str,
    /// What makes titles look as large as in the other themes.
    pub scale: f64,
    /// The space between letters, in parts of the size.
    pub tracking: f64,
    pub capitals: bool,
    /// Between two lines of a title, in parts of the size, so that the tails of one don't touch the letters of the next.
    pub line_gap: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border { pub width: f64, pub tone: Tone }

/// How everything looks: one flat set of values. No screen names a colour, a font or a corner of its own.
///
/// The values and the maths are the design's (its `theme-maths.mjs`), and the tests compare the two. A copy costs next to nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: ThemeName,
    pub title: &'static str,
    pub lettering: Lettering,

    // The page
    pub background: Tone,
    pub text: Tone,
    pub muted: Tone,
    pub line: Tone,
    pub surface: Tone,
    pub sheet: Tone,
    pub bar: Tone,
    /// The colour of buttons, and what is written on them.
    pub accent: Tone,
    pub on_accent: Tone,
    /// The accent the theme comes with.
    pub own_accent: Tone,
    /// The accent for words and icons, readable on every surface.
    pub ink: Tone,
    /// Behind what is chosen.
    pub selected: Tone,
    /// Behind the bar at the top and around the artwork below it. Further down the page has its own colour.
    pub glow: Tone,
    /// Around a filled shape whose colour alone would not show.
    pub edge: Option<Tone>,

    // Shapes, in points
    pub corner: f64,
    pub small_corner: f64,
    pub poster_corner: f64,
    pub still_corner: f64,
    pub bar_corner: f64,
    pub gap: f64,
    /// Names under posters.
    pub names_posters: bool,
    /// Round bites out of a poster's corners.
    pub notch: f64,
    pub poster_border: Option<Border>,

    // Over artwork
    pub hero_text: Tone,
    pub hero_muted: Tone,
    pub hero_button: Tone,
    pub on_hero_button: Tone,
    /// The main button and progress over artwork, where a dark accent would vanish.
    pub hero_play: Tone,
    pub on_hero_play: Tone,
    /// The shade over tall artwork, and the ones over wide artwork.
    pub hero_fade: Fade,
    pub hero_wide_fades: Rc<[Fade]>,
    /// Of the lower corners.
    pub hero_corner: f64,
    /// The lower edge is torn off like a ticket.
    pub hero_is_torn: bool,

    // The player's controls. Without a background they lie on the film's own shade.
    pub dock: Option<Tone>,
    pub dock_text: Tone,
    pub dock_track: Tone,
    pub dock_loaded: Tone,
    pub dock_accent: Tone,
    /// Between chapters.
    pub dock_gap: Tone,
    pub dock_corner: f64,
    pub dock_notch: f64,
    pub dock_border: Option<Border>,
    pub panel_corner: f64,
    pub timeline: f64,
    pub knob: f64,
    pub scrim: Rc<[Stop]>,
    /// For someone who asked for less transparency in the device's settings: nothing shows through what is written on.
    is_solid: bool,
}

const DARK: Tone = tone("#160A10");
/// Of the rest of a line on a picture.
const REST_SHARE: f64 = 0.28;
/// What a panel looks like over a film that isn't dark or bright.
const PANEL_BACK: Tone = tone("#2B2B2B");

/// The ends of a shade stay, so that it still goes over into the picture and the page.
fn thicker(opacity: f64) -> f64 { if opacity <= 0.0 { 0.0 } else { opacity.powf(0.45).min(1.0) } }
fn thicker_stops(stops: &[Stop]) -> Rc<[Stop]> { stops.iter().map(|stop| Stop { tone: stop.tone.opacity(thicker(stop.tone.opacity)), at: stop.at }).collect() }

/// - `steps`: how much of the colour there is, and where.
fn stops(tone: Tone, steps: &[(f64, f64)]) -> Rc<[Stop]> { steps.iter().map(|&(opacity, at)| Stop { tone: tone.opacity(opacity), at }).collect() }

/// What can be read on a filled shape.
fn on(tone: Tone) -> Tone { if tone.contrast(DARK) >= tone.contrast(Tone::WHITE) { DARK } else { Tone::WHITE } }

const TOP: [(f64, f64); 4] = [(0.56, 0.0), (0.48, 0.14), (0.2, 0.24), (0.0, 0.34)];

fn below_top(tone: Tone, steps: &[(f64, f64)]) -> Fade {
    Fade { stops: stops(Tone::BLACK, &TOP).iter().chain(stops(tone, steps).iter()).copied().collect(), across: false }
}

/// Goes over into the page.
fn fade(page: Tone) -> Fade { below_top(page, &[(0.0, 0.42), (0.4, 0.54), (0.72, 0.68), (0.9, 0.82), (1.0, 0.97)]) }

/// Ends at the picture's own edge.
fn shade() -> Fade { below_top(Tone::BLACK, &[(0.0, 0.42), (0.34, 0.58), (0.72, 0.78), (0.84, 1.0)]) }

fn side(page: Tone) -> Rc<[Fade]> {
    Rc::new([Fade { stops: stops(page, &[(0.3, 0.0), (0.0, 0.2), (0.0, 0.58), (0.7, 0.84), (1.0, 1.0)]), across: false },
             Fade { stops: stops(page, &[(1.0, 0.0), (0.88, 0.2), (0.74, 0.38), (0.5, 0.52), (0.2, 0.64), (0.0, 0.78)]), across: true }])
}

fn side_shade() -> Rc<[Fade]> {
    Rc::new([Fade { stops: stops(Tone::BLACK, &[(0.8, 0.0), (0.74, 0.28), (0.58, 0.48), (0.26, 0.64), (0.0, 0.8)]), across: true }])
}

fn scrim(steps: &[(f64, f64)]) -> Rc<[Stop]> { stops(Tone::BLACK, steps) }

impl Theme {
    /// - `tint`: the colour of the title on screen. Only Cinema takes it.
    /// - `own`: the viewer's own accent, instead of the theme's.
    pub fn new(name: ThemeName, tint: Option<Tone>, own: Option<Tone>) -> Theme {
        let mut theme = match name {
            ThemeName::Cinema => Theme::cinema(tint.unwrap_or(tone("#0E1316"))),
            ThemeName::Blackout => Theme::blackout(),
            ThemeName::Daylight => Theme::daylight(),
            ThemeName::Drivein => Theme::drive_in(),
            ThemeName::Ticket => Theme::ticket(),
        };
        if let Some(own) = own { theme.accent = own }
        let accent = theme.accent;
        theme.on_accent = if name == ThemeName::Ticket && own.is_none() { tone("#FCDCE4") } else { on(accent) };
        theme.selected = theme.bar.mixed(accent, 0.16);
        theme.ink = accent;
        let (surfaces, towards) =
            ([theme.bar, theme.selected, theme.surface, theme.sheet, theme.background], if theme.is_light() { Tone::BLACK } else { Tone::WHITE });
        for _ in 0..14 {
            if surfaces.iter().all(|surface| theme.ink.contrast(*surface) >= 4.6) { break }
            theme.ink = theme.ink.mixed(towards, 0.18);
        }
        // Only with artwork whose colour is known. It lights the page around the artwork, and never outshines it.
        theme.glow = tint.filter(|_| name == ThemeName::Cinema).map_or(theme.background, |tint| tint.lit(2.1, 1.3).softened(0.11));
        theme.edge = (accent.contrast(theme.background).min(accent.contrast(theme.surface)) < 3.0).then_some(theme.ink);
        // A theme with a dark accent has a brighter one for artwork.
        let start = own.unwrap_or(theme.hero_play);
        if start.contrast(tone("#0A0A0A")) >= 3.0 {
            theme.hero_play = start;
            // On a dark picture how far someone is has to stand out from the rest of its line.
            let rest = Tone::BLACK.mixed(Tone::WHITE, REST_SHARE);
            for _ in 0..14 {
                if theme.hero_play.contrast(rest) >= 3.0 { break }
                theme.hero_play = theme.hero_play.mixed(Tone::WHITE, 0.12);
            }
            theme.on_hero_play = on(theme.hero_play);
        } else {
            (theme.hero_play, theme.on_hero_play) = (theme.surface, theme.text);
        }
        theme.dock_accent = if theme.dock.is_none() { accent } else { theme.ink };
        theme.dock_gap = theme.dock.unwrap_or(Tone::BLACK.opacity(0.8));
        theme
    }

    pub fn is_light(&self) -> bool { self.background.luminance() > 0.3 }
    pub fn is_solid(&self) -> bool { self.is_solid }

    /// The same for what is written over the film, where the page's own colours would vanish.
    pub fn on_film(&self) -> Theme {
        let mut theme = self.clone();
        theme.text = Tone::WHITE;
        theme.muted = if self.is_solid { tone("#D2D2D2") } else { Tone::WHITE.opacity(0.8) };
        theme.surface = if self.is_solid { Theme::SOLID_OVER_FILM } else { Tone::WHITE.opacity(0.18) };
        theme
    }

    /// Where a film or artwork would show through a button.
    pub const SOLID_OVER_FILM: Tone = tone("#333333");

    /// Small words have to be read over a white wall in the film, too.
    pub const PANEL_SHADE: f64 = 0.78;

    /// For the panels in the player. The film goes on behind them and shows through, so they are dark with white words whatever the
    /// page's colours are, and an accent that would vanish on that gives way to white.
    pub fn on_panel(&self) -> Theme {
        let (mut theme, back) = (self.on_film(), PANEL_BACK);
        (theme.background, theme.bar, theme.line) = (back, back, Tone::WHITE.opacity(0.16));
        theme.sheet = if self.is_solid { back } else { Tone::BLACK.opacity(Theme::PANEL_SHADE) };
        theme.selected = Tone::WHITE.opacity(0.24);
        if self.accent.contrast(back) < 4.5 { (theme.accent, theme.on_accent) = (Tone::WHITE, Tone::BLACK) }
        (theme.ink, theme.edge) = (theme.accent, None);
        theme
    }

    /// For someone who asks for more contrast in the device's settings: the quiet words and the lines stand out more.
    pub fn clearer(&self) -> Theme {
        let mut theme = self.clone();
        theme.muted = self.muted.mixed(self.text, 0.65);
        theme.line = self.line.mixed(self.text, 0.45);
        theme.hero_muted = self.hero_muted.mixed(self.hero_text, 0.65);
        theme
    }

    /// For someone who asks for less transparency there: what lies over artwork and films has a colour of its own, and the shades below words
    /// are nearly solid.
    pub fn solid(&self) -> Theme {
        let mut theme = self.clone();
        theme.is_solid = true;
        theme.hero_fade = self.hero_fade.thicker();
        theme.hero_wide_fades = self.hero_wide_fades.iter().map(Fade::thicker).collect();
        theme.scrim = thicker_stops(&self.scrim);
        if self.dock_track.opacity < 1.0 { theme.dock_track = tone("#4A4A4A") }
        if self.dock_loaded.opacity < 1.0 { theme.dock_loaded = tone("#7A7A7A") }
        theme
    }

    /// Behind an icon or a word on a picture.
    pub fn veil(&self, opacity: f64) -> Tone { if self.is_solid { Tone::BLACK } else { Tone::BLACK.opacity(opacity) } }

    /// The page's own words, thinned out: behind a small button, or for the empty part of a line.
    pub fn faint(&self, opacity: f64) -> Tone { if self.is_solid { self.background.mixed(self.text, opacity) } else { self.text.opacity(opacity) } }

    /// The rest of a line on a picture, behind how far someone is.
    pub fn rest(&self) -> Tone { if self.is_solid { tone("#5A5A5A") } else { Tone::WHITE.opacity(REST_SHARE) } }

    /// Of artwork that stands on the page like a card, which it does below the bar at the top.
    pub fn card_corner(&self) -> f64 { if self.hero_corner > 0.0 { self.hero_corner } else { (self.corner * 2.0).min(16.0) } }

    /// Such artwork can go over into the page instead. White words need the shade of a card on a light page, and a frame has to end somewhere.
    pub fn melts_art(&self) -> bool { !self.is_light() && self.poster_border.is_none() }

    /// One pixel around posters and stills, so that a dark one doesn't melt into a dark page, nor a white one into a light one.
    pub fn picture_edge(&self, scale: f64) -> Option<Border> {
        let tone = match self.name {
            ThemeName::Cinema | ThemeName::Blackout => Tone::WHITE.opacity(0.1),
            ThemeName::Daylight => Tone::BLACK.opacity(0.08),
            ThemeName::Drivein | ThemeName::Ticket => return None,
        };
        Some(Border { width: 1.0 / scale, tone })
    }

    fn is_cinema(&self) -> bool { self.name == ThemeName::Cinema }

    /// The page's one button to press. Cinema's is white, so that its colour is left for how far someone is and for what is on.
    pub fn main_back(&self) -> Tone { if self.is_cinema() { Tone::WHITE } else { self.accent } }
    pub fn on_main(&self) -> Tone { if self.is_cinema() { DARK } else { self.on_accent } }
    /// Around it, where it has the accent and that alone would not show.
    pub fn main_edge(&self) -> Option<Tone> { if self.is_cinema() { None } else { self.edge } }

    /// The same while it can't be pressed: still a button, and not one more empty field.
    pub fn main_off(&self) -> Tone { self.background.mixed(self.main_back(), 0.3) }
    pub fn on_main_off(&self) -> Tone { self.main_off().mixed(self.text, 0.7) }

    /// The one that plays, over artwork.
    pub fn hero_main(&self) -> Tone { if self.is_cinema() { Tone::WHITE } else { self.hero_play } }
    pub fn on_hero_main(&self) -> Tone { if self.is_cinema() { DARK } else { self.on_hero_play } }

    /// For how far someone is, on the page itself.
    pub fn progress(&self) -> Tone { self.edge.unwrap_or(self.accent) }

    /// The words of what takes something away.
    pub fn danger(&self) -> Tone { if !self.is_light() { tone("#FF7A70") } else if self.name == ThemeName::Ticket { tone("#8C1D18") } else { tone("#B3261E") } }

    fn shade_of(&self, steps: &[(f64, f64)], across: bool) -> Fade {
        let fade = Fade { stops: stops(if self.is_light() { Tone::BLACK } else { self.background }, steps), across };
        if self.is_solid { fade.thicker() } else { fade }
    }

    /// The shades over such artwork, for words beside its subject or below it.
    pub fn card_fades(&self, is_wide: bool) -> Vec<Fade> {
        if !is_wide { return vec![self.shade_of(&[(0.0, 0.34), (0.42, 0.52), (0.78, 0.7), (0.9, 1.0)], false)] }
        vec![self.shade_of(&[(0.0, 0.5), (0.3, 0.74), (0.62, 1.0)], false),
             self.shade_of(&[(0.88, 0.0), (0.8, 0.2), (0.64, 0.38), (0.4, 0.52), (0.16, 0.64), (0.0, 0.78)], true)]
    }

    /// Behind words on a poster. Most posters have the title down there already, so it has to go.
    pub fn poster_fade(&self) -> Fade { self.shade_of(&[(0.0, 0.38), (0.5, 0.54), (0.94, 0.7), (1.0, 0.78)], false) }

    // What `new` works out is the plain accent here until then.

    fn cinema(page: Tone) -> Theme {
        let (light, accent, white) = (tone("#F6F8F8"), tone("#FF6B95"), Tone::WHITE);
        Theme {
            name: ThemeName::Cinema,
            title: tr_str!("Cinema"),
            lettering: Lettering { family: "PPlayCinema", scale: 1.0, tracking: -0.025, capitals: false, line_gap: 0.08 },
            background: page,
            text: light,
            muted: page.mixed(light, 0.68),
            line: page.mixed(white, 0.15),
            surface: page.mixed(white, 0.08),
            sheet: page.mixed(white, 0.05),
            bar: page.mixed(white, 0.1),
            accent,
            on_accent: DARK,
            own_accent: accent,
            ink: accent,
            selected: accent,
            glow: Tone::BLACK,
            edge: None,
            corner: 12.0,
            small_corner: 8.0,
            poster_corner: 8.0,
            still_corner: 10.0,
            bar_corner: 32.0,
            gap: 8.0,
            names_posters: false,
            notch: 0.0,
            poster_border: None,
            hero_text: light,
            hero_muted: tone("#D3DBDC"),
            hero_button: page.mixed(white, 0.2),
            on_hero_button: white,
            hero_play: accent,
            on_hero_play: DARK,
            hero_fade: fade(page),
            hero_wide_fades: side(page),
            hero_corner: 0.0,
            hero_is_torn: false,
            dock: None,
            dock_text: white,
            dock_track: white.opacity(0.3),
            dock_loaded: white.opacity(0.36),
            dock_accent: accent,
            dock_gap: Tone::BLACK,
            dock_corner: 0.0,
            dock_notch: 0.0,
            dock_border: None,
            panel_corner: 20.0,
            timeline: 4.0,
            knob: 16.0,
            scrim: scrim(&[(0.74, 0.0), (0.42, 0.22), (0.42, 0.68), (0.83, 1.0)]),
            is_solid: false,
        }
    }

    fn blackout() -> Theme {
        let (black, white) = (Tone::BLACK, Tone::WHITE);
        Theme {
            name: ThemeName::Blackout, title: tr_str!("Blackout"),
            lettering: Lettering { family: "PPlayBlackout", scale: 1.42, tracking: -0.005, capitals: true, line_gap: 0.06 },
            background: black,
            text: tone("#F2F2F2"),
            muted: tone("#A3A3A3"),
            line: tone("#2E2E2E"),
            surface: tone("#161616"),
            sheet: tone("#0C0C0C"),
            bar: black,
            accent: white,
            on_accent: DARK,
            own_accent: white,
            ink: white,
            selected: white,
            glow: black,
            edge: None,
            corner: 12.0,
            small_corner: 8.0,
            poster_corner: 8.0,
            still_corner: 10.0,
            bar_corner: 32.0,
            gap: 6.0,
            names_posters: false,
            notch: 0.0,
            poster_border: None,
            hero_text: white,
            hero_muted: tone("#CFCFCF"),
            hero_button: tone("#262626"),
            on_hero_button: white,
            hero_play: white,
            on_hero_play: DARK,
            hero_fade: fade(black),
            hero_wide_fades: side(black),
            hero_corner: 0.0,
            hero_is_torn: false,
            dock: None,
            dock_text: white,
            dock_track: white.opacity(0.28),
            dock_loaded: white.opacity(0.38),
            dock_accent: white,
            dock_gap: black,
            dock_corner: 0.0,
            dock_notch: 0.0,
            dock_border: None,
            panel_corner: 20.0,
            timeline: 2.0,
            knob: 14.0,
            scrim: scrim(&[(0.8, 0.0), (0.42, 0.22), (0.42, 0.68), (0.9, 1.0)]),
            is_solid: false,
        }
    }

    fn daylight() -> Theme {
        let (accent, dark, white) = (tone("#0A7B53"), tone("#11211B"), Tone::WHITE);
        Theme {
            name: ThemeName::Daylight, title: tr_str!("Daylight"),
            lettering: Lettering { family: "PPlayDaylight", scale: 1.14, tracking: -0.02, capitals: false, line_gap: 0.08 },
            background: tone("#EEF4F1"),
            text: dark,
            muted: tone("#4E6159"),
            line: tone("#D0DCD6"),
            surface: white,
            sheet: tone("#F7FAF9"),
            bar: white,
            accent,
            on_accent: white,
            own_accent: accent,
            ink: accent,
            selected: accent,
            glow: Tone::BLACK,
            edge: None,
            corner: 26.0,
            small_corner: 14.0,
            poster_corner: 16.0,
            still_corner: 16.0,
            bar_corner: 32.0,
            gap: 12.0,
            names_posters: true,
            notch: 0.0,
            poster_border: None,
            hero_text: white,
            hero_muted: tone("#E3EBE8"),
            hero_button: tone("#2F3D37"),
            on_hero_button: white,
            hero_play: tone("#34C08D"),
            on_hero_play: dark,
            hero_fade: shade(),
            hero_wide_fades: side_shade(),
            hero_corner: 30.0,
            hero_is_torn: false,
            dock: Some(white),
            dock_text: dark,
            dock_track: tone("#CBD8D2"),
            dock_loaded: tone("#93ADA2"),
            dock_accent: accent,
            dock_gap: white,
            dock_corner: 24.0,
            dock_notch: 0.0,
            dock_border: None,
            panel_corner: 24.0,
            timeline: 6.0,
            knob: 20.0,
            scrim: scrim(&[(0.55, 0.0), (0.0, 0.34), (0.0, 1.0)]),
            is_solid: false,
        }
    }

    fn drive_in() -> Theme {
        let (accent, page, cream) = (tone("#5FE3C4"), tone("#0C1D33"), tone("#FFF3DC"));
        Theme {
            name: ThemeName::Drivein,
            title: tr_str!("Drive-in"),
            lettering: Lettering { family: "PPlayDriveIn", scale: 0.86, tracking: -0.02, capitals: false, line_gap: 0.0 },
            background: page,
            text: cream,
            muted: tone("#B7C3D3"),
            line: tone("#2D4869"),
            surface: tone("#172E4A"),
            sheet: tone("#11253F"),
            bar: tone("#1A3352"),
            accent,
            on_accent: DARK,
            own_accent: accent,
            ink: accent,
            selected: accent,
            glow: Tone::BLACK,
            edge: None,
            corner: 10.0,
            small_corner: 6.0,
            poster_corner: 6.0,
            still_corner: 6.0,
            bar_corner: 16.0,
            gap: 12.0,
            names_posters: false,
            notch: 0.0,
            poster_border: Some(Border { width: 2.0, tone: cream }),
            hero_text: cream, hero_muted: tone("#E2DDCF"), hero_button: tone("#28466B"), on_hero_button: cream,
            hero_play: accent, on_hero_play: DARK, hero_fade: fade(page), hero_wide_fades: side(page), hero_corner: 0.0, hero_is_torn: false,
            dock: Some(page), dock_text: cream, dock_track: tone("#3A5678"), dock_loaded: tone("#7C98BA"), dock_accent: accent, dock_gap: page,
            dock_corner: 14.0, dock_notch: 0.0, dock_border: Some(Border { width: 2.0, tone: cream }), panel_corner: 14.0, timeline: 6.0, knob: 18.0,
            scrim: scrim(&[(0.6, 0.0), (0.0, 0.34), (0.0, 1.0)]), is_solid: false,
        }
    }

    fn ticket() -> Theme {
        let (page, navy, pale, white) = (tone("#F6B8C8"), tone("#1B1B4F"), tone("#FCDCE4"), Tone::WHITE);
        Theme {
            name: ThemeName::Ticket,
            title: tr_str!("Ticket stub"),
            lettering: Lettering { family: "PPlayTicket", scale: 0.86, tracking: -0.01, capitals: false, line_gap: 0.1 },
            background: page,
            text: navy,
            muted: tone("#47376B"),
            line: tone("#D88FA6"),
            surface: pale,
            sheet: tone("#F9CAD6"),
            bar: pale,
            accent: navy,
            on_accent: pale,
            own_accent: navy,
            ink: navy,
            selected: navy,
            glow: Tone::BLACK,
            edge: None,
            corner: 12.0,
            small_corner: 8.0,
            poster_corner: 0.0,
            still_corner: 10.0,
            bar_corner: 32.0,
            gap: 10.0,
            names_posters: true,
            notch: 9.0,
            poster_border: None,
            hero_text: white,
            hero_muted: tone("#F3E6EA"),
            hero_button: tone("#4B3F58"),
            on_hero_button: white,
            hero_play: navy,
            on_hero_play: pale,
            hero_fade: shade(),
            hero_wide_fades: side_shade(),
            hero_corner: 0.0,
            hero_is_torn: true,
            dock: Some(page),
            dock_text: navy,
            dock_track: tone("#D88FA6"),
            dock_loaded: tone("#AF5F7B"),
            dock_accent: navy,
            dock_gap: page,
            dock_corner: 0.0,
            dock_notch: 12.0,
            dock_border: None,
            panel_corner: 20.0,
            timeline: 6.0,
            knob: 16.0,
            scrim: scrim(&[(0.6, 0.0), (0.0, 0.34), (0.0, 1.0)]),
            is_solid: false,
        }
    }
}
