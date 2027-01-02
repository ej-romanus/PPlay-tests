//! The theme's letters. The fonts are those of `App/Look/Fonts`, which `scripts/fonts.py` makes, and their line heights are the design's.

use std::rc::Rc;

use pplay_logic::look::{Theme, ThemeName, TitleFit};
use pplay_ui::{Cx, El, Env, Font, H, Says, Setting, View, text};

use crate::env::{LETTERS, LookCx, TEXT_SIZE, THEME};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Weight { #[default] Regular, Medium, SemiBold, Bold }

pub use Weight::{Bold, Medium, Regular, SemiBold};

impl Weight { pub fn name(self) -> &'static str { match self { Regular => "Regular", Medium => "Medium", SemiBold => "SemiBold", Bold => "Bold" } } }

pub struct Lettering;

impl Lettering {
    /// Makes the themes' fonts known. Call it once, before anything is drawn. A font costs nothing until its theme is chosen.
    pub fn load() {
        macro_rules! add { ($($name:literal)*) => { $(pplay_text::add_font($name, include_bytes!(concat!("../../../../../App/Look/Fonts/", $name, ".ttf")));)* } }
        add!("PPlayCinema-Title" "PPlayCinema-Regular" "PPlayCinema-Medium" "PPlayCinema-SemiBold" "PPlayCinema-Bold"
             "PPlayBlackout-Title" "PPlayBlackout-Regular" "PPlayBlackout-Medium" "PPlayBlackout-SemiBold" "PPlayBlackout-Bold"
             "PPlayDaylight-Title" "PPlayDaylight-Regular" "PPlayDaylight-Medium" "PPlayDaylight-SemiBold" "PPlayDaylight-Bold"
             "PPlayDriveIn-Title" "PPlayDriveIn-Regular" "PPlayDriveIn-Medium" "PPlayDriveIn-SemiBold" "PPlayDriveIn-Bold"
             "PPlayTicket-Title" "PPlayTicket-Regular" "PPlayTicket-Medium" "PPlayTicket-SemiBold" "PPlayTicket-Bold");
    }

    /// The system's own heavy letters, for a title that a theme's title font has no letters for, such as a Japanese one. It would get them
    /// anyway, but in a size and with a line height made for the theme's font. `None` where that font has them all.
    pub fn substitute(text: &str, size: f64, theme: &Theme) -> Option<Font> {
        if pplay_text::covers(&format!("{}-Title", theme.lettering.family), text) { return None }
        // Cinema's titles are wide, and of these the system has wide letters too.
        let is_wide = theme.name == ThemeName::Cinema && text.chars().any(|letter| ('\u{400}'..='\u{52F}').contains(&letter));
        let mut font = Font::system(size, 800);
        if let pplay_ui::Face::System { width, .. } = &mut font.face && is_wide { *width = 125 }
        Some(font)
    }
}

/// Fonts of a theme, for what is drawn by hand.
pub trait ThemeFonts {
    /// Text that doesn't grow, such as a number inside an icon. What grows has `.lettering(…)`.
    fn fixed_font(&self, size: f64, weight: Weight) -> Font;
    /// The lettering of big titles. They are large already, and `big_title` sees to it that they fit.
    fn title_font(&self, size: f64) -> Font;
}

impl ThemeFonts for Theme {
    fn fixed_font(&self, size: f64, weight: Weight) -> Font { Font::named(names(self.lettering.family, weight.name()), size) }
    fn title_font(&self, size: f64) -> Font {
        let size = size * self.lettering.scale;
        Font { tracking: size * self.lettering.tracking, ..Font::named(names(self.lettering.family, "Title"), size) }
    }
}

/// Each name is made once, as many texts ask for it while a page is built.
fn names(family: &'static str, style: &'static str) -> Rc<str> {
    thread_local! { static KNOWN: std::cell::RefCell<Vec<(&'static str, &'static str, Rc<str>)>> = const { std::cell::RefCell::new(Vec::new()) }; }
    KNOWN.with_borrow_mut(|known| {
        if let Some(one) = known.iter().find(|one| one.0 == family && one.1 == style) { return one.2.clone() }
        let name: Rc<str> = format!("{family}-{style}").into();
        known.push((family, style, name.clone()));
        name
    })
}

fn lettered(env: &Env, setting: &mut Setting, size: f64, weight: Weight) {
    let (theme, now, letters) = (env.get(&THEME), env.get(&TEXT_SIZE), *env.get(&LETTERS));
    let before = &setting.font;
    setting.font = Font { even_digits: before.even_digits, italic: before.italic, ..theme.fixed_font(size * now.0 * letters, weight) };
}

pub trait Letters {
    /// The theme's text in this size, which grows with the size the viewer set. One line is 1.3 times as high.
    fn lettering(self, size: f64, weight: Weight) -> El;
    /// The same in a place that can't grow.
    fn fixed_lettering(self, size: f64, weight: Weight) -> El;
    /// The theme's big lettering, for the name of a page, a title or a quality.
    fn title_lettering(self, size: f64) -> El;
    /// The same for words that may be in a language that the theme's title font has no letters for.
    fn title_lettering_for(self, size: f64, words: &str) -> El;
}

impl Letters for El {
    #[track_caller]
    fn lettering(self, size: f64, weight: Weight) -> El { self.text_from(move |env, setting| lettered(env, setting, size, weight)) }
    #[track_caller]
    fn fixed_lettering(self, size: f64, weight: Weight) -> El { self.text_from(move |env, setting| setting.font = env.get(&THEME).fixed_font(size, weight)) }
    #[track_caller]
    fn title_lettering(self, size: f64) -> El { self.text_from(move |env, setting| titled(&env.get(&THEME), setting, size * *env.get(&LETTERS), None)) }
    #[track_caller]
    fn title_lettering_for(self, size: f64, words: &str) -> El {
        let words: Rc<str> = words.into();
        self.text_from(move |env, setting| titled(&env.get(&THEME), setting, size * *env.get(&LETTERS), Some(&words)))
    }
}

fn titled(theme: &Theme, setting: &mut Setting, size: f64, words: Option<&str>) {
    setting.font = words.and_then(|words| Lettering::substitute(words, size, theme)).unwrap_or_else(|| theme.title_font(size));
    setting.capitals = theme.lettering.capitals;
}

/// The name of a film or series, as large as two lines allow.
/// - `width`: the room it has.
#[track_caller]
pub fn big_title(text: impl Into<Rc<str>>, size: f64, width: f64, is_centred: bool) -> El { BigTitle { text: text.into(), size, width, is_centred }.el() }

#[derive(PartialEq)]
struct BigTitle { text: Rc<str>, size: f64, width: f64, is_centred: bool }

impl View for BigTitle {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, name, size) = (cx.theme(), self.text.clone(), self.size * cx.letters());
        let substitute = Lettering::substitute(&name, size, &theme);
        let fit = BigTitle::fit(&name, size, self.width, &theme, substitute.as_ref());
        let gap = if substitute.is_none() { size * fit.size * theme.lettering.scale * theme.lettering.line_gap } else { 0.0 };
        let side = if self.is_centred { H::Center } else { H::Leading };
        text(broken(&name, fit.first_line)).title_lettering_for(self.size * fit.size, &name).line_spacing(gap).line_limit(3).minimum_scale_factor(0.6).fixed(false, true)
            .text_align(side).max_width_at(self.width, side).says(Says { label: Some(name), role: Some(pplay_ui::Role::Heading), ..Says::default() })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

fn broken(text: &str, after: Option<usize>) -> String {
    let Some(words) = after else { return text.to_owned() };
    let parts: Vec<&str> = text.split(' ').filter(|part| !part.is_empty()).collect();
    parts[..words].join(" ") + "\n" + &parts[words..].join(" ")
}

impl BigTitle {
    fn fit(text: &str, size: f64, width: f64, theme: &Theme, substitute: Option<&Font>) -> TitleFit {
        let font = substitute.cloned().unwrap_or_else(|| theme.title_font(size));
        let text = if theme.lettering.capitals { text.to_uppercase() } else { text.to_owned() };
        let words: Vec<f64> = text.split(' ').filter(|part| !part.is_empty()).map(|word| pplay_text::width(word, &font)).collect();
        TitleFit::new(&words, pplay_text::width(" ", &font), width)
    }
}
