//! A film or series with its wide artwork, and its name on that in its own lettering.

use crate::prelude::*;
use crate::title::HasTitleMenu;

pub struct WideCard { pub poster: Poster }

impl View for WideCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, poster) = (cx.theme(), cx.measures(), &self.poster);
        let (size, corner, title) = (measures.wide_card(), theme.still_corner, TitleRef::from(poster));
        // The name stands over it.
        let art = { let title = title.clone(); move || TitlePicture::new(title.clone(), size).wide().shape(ArtShape::Still).without_name().el() };
        let name_size = if measures.kind() == MeasuresKind::Phone { 20.0 } else { 25.0 };
        let foot = zstack(els![
            Shape::uneven(0.0, corner, corner, 0.0).fill(linear(&[Tone::BLACK.opacity(0.0).into(), Tone::BLACK.opacity(0.4).into(), Tone::BLACK.opacity(0.72).into()], Unit::TOP, Unit::BOTTOM)).height(size.h * 0.62),
            TitleName::new(poster.name.as_str(), poster.logo.clone(), name_size, (size.w * 0.62).round()).el().fg(Tone::WHITE).pad_x(14.0).pad_bottom(12.0),
        ]).align(Align::BOTTOM_LEADING).text_up_to(TextSize::X_LARGE);
        let has_oscar = poster.has_oscar == Some(true);
        let label = art().tells_place().overlay_at(Align::BOTTOM_LEADING, foot)
            .overlay_at(Align::TOP_LEADING, if has_oscar { poster_badge(tr!("Oscar winner")).text_up_to(TextSize::XX_LARGE) } else { empty() });
        let spoken = if has_oscar { tr!("%@, Oscar winner", &*poster.name) } else { poster.name.clone() };
        title_card(title, art, label).still().preview(Some(poster.clone())).el()
            .says(Says { label: Some(spoken.into()), role: Some(Role::Button), is_whole: true, ..Says::default() }).title_menu(poster)
    }
}
