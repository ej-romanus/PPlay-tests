//! How the places in the bar at the top are written. Apart from the view, so that it can be tested.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::prelude::*;

/// How the places are written, so that they never lie on what is beside them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TopForm {
    pub size: f64,
    /// On each side of a word.
    pub room: f64,
    pub spacing: f64,
    /// Only the current place has its word, and the others are icons.
    pub has_icons: bool,
}

impl TopForm {
    /// The best looking first. The last one is taken if nothing fits.
    pub const ALL: [TopForm; 5] = [TopForm::new(17.0, 18.0, 2.0, false), TopForm::new(17.0, 12.0, 2.0, false), TopForm::new(15.5, 8.0, 2.0, false),
                                   TopForm::new(14.5, 6.0, 0.0, false), TopForm::new(15.5, 8.0, 0.0, true)];
    pub const SEARCH: f64 = 23.0;
    pub const ICON: f64 = 22.0;

    /// Of the round button in the corner, with what has to stay free beside it.
    pub const CORNER: f64 = 46.0 + 10.0;

    const fn new(size: f64, room: f64, spacing: f64, has_icons: bool) -> TopForm { TopForm { size, room, spacing, has_icons } }

    /// - `width`: of the bar without its margins, and `lead` is what a window's own buttons take of it.
    /// - `names`: how wide the places' words are in letters of one point. The search has an icon.
    pub fn fitting(width: f64, lead: f64, names: &[f64]) -> TopForm {
        // The row stands in the middle, so what is kept free on one side is on the other too.
        TopForm::ALL.into_iter().find(|form| form.row(names) <= width - 2.0 * (lead + TopForm::CORNER)).unwrap_or(TopForm::ALL[TopForm::ALL.len() - 1])
    }

    pub fn row(&self, names: &[f64]) -> f64 {
        let button = |inside: f64, room: f64| (inside + 2.0 * room).max(44.0);
        let (search, gaps) = (button(TopForm::SEARCH, self.room.min(10.0)), names.len() as f64 * self.spacing);
        if !self.has_icons { return search + gaps + names.iter().map(|name| button(name * self.size, self.room)).sum::<f64>() }
        // As if the longest were the current one, or the form could change with the place.
        let longest = names.iter().copied().fold(0.0, f64::max);
        search + gaps + button(longest * self.size, self.room) + names.len().saturating_sub(1) as f64 * button(TopForm::ICON, self.room)
    }

    /// Measured once for each font and language.
    pub fn widths(names: &[String], theme: &Theme) -> Rc<[f64]> {
        type Known = HashMap<(&'static str, Vec<String>), Rc<[f64]>>;
        thread_local! { static MEASURED: RefCell<Known> = RefCell::default(); }
        let key = (theme.lettering.family, names.to_vec());
        if let Some(known) = MEASURED.with(|measured| measured.borrow().get(&key).cloned()) { return known }
        let font = theme.fixed_font(100.0, SemiBold);
        let widths: Rc<[f64]> = names.iter().map(|name| pplay_text::width(name, &font) / 100.0).collect();
        MEASURED.with(|measured| measured.borrow_mut().insert(key, widths.clone()));
        widths
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pplay_base::AppLanguage;

    /// The cases of `Tests/LanguageTests.swift`, in the words of every language.
    #[test]
    fn the_places_never_lie_on_what_is_beside_them() {
        Lettering::load();
        for language in ["en", "es", "pt-BR", "fr", "de", "it", "ru", "tr", "ja", "ko", "zh-Hans"] {
            AppLanguage::set_viewer(&[language], "GB", None);
            let names = [tr!("Home"), tr!("Series"), tr!("Films"), tr!("Discover"), tr!("Library"), tr!("Calendar")].to_vec();
            for &name in ThemeName::ALL {
                let widths = TopForm::widths(&names, &Theme::new(name, None, None));
                for width in [700.0, 744.0, 800.0, 834.0, 930.0, 1024.0, 1366.0] {
                    for lead in [0.0, 60.0] {
                        let bar = width - 2.0 * 34.0;
                        let form = TopForm::fitting(bar, lead, &widths);
                        assert!((bar - form.row(&widths)) / 2.0 >= lead + TopForm::CORNER, "{language}, {name:?}, {width} points");
                    }
                }
                assert!(!TopForm::fitting(1366.0 - 68.0, 0.0, &widths).has_icons);
            }
        }
    }
}
