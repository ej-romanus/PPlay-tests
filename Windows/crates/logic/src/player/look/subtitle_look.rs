//! How subtitles look, and where they stand.

use crate::player::{PlaybackSettings, SubtitleKind};
use pplay_base::tidy::Saved;
use pplay_base::{Settings, dates, kept_enum, places, tr};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use std::sync::LazyLock;

kept_enum!(
    /// How subtitles look. Pictures can only change their size and height, and so can ASS unless the viewer wants another look for it.
    pub enum SubtitleStyle { Clean = "clean", Boxed = "boxed", Yellow = "yellow", Bold = "bold", Soft = "soft" }
);

impl SubtitleStyle {
    pub fn name(self) -> String {
        match self {
            SubtitleStyle::Clean => tr!("Clean"),
            SubtitleStyle::Boxed => tr!("Boxed"),
            SubtitleStyle::Yellow => tr!("Yellow"),
            SubtitleStyle::Bold => tr!("Bold"),
            SubtitleStyle::Soft => tr!("Soft"),
        }
    }

    pub fn letters(self) -> Letters {
        let clean = Letters {
            colour: "FFFFFF".into(), edge_colour: "000000".into(), edge: 1.8, edge_opacity: 0.8, box_opacity: None, shadow: 1.6, shadow_opacity: 0.6, blur: 0.8, spacing: 0.0,
            is_bold: true, is_slanted: false, opacity: 1.0, shadow_colour: "000000".into(),
        };
        match self {
            SubtitleStyle::Clean => clean,
            SubtitleStyle::Yellow => Letters { colour: "FFE45C".into(), ..clean },
            SubtitleStyle::Soft => Letters {
                colour: "E6DDC9".into(), edge: 1.6, edge_opacity: 0.55, shadow: 1.2, shadow_opacity: 0.4, blur: 1.6, is_bold: false, ..clean
            },
            SubtitleStyle::Bold => Letters { edge: 4.0, edge_opacity: 1.0, shadow: 0.0, shadow_opacity: 0.0, blur: 0.0, ..clean },
            SubtitleStyle::Boxed => Letters {
                edge: 0.0, edge_opacity: 1.0, box_opacity: Some(0.76), shadow: 0.0, shadow_opacity: 0.0, blur: 0.0, is_bold: false, ..clean
            },
        }
    }
}

kept_enum!(
    /// What is done with subtitles that bring a look of their own, as those of anime often do.
    pub enum StyledSubtitles { Own = "own", Mine = "mine", Plain = "plain" }
);

impl StyledSubtitles {
    pub fn name(self) -> String {
        match self {
            StyledSubtitles::Own => tr!("As they were made"),
            StyledSubtitles::Mine => tr!("In my style"),
            StyledSubtitles::Plain => tr!("As plain text"),
        }
    }

    pub fn about(self) -> String {
        match self {
            StyledSubtitles::Own => tr!("Fonts and colours stay as the film’s makers chose them. The size and height follow yours, and signs keep their places."),
            StyledSubtitles::Mine => tr!("What people say looks like your other subtitles. Intros, songs and signs stay as they were made."),
            StyledSubtitles::Plain => tr!("Only the words are left, all in your style and in one place. Signs and songs are among them."),
        }
    }
}

impl SubtitleKind {
    /// What can't be changed about these.
    pub fn words(self, look: &SubtitleLook) -> Option<String> {
        match self {
            SubtitleKind::Plain => None,
            SubtitleKind::Styled if look.shapes(SubtitleKind::Styled) => None,
            SubtitleKind::Styled => Some(tr!("These have a look of their own. Only their size and height can change.")),
            SubtitleKind::Pictures => Some(tr!("These are pictures. Only their size and height can change.")),
        }
    }
}

/// What the viewer changed about the style's letters. `None` for what is as the style has it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OwnLetters {
    /// Six digits, as all colours here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// Of the edge, or of the box.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_colour: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<f64>,
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    pub box_opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_slanted: Option<bool>,
    /// How much of the letters, of their edge and of their shadow can be seen, each up to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow_opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow_colour: Option<String>,
    /// How soft the edge is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blur: Option<f64>,
}

