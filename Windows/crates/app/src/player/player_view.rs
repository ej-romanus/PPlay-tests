//! The player: the film, and everything over it.

use std::cell::Cell;

use pplay_logic::player::controls::{PlayerLayout, PlayerPanel};
use pplay_logic::player::touch::{FilmKey, KeyCap, Volume};
use pplay_logic::player::{FilmShade, FilmView, Over, Phase};
use pplay_logic::shell::{Play, Showing};
use pplay_player::FilmSeat;
use pplay_window::Cursor;

use crate::player::*;
use crate::prelude::*;

pub struct PlayerView { play: Rc<Play>, from: Option<Rc<Showing>> }

impl PlayerView {
    /// - `from`: where the film came from. `None` for a film of the viewer's own.
    pub fn new(play: Rc<Play>, from: Option<Rc<Showing>>) -> PlayerView { PlayerView { play, from } }
}

impl View for PlayerView {
    fn body(&self, cx: &mut Cx) -> El {
        let state = (*cx.keep(|| PlayerState::new(self.play.clone(), self.from.clone()))).clone();
        let (model, companion, fingers) = (&state.model, &state.companion, &state.fingers);
        let (pointed, scroll, width) = (cx.keep(Pointed::default), cx.keep(|| ScrollWatch::new(&state.fingers)), cx.keep(|| Cell::new(0.0)));
        let is_still = cx.reduces_motion();
        let (has_shown, through_black, is_leaving) = (state.has_shown.get(), state.comes_through_black(), companion.is_leaving.get());
        let (phase, is_aside) = (model.phase.get(), state.is_elsewhere());
        let about = state.film();
        let close = { let state = state.clone(); Rc::new(move || state.close()) as Act };
        let fading = state.fading();

        let over = if let Phase::Failed(reason) = &phase {
            els![FilmFailure { model: model.clone(), about: about.clone(), reason: reason.clone(), has_shown, on_other_source: state.other_source(), on_close: close.clone() }.el().id("failed")]
        } else {
            let controls = has_shown.then(|| {
                let (state, width) = (state.clone(), width.clone());
                player_space(move |layout, _| { width.set(layout.size.w); OverFilm { state: state.clone(), layout: state.measured(layout) }.el() })
                    .opacity(if fingers.is_carried.get() || is_leaving { 0.0 } else { 1.0 }).allows_hit_testing(!is_leaving).accessibility_hidden(is_leaving).animation(fading, is_leaving).id("over")
            });
            // One can come while the film still opens. It would lie on the place that a hand moves to, and on a panel.
            let notice = model.notice.get().filter(|_| !state.is_dragging() && !fingers.is_carried.get() && state.panel.get().is_none()).map(|words| {
                let (button, undo) = (model.notice_button.get(), model.can_undo_notice().then(|| { let model = model.clone(); Rc::new(move || model.undo()) as Act }));
                player_space(move |layout, _| FilmNote { words: words.clone(), layout, button: button.clone(), undo: undo.clone() }.el()).transition(Transition::Opacity).id("notice")
            });
            els![
                controls,
                (has_shown && is_leaving).then(|| NextOnItsWay { on_close: close.clone() }.el().id("next")),
                (!has_shown && !through_black).then(|| {
                    let before = state.showing.as_ref().and_then(|showing| showing.change.get()).and_then(|change| change.opening());
                    FilmOpening { model: model.clone(), about: about.clone(), is_quiet: state.is_ready.get(), before, on_other_source: state.other_source(), on_close: close.clone() }.el()
                        .transition(Transition::Opacity).id("opening")
                }),
                notice,
            ]
        };

        let (clicks, touches, pinches) = (state.clone(), companion.clone(), fingers.clone());
        let click = cx.keep(move || Rc::new(move || { clicks.model.toggle_play(); clicks.touch() }) as Act);
        let twice = cx.keep(|| Rc::new(|| MainWindow::shared().toggle_full_screen()) as Act);
        let (sees_controls, hides_pointer) = (state.sees_controls(), !state.shows_controls.get() && !is_aside && phase == Phase::Ready && has_shown);
        let all = zstack(els![
            color(Tone::BLACK).accessibility_hidden(true),
            FilmPicture { state: state.clone() }.el(),
            // Two films don't meet, and the next one's picture comes up through this.
            color(Tone::BLACK).opacity(if is_leaving || through_black && !has_shown { 1.0 } else { 0.0 }).animation(fading, is_leaving).allows_hit_testing(false).accessibility_hidden(true),
            ClickArea { on_click: (*click).clone(), on_double_click: (*twice).clone() }.el().on_pinch(move |scale| pinches.set_fills(scale > 1.0)).accessibility_hidden(true),
            (sees_controls && has_shown && !matches!(phase, Phase::Failed(_))).then(|| film_title_bar().transition(Transition::Opacity)),
            group(over),
            SleepScreen { is_dark: companion.sleep.is_asleep.get(), on_touch: Rc::new(move || touches.touched()) }.el(),
        ]);

        let (follows, keys, scrolls) = (state.clone(), state.clone(), state.clone());
        let all = all.opacity(if is_aside { 0.0 } else { 1.0 }).disabled(is_aside).allows_hit_testing(!is_aside).accessibility_hidden(is_aside)
            .when(hides_pointer, |el| el.cursor(Cursor::Hidden))
            // It moves with every picture, and each time would draw the screen again.
            .on_hover_at(move |place| if pointed.moved(place) && (!follows.shows_controls.peek() || !follows.was_touched_lately()) { follows.wakes() })
            .on_wheel(move |x, y, phase| {
                // Nothing over the film scrolls by itself.
                let is_free = scrolls.panel.peek().is_none() && !pplay_base::untracked(|| scrolls.has_sheet() || scrolls.is_elsewhere()) && scrolls.model.phase.peek() == Phase::Ready;
                if is_free { scroll.scrolled(&scrolls, x, y, phase, width.get()) } else { scroll.ends(false) }
                is_free
            })
            .focusable().focused(state.has_keys.bind()).on_key(move |press| pressed(&keys, press));
        effects(all, &state, is_still)
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.play, &other.play) }
}

