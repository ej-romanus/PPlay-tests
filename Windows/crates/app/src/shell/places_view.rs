//! The places on top of each other, and what lies over their pages.

use std::collections::BTreeSet;

use crate::prelude::*;
use crate::shell::{PlacesTopBar, settings_stack, title_stack};

/// The places on top of each other. Only one can be seen, and the others stay as they were left.
#[track_caller]
pub fn places_view() -> El { part(body) }

fn body(cx: &mut Cx) -> El {
    let (places, theme, measures) = (Places::shared(), cx.theme(), cx.measures());
    // A place is made when it is first gone to, and shown once it was laid out.
    let (made, ready) = (cx.state(|| BTreeSet::from([Place::Home as usize])), cx.state(|| BTreeSet::from([Place::Home as usize])));
    // The one that was in front until now. It stays while a new one is made.
    let last = cx.state(|| Place::Home);
    let current = places.current();
    let front = if ready.get().contains(&(current as usize)) { current } else { last.get() };
    let there = made.get();
    let all = Place::ALL.iter().filter(|place| there.contains(&(**place as usize))).map(|place| PlaceView { place: *place, is_current: *place == front }.el().id(*place as usize)).collect();
    let has_tint = places.has_tint();
    let pages = zstack(els![
        color(theme.background),
        zstack(all).fill_all(Align::TOP_LEADING).pad_top(Measures::TOP_BAR),
        opening_sheet(),
    ]).align(Align::TOP_LEADING);
    zstack(els![
        pages,
        PlacesTopBar.el(),
    ]).align(Align::TOP_LEADING)
        .on_change(front, move |_, front| last.set(*front))
        .task_id(current as usize, move || async move {
            // A new page takes a moment to lay out. The mark in the bar moves before that, and the page comes in softly after it.
            let place = current as usize;
            if ready.peek().contains(&place) { return }
            millis(16).await;
            made.update(|made| { made.insert(place); });
            millis(16).await;
            ready.update(|ready| { ready.insert(place); });
        })
        .on_change(measures.window, |_, _| { Places::shared().forget_origins(); Glances::shared().close() })
        .on_change_initial(measures.has_top_bar(), |_, has| Places::shared().lay_out(*has))
        .on_change(has_tint, |_, has_tint| {
            if *has_tint { return }
            let look = Look::shared();
            look.tint.set(None);
            look.is_past_glow.set(false);
            look.is_over_artwork.set(false);
        })
}

#[derive(PartialEq)]
struct PlaceView { place: Place, is_current: bool }

impl View for PlaceView {
    fn body(&self, _: &mut Cx) -> El {
        let (place, is_current) = (self.place, self.is_current);
        let stack = match place { Place::Addons | Place::Settings => settings_stack(place), _ => title_stack(place) };
        stack.env(&TOP_CALLS, Places::shared().top_calls(place))
            .opacity(if is_current { 1.0 } else { 0.0 })
            // It comes in softly over the one before, which goes once nothing of it can be seen.
            .animation(if is_current { Motion::FADE } else { Animation::linear(0.01).delay(0.18) }, is_current)
            .z_index(if is_current { 1.0 } else { 0.0 })
            .allows_hit_testing(is_current)
            .accessibility_hidden(!is_current)
            // Keyboard shortcuts would work there otherwise.
            .disabled(!is_current)
    }
    fn same(&self, other: &Self) -> bool { self == other }
}
