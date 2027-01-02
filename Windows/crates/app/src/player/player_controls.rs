//! Everything over the film while the controls show. The shade behind it is the picture's own, see `FilmShade`.

use pplay_logic::player::controls::{PanelShape, PlayerLayout, PlayerPanel};

use crate::player::{Dock, FilmStrip, MiddleButtons, PlayerState, TopBar};
use crate::prelude::*;

pub struct PlayerControls { pub state: Rc<PlayerState>, pub layout: PlayerLayout, pub shows_middle: bool }

impl PlayerControls {
    /// A card stands between the bars where there is room for that. A sheet has the film above it, which moves up to where the bar at the top is.
    fn is_behind_panel(&self, panel: Option<PlayerPanel>) -> bool {
        let layout = &self.layout;
        panel.is_some_and(|panel| !panel.is_bar() && panel != PlayerPanel::Tracks) && !(layout.panel() == PanelShape::Card && layout.card_leaves_bars())
            || panel == Some(PlayerPanel::Sleep) && !layout.is_big()
    }
    /// A small window has no room above the dock for the high bars, and its ends would stick out beside or below them. It would show through a panel.
    fn is_dock_covered(&self, panel: Option<PlayerPanel>) -> bool {
        use PlayerPanel::*;
        panel == Some(Tracks) || self.is_behind_panel(panel) || !self.layout.is_big() && matches!(panel, Some(Moment | Colours | Glow | Timing | Trial))
    }
    /// Where the sheet with the tracks leaves little, two ways to close would be too many.
    fn is_top_covered(&self, panel: Option<PlayerPanel>) -> bool { panel == Some(PlayerPanel::Tracks) && !self.layout.tracks_leave_subtitles() || self.is_behind_panel(panel) }
    /// In a low window these bars reach up to where the big buttons usually are. In a large one the subtitles above them do.
    fn is_middle_raised(&self, panel: Option<PlayerPanel>) -> bool { matches!(panel, Some(PlayerPanel::Moment | PlayerPanel::Colours)) && !self.layout.is_compact() }
}

impl View for PlayerControls {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, layout, motion) = (&self.state, self.layout, Motion::quick(cx.reduces_motion()));
        let (panel, is_dragging, closes) = (state.panel.get(), state.is_dragging(), state.clone());
        let hides_top = self.is_top_covered(panel) || is_dragging;
        let hides_dock = self.is_dock_covered(panel);
        zstack(els![
            self.shows_middle.then(|| MiddleButtons { state: state.clone(), layout }.el()
                .position(layout.size.w / 2.0, if self.is_middle_raised(panel) { layout.size.h * 0.28 } else { layout.middle() })
                // A part that repeats is played while its bar is open, so there these come before the click that closes it.
                .z_index(if panel == Some(PlayerPanel::Moment) { 1.0 } else { 0.0 })),
            FilmStrip { previews: state.companion.previews.clone(), model: state.model.clone(), layout }.el(),
            // Everything that isn't in a panel or a bar. A click closes the panel. The film stays as bright as it is, because most panels change something in it.
            // Below the bars, so that one click on their buttons goes from one panel to the next.
            panel.is_some().then(|| color(Color::CLEAR).content_shape(Shape::RECT).button(move || { closes.panel.set(None); closes.touch() }).accessibility_label(tr!("Close")).transition(Transition::Opacity)),
            TopBar { state: state.clone(), layout }.el().animation_of(Motion::FADE, move |el| el.opacity(if hides_top { 0.0 } else { 1.0 }))
                .allows_hit_testing(!hides_top).accessibility_hidden(hides_top).fill_height(Align::TOP),
            Dock { state: state.clone(), layout, buttons: state.row(&layout) }.el().animation_of(Motion::FADE, move |el| el.opacity(if hides_dock { 0.0 } else { 1.0 }))
                .allows_hit_testing(!hides_dock).accessibility_hidden(hides_dock).fill_height(Align::BOTTOM),
        ]).animation(motion, panel)
            // Only the film, its pictures and the timeline are left while a hand looks for a place.
            .animation(motion, is_dragging)
            // Larger letters would cover the film, and the panels grow freely.
            .text_up_to(TextSize::XXX_LARGE)
    }
}