/// The letters with everything about them. Sizes are for a picture of 720 lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Letters {
    pub colour: String,
    pub edge_colour: String,
    pub edge: f64,
    pub edge_opacity: f64,
    /// How strong the box is, or `None` without one.
    pub box_opacity: Option<f64>,
    pub shadow: f64,
    pub shadow_opacity: f64,
    pub blur: f64,
    pub spacing: f64,
    pub is_bold: bool,
    pub is_slanted: bool,
    pub opacity: f64,
    pub shadow_colour: String,
}

/// Where they stand, and how large they are.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct SubtitlePlace {
    pub scale: f64,
    /// From -100 at the lowest to 100 at the highest, with 0 for the usual place.
    pub up: i64,
    /// From -100 at the left to 100 at the right, with 0 for the middle.
    pub side: i64,
    /// Anywhere on the screen, once the viewer has put them somewhere. Both are parts of the screen: `x` is where their middle
    /// is, and `y` shares out the room that they leave, with 0 at the top and 1 at the bottom, so they are never cut off.
    /// Apple's player goes by these. mpv goes by `up` and `side`, which `put` keeps as near to them as those go.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// How wide the lines may be there, as a part of the screen's width, once the viewer has pulled at a side. The breaks that
    /// a film brings don't count then. Only for Apple's player, too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wide: Option<f64>,
}

impl Default for SubtitlePlace { fn default() -> SubtitlePlace { SubtitlePlace { scale: 1.0, up: 0, side: 0, x: None, y: None, wide: None } } }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SubtitleLook {
    pub style: SubtitleStyle,
    /// `None` for the system's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Of the film's ordinary white, for HDR films.
    pub brightness: f64,
    pub sideways: SubtitlePlace,
    pub upright: SubtitlePlace,

    /// From after the styles. What was kept before them has none of these.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<OwnLetters>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub styled: Option<StyledSubtitles>,
}

impl Default for SubtitleLook {
    fn default() -> SubtitleLook {
        SubtitleLook {
            style: SubtitleStyle::Clean, font: None, brightness: 1.0, sideways: SubtitlePlace::default(), upright: SubtitlePlace::default(), own: None, styled: None,
        }
    }
}

