//! One download in a list.

use pplay_logic::downloads::DownloadSeen;

use crate::prelude::*;

#[derive(Clone, Default, PartialEq)]
pub struct DownloadFace {
    /// Whose picture it shows, if any.
    pub title: Option<TitleRef>,
    pub name: String,
    pub notes: Vec<String>,
    /// The one in the last note, which rolls when it changes.
    pub number: Option<i64>,
    /// How much of it is here, from 0 to 1.
    pub part: Option<f64>,
    /// How much of it the viewer has seen, for one that is complete.
    pub seen: DownloadSeen,
    /// `None` for what doesn't open.
    pub is_open: Option<bool>,
}

impl View for DownloadFace {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, seen, is_large) = (cx.theme(), self.seen, cx.text_size().is_accessibility());
        let has_picture = self.title.is_some();
        let area = if cx.measures().kind() == MeasuresKind::Phone { size(108.0, 61.0) } else { size(132.0, 74.0) };
        let picture = self.title.clone().map(|title| {
            TitlePicture::new(title, area).wide().shape(ArtShape::SmallStill).anchor(unit(0.5, 0.3)).without_name().el()
                .overlay_at(Align::BOTTOM, vstack(0.0, els![self.part.or(seen.part()).map(|part| progress_line(part, 7.0))]))
                .overlay_at(Align::TOP_TRAILING, vstack(0.0, els![(seen == DownloadSeen::Watched).then(|| {
                    icon(Icon::Check, 15.0).fg(Tone::WHITE).frame(24.0, 24.0).back(theme.veil(0.7), Shape::Circle).padding(5.0).text_up_to(TextSize::LARGE)
                })]))
        });
        let last = self.notes.len().saturating_sub(1);
        let notes = self.notes.iter().enumerate().map(|(place, note)| hstack(5.0, els![
            // An episode in its series' list has no picture to say it on.
            (!has_picture && seen == DownloadSeen::Watched && place == 0).then(|| icon(Icon::Check, 14.0).fg(theme.ink)),
            rolling(note.as_str(), if place == last { self.number } else { None }).lettering(14.0, Regular).fg(theme.muted),
        ]).id(place)).collect::<Vec<_>>();
        let words = vstack(3.0, els![
            hstack(6.0, els![
                text(self.name.as_str()).lettering(16.0, SemiBold).fg(theme.text),
                self.is_open.map(|is_open| icon(if is_open { Icon::Up } else { Icon::Down }, 16.0).fg(theme.muted)),
            ]),
            notes,
            seen.part().filter(|_| !has_picture).map(|part| progress_line(part, 0.0).max_width_at(160.0, H::Leading).pad_top(3.0)),
        ]).align(H::Leading).monospaced_digit().text_align(H::Leading);
        let parts = els![picture, words];
        if is_large { vstack(10.0, parts).align(H::Leading) } else { hstack(13.0, parts) }
            .flex(Flexible { max_w: Some(INF), min_h: Some(44.0), align: Align::LEADING, ..flexible() }).content_shape(Shape::RECT)
            .says(Says { value: seen.words().map(Into::into), is_whole: true, ..Says::default() })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}
