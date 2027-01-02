//! What fits a description, and the way to one.

use crate::home::home_section;
use crate::prelude::*;
use crate::search::{Opened, chip_row};
use crate::title::HasTitleMenu;
use pplay_logic::search::{DescribeStrip as Describing, DescribedRow, DescribedRows as Said};

/// The films and series that fit what the viewer described, each kind in a row of its own.
pub struct DescribedRows {
    pub rows: Rc<Vec<DescribedRow>>,
    /// A word of the description that nothing here goes by.
    pub left_out: Option<String>,
    /// They are from the words before.
    pub is_dim: bool,
    pub on_open: Opened,
}

impl View for DescribedRows {
    fn body(&self, cx: &mut Cx) -> El {
        if self.rows.is_empty() { return empty() }
        let measures = cx.measures();
        let size = measures.poster();
        let rows = for_each(self.rows.iter(), |row| row.id.clone(), |row| {
            home_section(row.name.as_str(), strip(for_each(row.items.iter(), |poster| poster.key(), |poster| {
                let (open, name) = (self.on_open.clone(), poster.name.clone());
                poster_card(poster, size).on_open(move || open(&name)).title_menu(poster)
            }))).el()
        });
        vstack(measures.row_gap(), els![rows, self.left_out.as_ref().map(|left_out| remark(Said::remark(left_out)))]).align(H::Leading).opacity(if self.is_dim { 0.6 } else { 1.0 })
    }
}

/// Shows that one can describe something too, or have a title picked.
pub struct DescribeStrip { pub search: Rc<dyn Fn(&str)> }

impl View for DescribeStrip {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, describing, opens) = (cx.theme(), cx.keep(Describing::default), cx.env(&OPEN_TITLE));
        // Others every day.
        let (examples, picking) = (Describing::offered_today(), describing.picking.get());
        let face = ChipFace::new(describing.pick_words()).icon(Icon::Bolt).tone(theme.ink).busy(picking);
        let pick = face.el().press_button(move || { let opens = opens.clone(); describing.pick(Core::shared(), move |title| opens.open(title, None)) })
            .disabled(picking).accessibility_hint(tr!("Opens a well-liked title you haven’t watched yet"));
        let chips = els![pick, for_each(examples, |words| words.clone(), |words| { let (search, wanted) = (self.search.clone(), words.clone()); chip(words.as_str(), false, move || search(&wanted)) })];
        home_section(tr!("Ask, or describe it"), chip_row(chips).pad_y(-3.0)).el()
    }
}

/// For a name that was mistyped.
pub struct MeantNames { pub names: Vec<String>, pub search: Rc<dyn Fn(&str)> }

impl View for MeantNames {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        let chips = || for_each(self.names.iter().cloned(), |name| name.clone(), |name| { let (search, wanted) = (self.search.clone(), name.clone()); chip(name.as_str(), false, move || search(&wanted)) });
        vstack(9.0, els![
            text(tr!("Did you mean")).lettering(15.0, SemiBold).fg(theme.muted).says(Says { role: Some(Role::Heading), ..Says::default() }),
            // Beside each other, and below each other where there is no room for that.
            fits(Some(Axis::Across), els![hstack(6.0, chips()), vstack(2.0, chips()).align(H::Leading)]).pad_y(-3.0),
        ]).align(H::Leading).fill_width(H::Leading).in_margins()
    }
}