/// What the Playback menu has on a Mac comes first: a menu's key is the menu's.
fn pressed(state: &Rc<PlayerState>, press: &KeyPress) -> bool {
    if state.is_writing.peek() || press.is_up { return false }
    let (model, mods, shakes) = (&state.model, press.mods, !press.repeats);
    if mods.ctrl && mods.alt {
        match press.key {
            Key::Char('p') => if shakes { model.toggle_small_window() },
            Key::Char('f') => if shakes { state.press(FilmKey::Fill) },
            _ => return false,
        }
        return true;
    }
    if mods.ctrl { if press.key == Key::Char('0') { MainWindow::shared().fit(model.shape.peek()); return true } return false }
    if mods.alt || mods.win { return false }
    match press.key {
        Key::Space | Key::PlayPause => { if shakes { model.toggle_play(); state.wakes() } return true }
        Key::Char('m') => { if shakes { Volume::toggle_mute(model); state.wakes() } return true }
        Key::Char('f') | Key::F(11) => { if shakes { MainWindow::shared().toggle_full_screen() } return true }
        _ => {}
    }
    let Some(cap) = cap_of(press.key.clone()) else { return false };
    if let Some(tenth) = FilmKey::tenth(cap) { if shakes { state.jump(tenth) } return true }
    let Some(key) = FilmKey::of(cap) else { return true };
    if shakes || key.repeats() { state.press(key) }
    true
}