impl SubtitleLook {
    /// Where the screen is too small for them, they are drawn as large as it takes them.
    pub const SIZES: RangeInclusive<f64> = 0.1..=12.0;
    /// mpv would draw larger ones off the screen.
    pub const LARGEST_IN_MPV: f64 = 3.0;
    pub const HEIGHTS: RangeInclusive<i64> = -100..=100;
    pub const SIDES: RangeInclusive<i64> = -100..=100;
    pub const BRIGHTNESSES: RangeInclusive<f64> = 0.2..=1.0;
    /// Families that every device has.
    pub const FONTS: [&'static str; 5] = ["Segoe UI", "Arial", "Verdana", "Georgia", "Rockwell"];

    /// What the letters are drawn with. Where nobody chose a font it is the one that stands in for Helvetica on Windows, and settings from a Mac can have
    /// one that isn't here.
    pub fn family(&self) -> &str {
        match self.font.as_deref() { None | Some("Helvetica Neue" | "Helvetica") => "Arial", Some("Avenir Next") => "Segoe UI", Some(font) => font }
    }

    pub const EDGES: RangeInclusive<f64> = 0.0..=16.0;
    pub const SHADOWS: RangeInclusive<f64> = 0.0..=16.0;
    pub const SPACINGS: RangeInclusive<f64> = -4.0..=30.0;
    pub const BLURS: RangeInclusive<f64> = 0.0..=10.0;

    /// The name of each, and its six digits.
    pub fn colours() -> [(String, &'static str); 6] {
        [(tr!("White"), "FFFFFF"), (tr!("Light grey"), "D8D8D8"), (tr!("Grey"), "B3B3B3"), (tr!("Yellow"), "FFE45C"), (tr!("Blue"), "7CE8FF"), (tr!("Green"), "7EF2C8")]
    }
    pub fn edge_colours() -> [(String, &'static str); 5] {
        [(tr!("Black"), "000000"), (tr!("Dark blue"), "14142E"), (tr!("Dark grey"), "2C2C2E"), (tr!("Slate"), "4A4A5A"), (tr!("White"), "FFFFFF")]
    }

    pub fn of(style: SubtitleStyle) -> SubtitleLook { SubtitleLook { style, ..SubtitleLook::default() } }

    pub fn letters(&self) -> Letters {
        let usual = self.style.letters();
        let Some(own) = &self.own else { return usual };
        // A style without a shadow has no strength for one either.
        let strength = if own.shadow.is_some_and(|shadow| shadow > 0.0) && usual.shadow_opacity == 0.0 { 0.6 } else { usual.shadow_opacity };
        Letters {
            colour: own.colour.clone().unwrap_or(usual.colour),
            edge_colour: own.edge_colour.clone().unwrap_or(usual.edge_colour),
            edge: own.edge.unwrap_or(usual.edge),
            edge_opacity: own.edge_opacity.unwrap_or(usual.edge_opacity),
            box_opacity: usual.box_opacity.map(|usual| own.box_opacity.unwrap_or(usual)),
            shadow: own.shadow.unwrap_or(usual.shadow),
            shadow_opacity: own.shadow_opacity.unwrap_or(strength),
            blur: own.blur.unwrap_or(usual.blur),
            spacing: own.spacing.unwrap_or(usual.spacing),
            is_bold: own.is_bold.unwrap_or(usual.is_bold),
            is_slanted: own.is_slanted.unwrap_or(usual.is_slanted),
            opacity: own.opacity.unwrap_or(usual.opacity),
            shadow_colour: own.shadow_colour.clone().unwrap_or(usual.shadow_colour),
        }
    }

    /// Changes one thing about the letters.
    pub fn set(&mut self, change: impl FnOnce(&mut OwnLetters)) { change(self.own.get_or_insert_default()) }

    /// The style as it is, without what was changed about the one before.
    pub fn choose(&mut self, style: SubtitleStyle) { (self.style, self.own) = (style, None) }

    /// The style counts for these. The size and the height count for all.
    pub fn shapes(&self, kind: SubtitleKind) -> bool {
        kind == SubtitleKind::Plain || kind == SubtitleKind::Styled && self.styled.unwrap_or(StyledSubtitles::Own) != StyledSubtitles::Own
    }

    pub fn place(&self, is_upright: bool) -> &SubtitlePlace { if is_upright { &self.upright } else { &self.sideways } }

    /// Changes one of both places, and keeps it within what there is.
    pub fn change<R>(&mut self, is_upright: bool, change: impl FnOnce(&mut SubtitlePlace) -> R) -> R {
        let place = if is_upright { &mut self.upright } else { &mut self.sideways };
        let answer = change(place);
        place.scale = clamped((place.scale * 1000.0).round() / 1000.0, &SubtitleLook::SIZES);
        place.up = place.up.clamp(-100, 100);
        place.side = place.side.clamp(-100, 100);
        place.wide = place.wide.map(|wide| wide.clamp(0.05, 1.0));
        answer
    }

    /// For the engine and for the drawing over Apple's player.
    /// - `area`: for Apple's player, which can keep them between two heights of the screen, as parts of it.
    pub fn engine(&self, is_upright: bool, has_second: bool, covered: i64, area: Option<(f64, f64)>) -> MPVSubtitleStyle {
        let (place, letters) = (self.place(is_upright), self.letters());
        let mut look = MPVSubtitleStyle {
            font_family: self.family().to_owned(),
            scale: if area.is_none() { place.scale.min(SubtitleLook::LARGEST_IN_MPV) } else { place.scale },
            pos: place.position(is_upright, has_second, covered),
            covered: if is_upright { 0 } else { covered },
            side: place.aside(is_upright),
            text_color_hex: format!("#{}", letters.colour),
            text_opacity: letters.opacity,
            border_color_hex: format!("#{}", letters.edge_colour),
            bold: letters.is_bold,
            italic: letters.is_slanted,
            spacing: letters.spacing,
            blur: letters.blur,
            border_opacity: letters.edge_opacity,
            border_size: letters.edge,
            ..MPVSubtitleStyle::default()
        };
        if let Some((roof, floor)) = area {
            look.anywhere = true;
            look.has_second = has_second;
            (look.x, look.y) = (place.x.unwrap_or(0.5 + look.side), place.y.unwrap_or(1.0));
            look.wide = place.wide.unwrap_or(0.0);
            if !place.is_free() { (look.roof, look.floor) = (roof, floor) }
            look.covered = covered;
        }
        if let Some(strength) = letters.box_opacity {
            // The box takes the place of the edge, and what is a shadow otherwise is the room around the letters.
            look.border_style = "background-box";
            (look.back_color_hex, look.back_opacity, look.shadow_offset, look.border_size) = (look.border_color_hex.clone(), strength, 6.0, 0.0);
        } else {
            look.border_style = "outline-and-shadow";
            (look.back_color_hex, look.back_opacity, look.shadow_offset) = (format!("#{}", letters.shadow_colour), letters.shadow_opacity, letters.shadow);
        }
        look.ass_override = match self.styled.unwrap_or(StyledSubtitles::Own) {
            StyledSubtitles::Own => "no",
            StyledSubtitles::Mine => "spoken",
            StyledSubtitles::Plain => "strip",
        };
        look
    }

    /// Opacity, red, green and blue, each up to 1.
    pub fn parts(colour: &str, opacity: f64) -> [f64; 4] {
        let all = i64::from_str_radix(colour, 16).unwrap_or(0xFF_FFFF);
        let part = |by: u32| (all >> by & 255) as f64 / 255.0;
        [opacity, part(16), part(8), part(0)]
    }
}

fn clamped(value: f64, range: &RangeInclusive<f64>) -> f64 { value.max(*range.start()).min(*range.end()) }

impl SubtitlePlace {
    /// Where mpv puts the first line, from 0 at the top to 100 at the bottom, as its settings have it.
    pub const REST: i64 = 96;
    /// What two lines of the second language take, in hundredths of the area's height.
    pub const SECOND: i64 = 12;

    /// The first subtitles' place as mpv counts, from 0 at the top. With the screen upright the area itself is higher instead,
    /// because they may not go onto the picture.
    /// - `covered`: how much of the area something lies over, from below and in hundredths.
    pub fn position(&self, is_upright: bool, has_second: bool, covered: i64) -> i64 {
        self.rest(is_upright, covered) - if has_second { SubtitlePlace::SECOND } else { 0 }
    }

    /// The second language stands below the first.
    pub fn rest(&self, is_upright: bool, covered: i64) -> i64 {
        let usual = SubtitlePlace::REST;
        if is_upright { return usual }
        let up = self.up as f64;
        (100 - covered).min(if self.up > 0 { usual - (up * 0.8).round() as i64 } else { usual + (-up * 0.04).round() as i64 })
    }

    /// The reverse, for a finger that moves the line there.
    pub fn up_for(rest: f64) -> i64 {
        let usual = SubtitlePlace::REST as f64;
        (if rest <= usual { (usual - rest) / 0.8 } else { (usual - rest) / 0.04 }).round() as i64
    }

    /// How far a line goes at most, as a part of the picture's width. Half of that width is left for it there.
    pub const FARTHEST: f64 = 0.25;

    /// How far right of the middle, as a part of the picture's width. Upright they stay in the middle: narrower lines would be
    /// more lines, and those would reach the picture.
    pub fn aside(&self, is_upright: bool) -> f64 { if is_upright { 0.0 } else { self.side as f64 / 100.0 * SubtitlePlace::FARTHEST } }

    pub fn is_free(&self) -> bool { self.x.is_some() && self.y.is_some() }

    pub fn put(&mut self, x: f64, y: f64, is_upright: bool) {
        let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        (self.x, self.y) = (Some(x), Some(y));
        if is_upright { return (self.up, self.side) = (0, 0) }
        // The lowest line ends about a tenth lower than it begins, and mpv leaves a margin below it.
        self.up = SubtitlePlace::up_for(10.0 + 90.0 * y).clamp(-100, 100);
        self.side = (((x - 0.5) / SubtitlePlace::FARTHEST * 100.0).round() as i64).clamp(-100, 100);
    }

    /// Back to where mpv and the older settings count from.
    pub fn leave(&mut self) { (self.x, self.y, self.wide) = (None, None, None) }

    /// A step to the right or down, in hundredths of the screen.
    pub fn step(&mut self, right: f64, down: f64, is_upright: bool) {
        if let (Some(x), Some(y)) = (self.x, self.y) { self.put(x + right / 100.0, y + down / 100.0, is_upright) }
    }

    /// Wider or narrower around their middle, in twentieths of the screen. Near a side they move away from it for that.
    pub fn widen(&mut self, steps: f64, is_upright: bool) {
        let (Some(x), Some(y)) = (self.x, self.y) else { return };
        let next = (self.wide.unwrap_or(2.0 * x.min(1.0 - x)) + steps * 0.05).clamp(0.1, 1.0);
        let least = (next / 2.0 + 0.01).min(0.5);
        self.put(x.max(least).min(1.0 - least), y, is_upright);
        self.wide = Some(next);
    }

    /// Larger or smaller than they were. A width of the viewer's own goes along, so that the lines break where they did.
    pub fn resize(&mut self, scale: f64, from: &SubtitlePlace) {
        self.scale = clamped(scale, &SubtitleLook::SIZES);
        self.wide = from.wide.map(|wide| (wide * self.scale / from.scale.max(0.01)).min(1.0));
    }

    /// Steps grow with the size, so that both ends are near.
    pub fn grow(&mut self, steps: f64) {
        let scale = self.scale;
        let next = if scale < 1.5 || steps < 0.0 && scale <= 1.5 { scale + steps * 0.05 } else { (scale + steps * 0.25).max(1.5) };
        let from = *self;
        self.resize(next, &from);
    }

    pub fn size_words(&self) -> String { dates::percent(self.scale) }
    pub fn height_words(&self) -> String {
        match self.y {
            Some(y) => dates::percent(1.0 - y),
            None if self.up == 0 => tr!("Usual"),
            None if self.up > 0 => format!("+{}", self.up),
            None => format!("−{}", -self.up),
        }
    }
    pub fn wide_words(&self) -> String { self.wide.map_or_else(|| tr!("Usual"), dates::percent) }
    pub fn side_words(&self) -> String {
        match self.x.map_or(self.side, |x| ((x - 0.5) * 200.0).round() as i64) {
            0 => tr!("Middle"),
            side if side > 0 => tr!("%@ right", side),
            side => tr!("%@ left"; "side", -side),
        }
    }
}

/// The same for the engine, with the names that it has there. What isn't set here is as the engine has it by itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MPVSubtitleStyle {
    pub font_family: String,
    pub scale: f64,
    pub bold: bool,
    pub italic: bool,
    pub spacing: f64,
    pub text_color_hex: String,
    pub text_opacity: f64,
    /// "outline-and-shadow", or "background-box".
    pub border_style: &'static str,
    pub border_size: f64,
    pub border_color_hex: String,
    pub border_opacity: f64,
    pub back_color_hex: String,
    pub back_opacity: f64,
    pub shadow_offset: f64,
    pub blur: f64,
    /// From 0 to 100.
    pub pos: i64,
    /// What the controls lie over, from below and in hundredths. Only for the moment. `pos` has it already.
    pub covered: i64,
    /// How far to the right of the middle, as a part of the picture's width.
    pub side: f64,
    /// Anywhere on the screen, instead of `pos` and `side`. Only Apple's player knows it.
    pub anywhere: bool,
    pub x: f64,
    pub y: f64,
    pub roof: f64,
    pub floor: f64,
    pub wide: f64,
    pub has_second: bool,
    /// "no", "strip", or "spoken" for only what people say.
    pub ass_override: &'static str,
}

/// What the Subtitles page of Settings keeps.
pub struct SubtitleSettings;

impl SubtitleSettings {
    pub const KEY: &'static str = "SubtitleLook";
    pub const FITS: &'static str = "SubtitlesFitThemselves";
    /// Off until someone turns it on. Whoever never touched the switch has nothing stored, so this counts for them too.
    pub const FITS_USUALLY: bool = false;
    /// Files from add-ons move to where people talk in the film.
    pub fn fit_themselves() -> bool { Settings::bool(SubtitleSettings::FITS).unwrap_or(SubtitleSettings::FITS_USUALLY) }

    pub const HIDES_SOUNDS: &'static str = "SubtitlesHideSounds";
    /// Many series only have subtitles that also say "[door creaks]" and who speaks. Only Apple's player can leave that out.
    pub fn hides_sounds() -> bool { Settings::bool(SubtitleSettings::HIDES_SOUNDS).unwrap_or(false) && !PlaybackSettings::wants_sounds() }

    pub const ANIME: &'static str = "AnimeSubtitleLook";
    pub const ANIME_DIFFERS: &'static str = "AnimeSubtitlesDiffer";

    /// - `is_anime`: for anime, which can have a look of its own.
    pub fn look(is_anime: bool) -> SubtitleLook { SubtitleSettings::look_given(is_anime, SubtitleSettings::personal()) }
    pub(crate) fn look_given(is_anime: bool, given: Option<&SubtitleLook>) -> SubtitleLook {
        if is_anime && SubtitleSettings::anime_differs_given(given) {
            if let Some(kept) = SubtitleSettings::read(Settings::data(SubtitleSettings::ANIME).as_deref()).or_else(|| given.cloned()) { return kept }
            // Most anime brings a look, and then this one would never be seen.
            return SubtitleLook { styled: Some(StyledSubtitles::Mine), ..SubtitleSettings::usual() };
        }
        SubtitleSettings::usual()
    }

    fn usual() -> SubtitleLook { SubtitleSettings::read(Settings::data(SubtitleSettings::KEY).as_deref()).unwrap_or_default() }
    pub(crate) fn read(data: Option<&[u8]>) -> Option<SubtitleLook> { Saved::read(data, &SubtitleLook::default(), &[]) }

    /// For anime only once it has a look of its own.
    pub fn keep(look: &SubtitleLook, is_anime: bool) { SubtitleSettings::keep_given(look, is_anime, SubtitleSettings::personal()) }
    pub(crate) fn keep_given(look: &SubtitleLook, is_anime: bool, given: Option<&SubtitleLook>) {
        let key = if is_anime && SubtitleSettings::anime_differs_given(given) { SubtitleSettings::ANIME } else { SubtitleSettings::KEY };
        Settings::set_json(key, look);
    }

    pub fn anime_differs() -> bool { SubtitleSettings::anime_differs_given(SubtitleSettings::personal()) }
    pub(crate) fn anime_differs_given(given: Option<&SubtitleLook>) -> bool { Settings::bool(SubtitleSettings::ANIME_DIFFERS).unwrap_or(given.is_some()) }

    pub fn set_anime_differs(differs: bool) { Settings::set(SubtitleSettings::ANIME_DIFFERS, differs) }

    /// The look for anime that whoever built this app for their own devices put into it. See scripts/install.py.
    fn personal() -> Option<&'static SubtitleLook> {
        static GIVEN: LazyLock<Option<SubtitleLook>> = LazyLock::new(|| {
            // Beside PPlay's own folder, so that no update takes it along.
            SubtitleSettings::read(std::fs::read(places::kept().with_file_name("PPlay mine").join("anime-subtitles.json")).ok().as_deref())
        });
        GIVEN.as_ref()
    }
}
