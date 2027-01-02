//! A low panel above the lower edge, for what has to be seen in the film while it changes.

use pplay_logic::player::controls::PlayerLayout;

use crate::player::PlayerState;
use crate::prelude::*;

pub struct PanelBar { name: Rc<str>, state: Rc<PlayerState>, layout: PlayerLayout, widest: f64, /// Close above the dock, because it is high itself.
    is_low: bool }

impl PanelBar {
    pub fn new(name: impl Into<Rc<str>>, state: &Rc<PlayerState>, layout: PlayerLayout) -> PanelBar {
        PanelBar { name: name.into(), state: state.clone(), layout, widest: 674.0, is_low: false }
    }
    pub fn widest(self, widest: f64) -> PanelBar { PanelBar { widest, ..self } }
    pub fn low(self) -> PanelBar { PanelBar { is_low: true, ..self } }

    /// Its name, and the way out.
    pub fn head(&self) -> El { hstack(12.0, els![text(self.name.clone()).lettering(18.0, Bold).says(Says { role: Some(Role::Heading), ..Says::default() }), spacer(0.0), bar_close(&self.state)]) }

    #[track_caller]
    pub fn el(self, content: Vec<El>) -> El {
        let below = if self.is_low && self.layout.is_big() { self.layout.dock_top() + 14.0 } else { self.layout.bar_gap() };
        vstack(8.0, content).align(H::Leading).insets(Insets::new(12.0, 16.0, 12.0, 12.0)).over_film_box(self.name).max_width(self.widest)
            .pad_x(self.layout.side()).pad_bottom(below).fill_all(Align::BOTTOM).text_up_to(TextSize::XXX_LARGE)
    }
}

/// The box of a bar over the film.
pub trait FilmBox { fn over_film_box(self, name: Rc<str>) -> El; }

impl FilmBox for El {
    #[track_caller]
    fn over_film_box(self, name: Rc<str>) -> El {
        part(move |cx| {
            let (theme, shape) = (cx.theme(), Shape::rounded(cx.theme().panel_corner));
            self.clone().fg(theme.text).back(theme.sheet, shape.clone()).overlay(shape.clone().border(theme.line, 1.0).allows_hit_testing(false)).content_shape(shape).on_tap(|| {})
        }).says(Says { label: Some(name), ..Says::default() })
    }
}

#[track_caller]
pub fn bar_close(state: &Rc<PlayerState>) -> El { let state = state.clone(); icon_button(tr!("Close"), Icon::Close, 23.0, move || state.close_panel()) }

/// A switch in a panel, without the room that a card leaves around its lines.
/// - `note`: below it, in small letters.
/// - `show`: an icon, among lines that have one.
#[track_caller]
pub fn panel_switch(words: impl Into<Rc<str>>, show: Option<Icon>, note: impl Into<Rc<str>>, is_on: bool, set: impl Fn(bool) + 'static) -> El {
    let (words, note): (Rc<str>, Rc<str>) = (words.into(), note.into());
    let label = hstack(12.0, els![show.map(|show| icon(show, 22.0)), if note.is_empty() { text(words) } else { line_words(words, note) }]);
    switch_line_in(Bind::new(move || is_on, set), 0.0, 44.0, label)
}

/// Shows the film as it was made for as long as a hand holds it.
pub struct CompareButton { pub state: Rc<PlayerState> }

impl View for CompareButton {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_held, state) = (cx.theme(), cx.state(|| false), self.state.clone());
        let show = Rc::new(move |on: bool| { is_held.set(on); state.model.show_original(on); state.touch() });
        let (now, presses, leaves, says) = (is_held.get(), show.clone(), show.clone(), show);
        text(if now { tr!("As it was made") } else { tr!("Hold to compare") }).lettering(15.0, Bold).line_limit(1).fg(if now { theme.on_accent } else { theme.text })
            .pad_x(16.0).min_height(40.0).back(if now { theme.accent } else { theme.surface }, Shape::rounded(theme.corner.min(20.0))).content_shape(Shape::RECT)
            .on_hold_pressing(3600.0, 200.0, || {}, move |is| if is != is_held.peek() { presses(is) })
            .on_disappear(move || if is_held.peek() { leaves(false) })
            .says(Says { role: Some(Role::Button), actions: vec![(tr!("Hold to compare").into(), Rc::new(move || says(!is_held.peek())) as Act)].into(), is_whole: true, ..Says::default() })
    }
}
