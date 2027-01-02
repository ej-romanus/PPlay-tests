//! A format of picture or sound as its makers show it, and things on as many lines as they need. What a badge says is in `pplay_logic::look`.

use pplay_logic::look::{BadgeShape, FormatBadge};
use pplay_ui::{Arranged, El, Kids, Layout, Prop, Says, Shape, els, hstack, part, point, size, text};

use crate::env::LookCx;
use crate::look::{Bold, Letters, Named, SemiBold, named_icon};

/// As high as the text beside it, and in its colour. 16 is the usual size.
#[track_caller]
pub fn format_badge(badge: &FormatBadge, plain: f64) -> El {
    let (badge, words) = (badge.clone(), badge.words.clone());
    part(move |cx| {
        // As large as its words.
        let size = cx.scaled(plain) * cx.letters();
        match badge.shape {
            BadgeShape::Mark(mark) => hstack(size * 0.35, els![
                named_icon(mark, 400.0, size * badge.shape.height()),
                (!badge.text.is_empty()).then(|| text(badge.text.as_str()).lettering(plain, SemiBold)),
            ]),
            BadgeShape::Line => text(badge.text.as_str()).lettering(plain * 0.8, Bold).pad_x(size * 0.3).overlay(lined(size * 0.24)),
            BadgeShape::Plain => text(badge.text.as_str()).lettering(plain, SemiBold),
        }
    }).says(Says { label: Some(words.as_str().into()), is_whole: true, ..Says::default() }).named(words)
}

/// A fine line in the colour of the text around it.
#[track_caller]
fn lined(corner: f64) -> El {
    pplay_ui::canvas(move |painter, size| {
        let (shape, fg) = (Shape::rounded(corner), painter.fg());
        painter.border(&shape, size.rect(), fg.opacity(0.55), 1.2);
    })
}

/// Things beside each other, on as many lines as they need: `custom(Wrap::default(), els![…])`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wrap { pub gap: f64, pub line_gap: f64 }
impl Default for Wrap { fn default() -> Wrap { Wrap { gap: 12.0, line_gap: 5.0 } } }

impl Layout for Wrap {
    fn lay_out(&self, offered: Prop, kids: &mut Kids) -> Arranged {
        let room = Prop::new(offered.w.filter(|width| width.is_finite()), None);
        let most = offered.w.unwrap_or(f64::INFINITY);
        // Each line's elements with where they begin, and its height.
        let mut lines: Vec<(Vec<(f64, f64)>, f64)> = vec![];
        let (mut x, mut wide) = (0.0, 0.0_f64);
        for place in 0..kids.len() {
            let takes = kids.measure(place, room);
            // A width that was rounded down to whole pixels still holds what it was made for.
            if lines.is_empty() || x > 0.0 && x + takes.w > most + 1.0 { lines.push((vec![], 0.0)); x = 0.0 }
            if let Some(line) = lines.last_mut() { line.0.push((x, takes.h)); line.1 = line.1.max(takes.h) }
            wide = wide.max(x + takes.w);
            x += takes.w + self.gap;
        }
        let (mut places, mut y) = (vec![], 0.0);
        for (line, height) in &lines { for (x, h) in line { places.push((point(*x, y + (height - h) / 2.0), room)) } y += height + self.line_gap }
        // Whole, so that a sum with other widths comes out the same again and this still fits.
        Arranged { size: size(wide.ceil(), (y - self.line_gap).max(0.0)), places }
    }
}
