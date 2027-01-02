//! The look the viewer chose.

use super::tone::tone;
use super::{PosterSize, Theme, ThemeName, Tone};
use pplay_base::{Settings, Signal, shared, tr_str};

/// The look the viewer chose: one of the themes, and maybe an accent of their own. Window's thread only.
pub struct Look {
    name: Signal<ThemeName>,
    accent: Signal<Option<Tone>>,
    poster_size: Signal<PosterSize>,

    /// Of the page on screen, for the bar beside or below it.
    pub tint: Signal<Option<Tone>>,
    /// The page on screen was moved so far that nothing of its tint is left at its top. The bar there goes over to the page's own colour with it.
    pub is_past_glow: Signal<bool>,
    /// The page on screen is dark in every theme, and the bar goes on in this colour.
    pub bar_tone: Signal<Option<Tone>>,
    /// The page on screen has artwork under the window's own buttons.
    pub is_over_artwork: Signal<bool>,
}

shared!(Look);

impl Look {
    /// What is saved, in this order: the theme, the accent and the posters' size.
    pub fn new() -> Look {
        let (name, accent, poster_size) = Look::saved();
        Look {
            name: Signal::new(name),
            accent: Signal::new(accent),
            poster_size: Signal::new(poster_size),
            tint: Signal::default(),
            is_past_glow: Signal::default(),
            bar_tone: Signal::default(),
            is_over_artwork: Signal::default(),
        }
    }

    fn saved() -> (ThemeName, Option<Tone>, PosterSize) {
        (
            Settings::text("Theme").and_then(|name| ThemeName::from_raw(&name)).unwrap_or(ThemeName::Cinema),
            Settings::text("Accent").and_then(|hex| Tone::read(&hex)),
            Settings::text("PosterSize").and_then(|size| PosterSize::from_raw(&size)).unwrap_or(PosterSize::Usual),
        )
    }

    /// The colours to choose from, beside the theme's own and any other.
    pub fn accents() -> [(&'static str, Tone); 5] {
        [(tr_str!("Tomato"), tone("#FF6A4D")), (tr_str!("Marigold"), tone("#FFB931")), (tr_str!("Mint"), tone("#4FD6B4")), (tr_str!("Sky"), tone("#5CB8FF")),
         (tr_str!("Violet"), tone("#B794FF"))]
    }

    pub fn name(&self) -> ThemeName { self.name.get() }
    /// Its lettering is among the app's own, so there is nothing to load.
    pub fn set_name(&self, name: ThemeName) {
        if name == self.name.peek() { return }
        self.name.set(name);
        Settings::set("Theme", name.raw());
    }

    /// `None` for the theme's own.
    pub fn accent(&self) -> Option<Tone> { self.accent.get() }
    pub fn set_accent(&self, accent: Option<Tone>) {
        self.accent.set(accent);
        match accent { Some(accent) => Settings::set("Accent", accent.hex()), None => Settings::remove("Accent") }
    }

    pub fn poster_size(&self) -> PosterSize { self.poster_size.get() }
    pub fn set_poster_size(&self, size: PosterSize) {
        self.poster_size.set(size);
        if size == PosterSize::Usual { Settings::remove("PosterSize") } else { Settings::set("PosterSize", size.raw()) }
    }

    /// Something else changed what is saved.
    pub fn read_again(&self) {
        let (name, accent, poster_size) = Look::saved();
        self.name.set(name);
        self.accent.set(accent);
        self.poster_size.set(poster_size);
    }

    /// Of the bar beside or below the page on screen.
    pub fn bar_theme(&self) -> Theme {
        let theme = self.theme(self.tint.get());
        let Some(bar_tone) = self.bar_tone.get() else { return theme };
        let mut theme = theme.on_film();
        (theme.background, theme.glow, theme.line) = (bar_tone, bar_tone, Tone::WHITE.opacity(0.14));
        // The page's own ink is made for the page's own ground. This one is for dark ones already.
        theme.ink = theme.hero_play;
        for _ in 0..14 {
            if theme.ink.contrast(bar_tone) >= 4.5 { break }
            theme.ink = theme.ink.mixed(Tone::WHITE, 0.18);
        }
        theme.edge = None;
        theme
    }

    pub fn theme(&self, tint: Option<Tone>) -> Theme { Theme::new(self.name.get(), tint, self.accent.get()) }
}

impl Default for Look { fn default() -> Look { Look::new() } }
