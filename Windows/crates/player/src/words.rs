//! The viewer's look for subtitles, as the engine draws them.

use pplay_draw::geom::{Rect, Size};
use pplay_logic::player::SubtitleKind;
use pplay_logic::player::controls::SubtitleArea;
use pplay_logic::player::look::{MPVSubtitleStyle, SubtitleLook, SubtitleSettings};
use pplay_words::{Around, Free, Style, Styled, WordsScreen, colour};

/// The view that the film is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    /// In points, and how many pixels there are to one.
    pub size: Size, pub scale: f64,
}
impl Default for View { fn default() -> View { View { size: Size { w: 0.0, h: 0.0 }, scale: 1.0 } } }
impl View {
    pub fn pixels(&self) -> (u32, u32) { ((self.size.w * self.scale).round().max(0.0) as u32, (self.size.h * self.scale).round().max(0.0) as u32) }
    pub fn is_there(&self) -> bool { self.size.w > 1.0 && self.size.h > 1.0 }
}

/// What the subtitles go by besides their look.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stands { pub area: SubtitleArea, pub kind: SubtitleKind, pub has_second: bool, pub covered: i64, pub is_hdr: bool }

pub(crate) fn style(look: &SubtitleLook, of: Stands) -> Style {
    let (is_upright, look) = (of.area.is_upright(), of.area.drawn(look, of.kind, true));
    let between = of.area.between(look.place(is_upright), of.has_second);
    let made = look.engine(is_upright, of.has_second, of.covered, between);
    Style { has_second: of.has_second, hides_sounds: SubtitleSettings::hides_sounds(), brightness: if of.is_hdr { look.brightness } else { 1.0 }, ..translated(&made) }
}
/// How high the second language stands.
pub(crate) fn second_height(look: &SubtitleLook, of: Stands) -> f64 {
    let is_upright = of.area.is_upright();
    look.place(is_upright).rest(is_upright, of.covered) as f64
}

fn translated(made: &MPVSubtitleStyle) -> Style {
    Style {
        font: made.font_family.clone(), scale: made.scale, is_bold: made.bold, is_slanted: made.italic, spacing: made.spacing,
        colour: colour(&made.text_color_hex, made.text_opacity), edge: made.border_size, edge_colour: colour(&made.border_color_hex, made.border_opacity),
        back_colour: colour(&made.back_color_hex, made.back_opacity), shadow: made.shadow_offset, blur: made.blur,
        around: if made.border_style == "background-box" { Around::Box } else { Around::EdgeAndShadow },
        pos: made.pos as f64, covered: made.covered as f64, side: made.side,
        free: made.anywhere.then_some(Free { x: made.x, y: made.y, roof: made.roof, floor: made.floor, wide: made.wide }),
        styled: match made.ass_override { "strip" => Styled::Plain, "spoken" => Styled::Spoken, _ => Styled::Own },
        ..Style::default()
    }
}

/// - `picture`: where the film is in the view, in pixels.
pub(crate) fn screen(view: View, picture: Rect, film: (u32, u32), is_hdr: bool) -> WordsScreen {
    WordsScreen { size: view.pixels(), picture: [picture.x, picture.y, picture.w, picture.h], film, is_ordinary_hd: !is_hdr && film.1 >= 720 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pplay_base::Settings;
    use pplay_draw::geom::size;
    use pplay_logic::player::look::{StyledSubtitles, SubtitleStyle};

    fn of(size: Size) -> Stands {
        Stands { area: SubtitleArea::new(Some(16.0 / 9.0), size, 0.0, false), kind: SubtitleKind::Plain, has_second: false, covered: 0, is_hdr: false }
    }

    #[test]
    fn a_look_becomes_the_same_for_the_engine() {
        Settings::alone();
        let usual = style(&SubtitleLook::default(), of(size(1280.0, 720.0)));
        assert_eq!((usual.colour, usual.around, usual.pos, usual.styled, usual.free), (0xFFFF_FFFF, Around::EdgeAndShadow, 96.0, Styled::Own, None));
        assert!(usual.is_bold && (usual.edge - 1.8).abs() < 1e-9);
        let boxed = style(&SubtitleLook { styled: Some(StyledSubtitles::Mine), ..SubtitleLook::of(SubtitleStyle::Boxed) }, Stands { covered: 20, has_second: true, ..of(size(1280.0, 720.0)) });
        assert_eq!((boxed.around, boxed.edge, boxed.styled, boxed.pos, boxed.has_second), (Around::Box, 0.0, Styled::Spoken, 68.0, true));
        let mut moved = SubtitleLook::default();
        moved.change(false, |place| place.put(0.3, 0.2, false));
        let free = style(&moved, of(size(1280.0, 720.0))).free.unwrap();
        assert!((free.x - 0.3).abs() < 1e-9 && (free.y - 0.2).abs() < 1e-9);
    }

    #[test]
    fn an_upright_window_keeps_them_in_the_black_below() {
        Settings::alone();
        let here = of(size(800.0, 1200.0));
        let free = style(&SubtitleLook::default(), here).free.unwrap();
        // The picture is 450 high and ends at 825.
        assert!((free.roof - 825.0 / 1200.0).abs() < 1e-3 && free.floor > free.roof && free.floor <= 1.0, "{free:?}");
        assert_eq!(second_height(&SubtitleLook::default(), here), 96.0);
    }

    #[test]
    fn only_hdr_films_get_darker_letters() {
        Settings::alone();
        let look = SubtitleLook { brightness: 0.6, ..SubtitleLook::default() };
        assert_eq!(style(&look, of(size(1280.0, 720.0))).brightness, 1.0);
        assert_eq!(style(&look, Stands { is_hdr: true, ..of(size(1280.0, 720.0)) }).brightness, 0.6);
    }
}
