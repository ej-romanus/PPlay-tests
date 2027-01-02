//! What every part of a page can ask for, without being given it: the theme, the sizes, and how the viewer has set their computer.

use std::rc::Rc;

use pplay_logic::look::{Look, Measures, Theme, ThemeName, Tone};
use pplay_ui::{Bind, Cx, El, EnvKey, Font, OVER, OverLook, Size, size};

/// The colours, corners and letters around here. Set it with [`Themes::themed`] for a page, or with `.env(&THEME, …)` for a part of one.
pub static THEME: EnvKey<Theme> = EnvKey::new(|| Theme::new(ThemeName::Cinema, None, None));
/// The sizes that follow from the window.
pub static MEASURES: EnvKey<Measures> = EnvKey::new(Measures::default);
/// How much larger than usual words and icons are, see [`Measures::letters`].
pub static LETTERS: EnvKey<f64> = EnvKey::new(|| 1.0);
/// How large the viewer wants text, 1 being the usual size.
pub static TEXT_SIZE: EnvKey<TextSize> = EnvKey::new(|| TextSize::LARGE);
/// Nothing changes its place, and what comes and goes only fades.
pub static REDUCES_MOTION: EnvKey<bool> = EnvKey::new(|| false);
/// Colours alone aren't enough to tell two things apart.
pub static NEEDS_SHAPES: EnvKey<bool> = EnvKey::new(|| false);
/// More contrast, or less to see through.
pub static EYES: EnvKey<Eyes> = EnvKey::new(Eyes::default);
pub static IS_OFFLINE: EnvKey<bool> = EnvKey::new(|| false);
/// A film lies over this page, so nobody sees what changes on it.
pub static IS_UNDER_FILM: EnvKey<bool> = EnvKey::new(|| false);

/// The steps of the setting for the size of text. They are named as on Apple's devices, where `LARGE` is the usual one. Windows has every size
/// between that and 2.25 times as large.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct TextSize(pub f64);

impl TextSize {
    pub const LARGE: TextSize = TextSize(1.0);
    pub const X_LARGE: TextSize = TextSize(1.12);
    pub const XX_LARGE: TextSize = TextSize(1.24);
    pub const XXX_LARGE: TextSize = TextSize(1.35);
    pub const ACCESSIBILITY1: TextSize = TextSize(1.65);
    pub const ACCESSIBILITY2: TextSize = TextSize(1.94);
    pub const ACCESSIBILITY3: TextSize = TextSize(2.35);

    /// So large that what stands beside each other otherwise goes below each other.
    pub fn is_accessibility(self) -> bool { self.0 >= 1.6 }
}

/// What the viewer asks of the colours, in the computer's settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Eyes { pub more_contrast: bool, pub less_transparency: bool }

impl Eyes {
    /// The theme for these eyes.
    pub fn see(self, theme: Theme) -> Theme {
        let theme = if self.more_contrast { theme.clearer() } else { theme };
        if self.less_transparency { theme.solid() } else { theme }
    }
}

/// Swift's `@Environment(\.theme) private var theme` and so on.
pub trait LookCx {
    fn theme(&mut self) -> Rc<Theme>;
    fn measures(&mut self) -> Measures;
    fn letters(&mut self) -> f64;
    fn text_size(&mut self) -> TextSize;
    fn reduces_motion(&mut self) -> bool;
    fn needs_shapes(&mut self) -> bool;
    fn eyes(&mut self) -> Eyes;
    fn is_offline(&mut self) -> bool;
    fn is_under_film(&mut self) -> bool;
    /// Swift's `@ScaledMetric`: a size that grows with the text beside it.
    fn scaled(&mut self, size: f64) -> f64 { size * self.text_size().0 }
}

impl LookCx for Cx<'_> {
    fn theme(&mut self) -> Rc<Theme> { self.env(&THEME) }
    fn measures(&mut self) -> Measures { *self.env(&MEASURES) }
    fn letters(&mut self) -> f64 { *self.env(&LETTERS) }
    fn text_size(&mut self) -> TextSize { *self.env(&TEXT_SIZE) }
    fn reduces_motion(&mut self) -> bool { *self.env(&REDUCES_MOTION) }
    fn needs_shapes(&mut self) -> bool { *self.env(&NEEDS_SHAPES) }
    fn eyes(&mut self) -> Eyes { *self.env(&EYES) }
    fn is_offline(&mut self) -> bool { *self.env(&IS_OFFLINE) }
    fn is_under_film(&mut self) -> bool { *self.env(&IS_UNDER_FILM) }
}

pub trait Themes {
    /// Hands the chosen theme down, with the colour of the title that a page is about.
    fn themed(self, tint: Option<Tone>) -> El;
    /// Hands a theme down, for what is darker or lighter than the page around it. Text in it has the theme's colour.
    fn in_theme(self, theme: Theme) -> El;
    /// Text in here doesn't get larger than this, however large the viewer has it: Swift's `.dynamicTypeSize(...DynamicTypeSize.xxLarge)`, and with
    /// [`TextSize::LARGE`] `.dynamicTypeSize(.large)`.
    fn text_up_to(self, most: TextSize) -> El;
    /// Something over the page, Swift's `.sheet` with `.sheetSize`: larger where its words are. What was measured already has `.sheet(…)`.
    fn grown_sheet(self, is: Bind<bool>, usual: Size, make: impl Fn() -> El + 'static) -> El;
}

impl Themes for El {
    #[track_caller]
    fn themed(self, tint: Option<Tone>) -> El {
        let page = self;
        pplay_ui::part(move |cx| {
            let theme = cx.eyes().see(Look::shared().theme(tint));
            page.clone().in_theme(theme)
        })
    }
    #[track_caller]
    fn in_theme(self, theme: Theme) -> El { self.fg(theme.text).env(&OVER, over(&theme)).env(&THEME, theme) }
    #[track_caller]
    fn grown_sheet(self, is: Bind<bool>, usual: Size, make: impl Fn() -> El + 'static) -> El {
        let (page, make) = (self, Rc::new(make));
        pplay_ui::part(move |cx| {
            let (letters, make) = (cx.letters(), make.clone());
            page.clone().sheet(is.clone(), size((usual.w * letters).round(), (usual.h * letters).round()), move || make())
        })
    }
    #[track_caller]
    fn text_up_to(self, most: TextSize) -> El { self.env_from(&TEXT_SIZE, move |now| if *now > most { most } else { *now }) }
}

/// Menus, questions and sheets in a theme's colours and letters.
fn over(theme: &Theme) -> OverLook {
    let font = |weight: &str, size: f64| Font::named(format!("{}-{weight}", theme.lettering.family), size);
    OverLook {
        back: theme.bar.color(), edge: theme.line.color(), fg: theme.text.color(), muted: theme.muted.color(), accent: theme.main_back().color(), danger: theme.danger().color(),
        lit: theme.faint(0.12).color(), lit_fg: theme.text.color(), shade: pplay_ui::Color::BLACK.opacity(if theme.is_light() { 0.34 } else { 0.5 }), corner: theme.corner.clamp(8.0, 14.0),
        font: font("Medium", 14.0), title_font: font("Bold", 17.0),
    }
}