/// Tab goes from button to button, and some keys are Windows'.
fn cap_of(key: Key) -> Option<KeyCap> {
    Some(match key {
        Key::Char(letter) => KeyCap::Letter(letter), Key::Space => KeyCap::Space, Key::Left => KeyCap::Left, Key::Right => KeyCap::Right, Key::Up => KeyCap::Up, Key::Down => KeyCap::Down,
        Key::PageUp => KeyCap::PageUp, Key::PageDown => KeyCap::PageDown, Key::Enter => KeyCap::Return, Key::Escape | Key::BrowserBack => KeyCap::Escape,
        _ => return None,
    })
}

/// What happens when something changes.
fn effects(el: El, state: &Rc<PlayerState>, is_still: bool) -> El {
    let (model, companion, fingers) = (&state.model, &state.companion, &state.fingers);
    /// Gives each of them the page's state.
    macro_rules! on { (|$state:ident, $new:pat_param| $act:expr) => {{ let $state = state.clone(); move |_, $new| $act }} }
    let (opens, closes, wakes) = (state.clone(), state.clone(), state.clone());
    let is_busy = state.is_dragging() || fingers.is_carried.get() || state.panel.get().is_some() || state.has_sheet();
    let offers = state.showing.as_ref().map(|showing| showing.offers()).unwrap_or_default();
    let (adds, link) = (state.clone(), state.link.clone());
    el.on_appear(move || {
        opens.opens();
        // The controls stay while a menu is open, and count again from then on.
        let wakes = wakes.clone();
        when_menus_close(Some(Rc::new(move || if !pplay_base::untracked(|| wakes.is_elsewhere()) { wakes.wakes() })));
    }).on_disappear(move || { when_menus_close(None); closes.closes() })
        .on_change(state.can_hide(), on!(|state, _| state.moves()))
        .on_change(state.may_rest(), on!(|state, _| state.rests_later()))
        .on_change_initial(is_busy, on!(|state, is_busy| state.companion.is_busy.set(*is_busy)))
        .on_change(state.dragging.get(), on!(|state, dragging| state.drags(*dragging)))
        .on_change(state.chooses_source.get(), on!(|state, lists| if let Some(showing) = &state.showing { showing.set_lists_sources(*lists) }))
        .on_change(fingers.is_locked.get(), on!(|state, is_locked| if let Some(showing) = &state.showing { showing.is_locked.set(*is_locked) }))
        // Whatever makes the film play on, it is the film that is there again.
        .on_change(model.paused.get(), on!(|state, _| state.pauses_or_plays()))
        // It has buttons that someone has to be able to press.
        .on_change(companion.is_asking(), on!(|state, is_asking| if *is_asking { state.fingers.unlock() }))
        .on_change_initial(model.showing.get(), on!(|state, _| state.is_seen()))
        .on_change_initial(offers, on!(|state, offers| state.model.offer(offers.clone())))
        .on_change_initial((state.film(), state.has_next()), on!(|state, _| state.model.set_lock_screen(pplay_base::untracked(|| state.lock_screen()))))
        .on_change_initial(Core::shared().is_offline.get(), on!(|state, is_offline| state.model.set_offline(*is_offline)))
        .on_change(model.trouble.get(), on!(|state, _| state.is_in_trouble()))
        .on_change(model.subtitles.with(Vec::len), on!(|state, _| state.companion.help.look()))
        .on_change(model.choices.with(|choices| choices.volume == 0.0), on!(|state, is_off| state.companion.help.sound_is(*is_off)))
        .on_change(model.phase.get(), on!(|state, _| state.changes_phase()))
        .on_change(state.manner(), on!(|state, _| state.keeps_manner()))
        .dialog(state.asks_for_link.bind(), move || {
            let (adds, text, clears) = (adds.clone(), link.clone(), link.clone());
            Dialog::new(tr!("Subtitles from a link")).field(link.bind(), "https://")
                .button(tr!("Add"), ButtonRole::Usual, move || { adds.add_link(&text.peek()); text.set(String::new()) })
                .button(tr!("Cancel"), ButtonRole::Cancel, move || clears.set(String::new()))
        })
        .dialog(state.import_failed.bind(), || Dialog::new(tr!("That subtitle file couldn’t be opened.")).button(tr!("OK"), ButtonRole::Cancel, || {}))
        .animation(Motion::quick(is_still), state.is_resting.get())
}

