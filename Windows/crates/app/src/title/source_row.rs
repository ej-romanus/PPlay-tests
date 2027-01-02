//! One source in the list: how good it is, what it is, and where it comes from and plays.

use crate::prelude::*;
use pplay_logic::title::{Quality, SourceRow as RowWords};

/// One source: how good it is, what it is, and where it comes from and plays.
#[derive(Clone, PartialEq)]
pub struct SourceRow {
    pub choice: SourceChoice,
    /// "Best quality", "Used before".
    pub marks: Vec<String>,
    pub is_wide: bool,
    /// It was tried just now and never showed a picture.
    pub did_not_open: bool,
}

impl View for SourceRow {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_large, choice) = (cx.theme(), cx.text_size().is_accessibility(), &self.choice);
        let (place, is_beside) = (RowWords::place(choice), self.is_wide && !is_large);
        let quality = self.quality(cx);
        let lines = els![
            text(RowWords::origin(choice)),
            RowWords::shared(choice).map(text),
            choice.spoken().map(text),
            RowWords::faults(choice, self.did_not_open).into_iter().enumerate().map(|(at, fault)| text(fault).id(at)).collect::<Vec<_>>(),
            (!is_beside && !place.is_empty()).then(|| text(RowWords::sentence(&place.join(", ")))),
        ];
        let badges = choice.facts.badges().iter().enumerate().map(|(at, badge)| format_badge(badge, 16.0).id(at)).collect();
        let parts = els![
            if is_large { quality } else { quality.width_at(82.0, H::Leading) },
            vstack(3.0, els![
                (!self.marks.is_empty()).then(|| text(self.marks.join(", ")).lettering(13.0, Bold).fg(theme.ink)),
                custom(Wrap::default(), badges).pad_y(1.0),
                vstack(3.0, lines).align(H::Leading).lettering(14.0, Regular).fg(theme.muted),
            ]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading),
            (is_beside && !place.is_empty()).then(|| {
                vstack(1.0, place.iter().enumerate().map(|(at, words)| text(RowWords::sentence(words)).id(at)).collect()).align(H::Trailing).lettering(14.0, Regular).fg(theme.muted).text_align(H::Trailing)
            }),
        ];
        if is_large { vstack(8.0, parts).align(H::Leading) } else { hstack(14.0, parts) }
            .fg(if RowWords::is_playable(choice) { theme.text } else { theme.muted }).pad_y(10.0)
            .flex(Flexible { max_w: Some(INF), min_h: Some(74.0), align: Align::LEADING, ..flexible() })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

impl SourceRow {
    fn quality(&self, cx: &mut Cx) -> El {
        let (theme, (name, spoken)) = (cx.theme(), RowWords::quality(&self.choice));
        let is_known = self.choice.facts.quality != Quality::Unknown;
        // Beside the badges it has a fixed width. Above them it grows as they do.
        let growth = if cx.text_size().is_accessibility() { cx.scaled(1.0) } else { 1.0 };
        text(name.as_str()).uppercase(false).title_lettering(if name.chars().count() > 2 { 20.0 } else { 30.0 } * growth).line_limit(1).minimum_scale_factor(0.6)
            .fg(if is_known && RowWords::is_playable(&self.choice) { theme.text } else { theme.muted }).accessibility_label(spoken.unwrap_or(name))
    }
}
