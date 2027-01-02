//! A list of films and series: its name, what is known of it, and its first posters if they are known.

use std::sync::Arc;

use crate::prelude::*;
use pplay_logic::lists::{AddonList, KeptLists, ListCard as Facts};

/// A list of films and series: its name, what is known of it, and its first posters if they are known.
pub struct ListCard { pub list: Facts, pub open: Act }

impl View for ListCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_large, size, open) = (cx.theme(), cx.text_size().is_accessibility(), Facts::size(&cx.measures()), self.open.clone());
        let list = &self.list;
        let words = vstack(4.0, els![
            text(list.name.as_str()).lettering(17.0, Bold).fg(theme.text).line_limit(if is_large { 4 } else { 2 }),
            for_each(list.facts.iter(), |fact| fact.to_string(), |fact| text(fact.as_str()).lettering(13.0, Medium).fg(theme.muted).line_limit(1)),
        ]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading);
        // Larger words need the room.
        let beside = (!is_large).then(|| if list.posters.is_empty() { icon(Icon::List, 26.0).fg(theme.muted) } else { fan(&list.posters, size.h - 28.0, &theme) });
        hstack(14.0, els![words, beside]).padding(14.0).width(size.w).min_height(size.h).back(theme.surface, Shape::rounded(theme.still_corner))
            .lift_button(move || open()).says(Says { label: Some(list.label().into()), role: Some(Role::Button), is_whole: true, ..Says::default() })
    }
}

/// The first one in front, and each of the others a little smaller and farther right.
fn fan(posters: &[Url], height: f64, theme: &Theme) -> El {
    let (step, first) = (17.0, (height * 2.0 / 3.0).round());
    let count = posters.len().min(3);
    zstack((0..count).rev().map(|place| {
        let high = (height * (1.0 - 0.13 * place as f64)).round();
        let size = size((high * 2.0 / 3.0).round(), high);
        Artwork::new(Some(posters[place].clone()), size, ArtShape::Poster).el()
            .background(Shape::rounded(theme.poster_corner + 2.0).fill(theme.surface).padding(-2.0)).offset(first + step * place as f64 - size.w, 0.0).id(place)
    }).collect()).align(Align::LEADING).frame_at(first + step * (count as f64 - 1.0), height, Align::LEADING)
}

/// The cards of lists, which can be kept from here.
pub struct ListStrip {
    pub addons: Vec<AddonList>,
    pub lists: Arc<Vec<TitleList>>,
    /// One of them was opened.
    pub on_open: Act,
}

impl ListStrip {
    pub fn new(lists: Arc<Vec<TitleList>>) -> ListStrip { ListStrip { addons: vec![], lists, on_open: Rc::new(|| {}) } }
}

impl View for ListStrip {
    fn body(&self, _: &mut Cx) -> El {
        let leads = |step: PageStep| { let on_open = self.on_open.clone(); Rc::new(move || { on_open(); Places::shared().push(step.clone()) }) as Act };
        strip(els![
            for_each(self.addons.iter(), |list| list.id.clone(), |list| ListCard { list: Facts::from(list), open: leads(PageStep::Discover { choice: Some(list.id.clone()) }) }.el()),
            for_each(self.lists.iter(), |list| list.path.clone(), |list| {
                let kept = list.clone();
                ListCard { list: Facts::from(list), open: leads(PageStep::List(list.clone())) }.el().context_menu(move || {
                    let (is_kept, list) = (KeptLists::shared().holds(&kept), kept.clone());
                    vec![MenuItem::new(Facts::keeps(&kept), move || KeptLists::shared().toggle(&list)).icon(icon(if is_kept { Icon::Close } else { Icon::Library }, 18.0))]
                })
            }),
        ])
    }
}

/// Lists that are on their way.
#[track_caller]
pub fn blank_lists() -> El {
    part(|cx| {
        let (theme, measures) = (cx.theme(), cx.measures());
        let size = Facts::size(&measures);
        strip((0..Facts::blanks(&measures)).map(|place| Shape::rounded(theme.still_corner).fill(theme.surface).frame(size.w, size.h).breathes(place).id(place)).collect())
            .allows_hit_testing(false).accessibility_hidden(true)
    })
}