/// The film's own place in the window, with the shade between it and the controls.
struct FilmPicture { state: Rc<PlayerState> }

impl View for FilmPicture {
    fn body(&self, _: &mut Cx) -> El {
        let (state, model) = (&self.state, &self.state.model);
        let view = if state.is_elsewhere() { None } else { model.picture.get() };
        let sits = |is_in: bool, view: Option<FilmView>| if let Some(seat) = view.as_ref().and_then(FilmSeat::of) { seat.sit(is_in) };
        let leaves = model.clone();
        zstack(els![view.is_some().then(film), Shade { state: state.clone() }.el()]).offset(0.0, -state.film_is_up.get()).allows_hit_testing(false).accessibility_hidden(true)
            .on_change_initial(view.map(SameView), move |before, now| {
                if let Some(before) = before.clone().filter(|_| now.is_none()) { sits(false, Some(before.0)) }
                sits(true, now.clone().map(|now| now.0));
            })
            .on_disappear(move || if let Some(seat) = leaves.picture.peek().as_ref().and_then(FilmSeat::of) { seat.sit(false) })
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.state, &other.state) }
}

#[derive(Clone)]
struct SameView(FilmView);
impl PartialEq for SameView { fn eq(&self, other: &SameView) -> bool { Rc::ptr_eq(&self.0.0, &other.0.0) } }

/// What darkens the film behind the controls.
struct Shade { state: Rc<PlayerState> }

impl Shade {
    /// The sheet with the tracks brings its own, and the film shows through it. Whoever moves the subtitles sees the film as it is.
    fn now(&self, theme: &Theme) -> Option<FilmShade> {
        let (state, model, panel) = (&self.state, &self.state.model, self.state.panel.get());
        if !state.has_shown.get() || !state.sees_controls() || state.fingers.is_carried.get() || matches!(panel, Some(PlayerPanel::Tracks | PlayerPanel::MoveSubtitles)) { return None }
        if matches!(model.phase.get(), Phase::Failed(_)) { return None }
        let (turns, shape) = (model.turns.get(), model.shape.get());
        let shade = FilmShade { stops: theme.scrim.clone(), turns, shape: if turns % 2 == 0 { shape } else { 1.0 / shape.max(0.01) }, fills: model.choices.with(|choices| choices.fills) };
        // Nobody can judge a picture through a shade, and most panels change something in it.
        Some(if panel.is_some() { shade.at_ends() } else { shade })
    }
}

impl View for Shade {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, fades) = (cx.theme(), self.state.shade_fade());
        let shade = self.now(&theme);
        let is_there = shade.is_some();
        // The last one stays while it goes.
        let last = cx.keep(|| std::cell::RefCell::new(None::<FilmShade>));
        if let Some(shade) = shade { last.replace(Some(shade)); }
        let shade = last.borrow().clone();
        geometry(move |area, _| {
            let Some(shade) = &shade else { return empty() };
            let place = shade.place(area.size.rect());
            let stops = shade.stops.iter().map(|stop| pplay_draw::Stop { color: stop.tone.into(), at: stop.at as f32 }).collect();
            fill(Fill::Linear { stops, from: Unit { x: place.start.x, y: place.start.y }, to: Unit { x: place.end.x, y: place.end.y } })
                .frame(place.frame.w, place.frame.h).position(place.frame.x + place.frame.w / 2.0, place.frame.y + place.frame.h / 2.0)
        }).opacity(if is_there { 1.0 } else { 0.0 }).animation(Animation::ease_out(fades), is_there)
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.state, &other.state) }
}

/// What lies over the film once it is there.
struct OverFilm { state: Rc<PlayerState>, layout: PlayerLayout }

