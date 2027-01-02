//! A poster with its place in the list, in large outlines half behind it.

use crate::prelude::*;
use crate::title::HasTitleMenu;
use pplay_logic::home::{Newness, Numeral, RankedPoster as Ranks};

pub struct RankedPoster { pub number: i64, pub poster: Poster }

impl RankedPoster {
    /// The same as a card that leads to its title's page.
    #[track_caller]
    pub fn card(self) -> El {
        part(move |cx| {
            let (size, title, pictured) = (cx.measures().ranked_poster(), TitleRef::from(&self.poster), TitleRef::from(&self.poster));
            title_card(title, move || TitlePicture::new(pictured.clone(), size).el(), RankedPoster { number: self.number, poster: self.poster.clone() }.el())
                .preview(Some(self.poster.clone())).title_menu(&self.poster)
        })
    }
}

impl View for RankedPoster {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size, number) = (cx.theme(), cx.measures().ranked_poster(), self.number);
        PosterView::new(Some(TitleRef::from(&self.poster))).size(size).new_badge(Newness::is_new(self.poster.day.as_deref())).el()
            .width_at(Ranks::width(number, size), H::Trailing)
            .background_at(Align::TOP_LEADING, outlined_numeral(number, &theme).frame(size.w * Ranks::numeral(number).0, size.h - 4.0).pad_y(2.0))
            .says(Says { label: Some(Ranks::spoken(number, &self.poster.name).into()), is_whole: true, ..Says::default() })
    }
}

/// A number in the theme's big lettering, as high as its frame, from the frame's left edge on. Some digits are made of parts that lie over each other. The
/// lines that they have inside of the digit go under its filling.
#[track_caller]
pub fn outlined_numeral(number: i64, theme: &Theme) -> El {
    let (font, line, fill) = (Font { tracking: 0.0, size: 200.0, ..theme.title_font(200.0) }, theme.muted.opacity(0.8), theme.background);
    canvas(move |painter, size| {
        let digits = pplay_text::outlines(&number.to_string(), &font);
        // Closer together than words are written.
        let (mut whole, mut place) = (Path::new(), 0.0);
        for digit in &digits {
            let area = digit.bounds();
            whole.steps.extend(digit.moved(place - area.x, 0.0).steps);
            place = whole.bounds().max_x() + Numeral::BETWEEN;
        }
        let area = whole.bounds();
        let Some((wide, high)) = Numeral::scale(area, size) else { return };
        let shape = whole.changed(Xf { a: wide, b: 0.0, c: 0.0, d: high, e: 2.0 - area.x * wide, f: size.h - area.max_y() * high });
        painter.stroke(&shape, line, Line::round(4.0));
        painter.path(&shape, fill);
    }).accessibility_hidden(true)
}