impl View for OverFilm {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, layout, is_still) = (&self.state, self.layout, cx.reduces_motion());
        let (model, companion, fingers) = (&state.model, &state.companion, &state.fingers);
        let (panel, shows_controls, shows_middle) = (state.panel.get(), state.sees_controls(), state.shows_middle(&layout));
        let (is_locked, shows_after) = (fingers.is_locked.get(), state.shows_after.get());
        let waits = model.buffering.get() || !model.showing.get() && !model.chooses_video.get();
        let at_place = if state.is_resting.get() {
            let (details, video) = state.showing.as_ref().map(|showing| (showing.details.get(), showing.title.with(|title| title.as_ref().and_then(|title| title.video.clone())))).unwrap_or_default();
            els![RestingFilm { about: state.film(), details, video, layout }.el().transition(Transition::Opacity).id("resting")]
        } else if !state.is_dragging() && panel.is_none() && companion.previews.landing().is_none() && !companion.is_leaving.get() {
            let card = companion.up_next.card.get();
            let offers = !card.is_some_and(|card| card.is_large()) && !is_locked && !shows_after;
            els![
                (offers && card.is_none()).then(|| SkipButton { state: state.clone(), layout, shows_controls }.el().id("skip")),
                offers.then(|| WaysBack { state: state.clone(), layout, shows_controls }.el().id("back")),
                self.at_end(shows_after, is_locked, shows_controls),
            ]
        } else { els![] };
        let up = if panel.is_some_and(|panel| panel.lifts(&layout)) { layout.film_goes_up() } else { 0.0 };
        let (covers, lifts, tells, changes) = (model.clone(), state.clone(), model.clone(), state.clone());
        zstack(els![
            waits.then(|| FilmWaiting { model: model.clone(), layout, shows_middle }.el()),
            WhileTag { companion: companion.clone(), fingers: fingers.clone(), layout, shows_controls }.el(),
            TouchNotes { fingers: fingers.clone(), model: model.clone(), previews: companion.previews.clone(), layout, shows_controls, shows_middle }.el(),
            LoopKeeper { fingers: fingers.clone(), model: model.clone() }.el(),
            AfterFilmFinder { state: state.clone() }.el(),
            panel.is_none().then(|| SplitLine { state: state.clone(), layout }.el()),
            (shows_controls && panel != Some(PlayerPanel::MoveSubtitles)).then(|| PlayerControls { state: state.clone(), layout, shows_middle }.el().transition(Transition::Opacity)),
            group(at_place),
            is_locked.then(|| LockedScreen { state: state.clone(), layout }.el()),
            SHOWS_STATISTICS.get().then(|| StatisticsCard { model: model.clone(), layout }.el()),
            PlayerPanels { state: state.clone(), layout }.el(),
        ])
            .on_change_initial(state.covered(&layout), move |_, part| covers.set_covered(*part))
            // From the start too: these controls are made anew after a film that failed, and by then the panel is gone.
            .on_change_initial(up, move |_, up| if lifts.film_is_up.peek() != *up { with_animation(Motion::quick(is_still), || lifts.film_is_up.set(*up)) })
            .on_change(panel.is_some_and(|panel| panel.covers_subtitles(&layout)), move |_, covers| tells.cover_subtitles(*covers))
            .on_change_initial(panel, move |_, _| changes.changes_panel())
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.state, &other.state) && self.layout == other.layout }
}

impl OverFilm {
    fn at_end(&self, shows_after: bool, is_locked: bool, shows_controls: bool) -> Option<El> {
        let (state, layout, ending) = (&self.state, self.layout, self.state.ending());
        Some(match ending {
            Over::Next => EndPage { state: state.clone(), layout }.el().transition(Transition::Opacity).id("end"),
            Over::Nothing if !shows_after => UpNextCard { state: state.clone(), layout, shows_controls }.el().allows_hit_testing(!is_locked).id("card"),
            _ => AfterPage { state: state.clone(), layout, is_over: ending == Over::After }.el().transition(Transition::Opacity).id("after"),
        })
    }
}
