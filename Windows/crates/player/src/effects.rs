//! What is drawn of a film and how: shaders, colours and light, while it plays. The rules are in `pplay_logic`'s `look`, and the painter does the work.
//! Ported from `App/Player/Look/FilmEffects.swift`. Here the painter draws every film, so nothing is ever laid over it or taken off again.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use pplay_base::{TaskSlot, blocking, channel, exec};
use pplay_draw::geom::{Size, size};
use pplay_logic::player::look::{
    DrawingFault, FilmEffects, FilmRoom, HDRLift, KnownTitle, PictureColours, PictureLook, PictureSettings, PictureState, Shaders, Surroundings, Wish, state_of,
};
use pplay_logic::player::tracks::TrackWishes;
use pplay_logic::player::{Film, PlayerEvent, PlayerLog};
use pplay_painter::{Colours, Detail, Effect, Lift, Look, Recipe, Room, Steps, files, is_net};

use crate::easel::{Easel, Painted};

/// The film that is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Open { pub film: Film, pub fps: f64, pub megabits: f64 }

type Tell = Rc<dyn Fn(PlayerEvent)>;

pub(crate) struct Effects {
    me: Weak<Effects>, easel: Rc<dyn Easel>, tell: Tell,
    open: Cell<Option<Open>>, look: RefCell<PictureLook>, wishes: RefCell<Option<Rc<TrackWishes>>>,
    /// Where the film is on the screen, in points, and how many pixels there are to one.
    size: Cell<Size>, scale: Cell<f64>,
    shown: RefCell<Option<Wish>>, given: RefCell<Option<Look>>, state: RefCell<PictureState>, painted: RefCell<Painted>,
    told: RefCell<Vec<String>>,
    /// The film as it was made, for as long as somebody compares.
    compares: Cell<bool>,
    plays: Cell<bool>,
    plan: TaskSlot, watch: TaskSlot, finding: TaskSlot,
}

impl Effects {
    pub fn new(easel: Rc<dyn Easel>, tell: Tell) -> Rc<Effects> {
        Rc::new_cyclic(|me| Effects {
            me: me.clone(), easel, tell, open: Cell::new(None), look: RefCell::default(), wishes: RefCell::default(), size: Cell::new(size(0.0, 0.0)), scale: Cell::new(1.0),
            shown: RefCell::default(), given: RefCell::default(), state: RefCell::default(), painted: RefCell::default(), told: RefCell::default(), compares: Cell::new(false),
            plays: Cell::new(false), plan: TaskSlot::new(), watch: TaskSlot::new(), finding: TaskSlot::new(),
        })
    }

    /// Another film is open, or the same once more.
    pub fn begin(&self, open: Open) {
        if self.open.replace(Some(open)) != Some(open) { self.told.borrow_mut().clear() }
        self.shown.replace(None);
        self.refresh();
    }
    pub fn stop(&self) {
        for slot in [&self.plan, &self.watch, &self.finding] { slot.cancel() }
        self.open.set(None);
        self.shown.replace(None);
        self.state.replace(PictureState::Plain);
    }
    pub fn set_wishes(&self, wishes: &Rc<TrackWishes>) { self.wishes.replace(Some(wishes.clone())); }
    pub fn set(&self, look: &PictureLook) {
        self.look.replace(look.clone());
        self.told.borrow_mut().retain(|one| one != "too much");
        self.refresh();
    }
    pub fn compare(&self, on: bool) { if self.compares.replace(on) != on { self.give() } }
    pub fn set_plays(&self, on: bool) { self.plays.set(on) }

    /// The film has another place on the screen. What is drawn follows a moment later.
    pub fn placed(&self, size: Size, scale: f64) {
        if (self.size.replace(size), self.scale.replace(scale)) == (size, scale) || self.open.get().is_none() { return }
        let (me, is_first) = (self.me.clone(), self.shown.borrow().is_none());
        self.plan.start(async move {
            if !is_first { exec::millis(500).await }
            if let Some(me) = me.upgrade() { me.refresh() }
        });
    }

    // What is wanted

    fn with_rules<T>(&self, what: impl FnOnce(&FilmEffects) -> T) -> Option<T> {
        let open = self.open.get()?;
        let (look, wish) = (self.look.borrow(), self.wishes.borrow().as_ref().map(|wishes| wishes.now()).unwrap_or_default());
        let rules = FilmEffects {
            known: KnownTitle { is_anime: wish.is_anime, is_drawn: wish.is_drawn, imdb: wish.imdb.as_deref() }, scale: self.scale.get(),
            ..FilmEffects::new(open.film, open.fps, open.megabits, &look)
        };
        Some(what(&rules))
    }

    /// Settings, the power or the screen can have changed too.
    pub fn refresh(&self) {
        let size = self.size.get();
        if size.w <= 1.0 || size.h <= 1.0 { return }
        let Some((next, unused)) = self.with_rules(|rules| (rules.wish(size), rules.unused())) else { return };
        let is_same = self.shown.borrow().as_ref() == Some(&next);
        let Some(film) = self.open.get().map(|open| open.film) else { return };
        let first = next.first_state(film);
        self.shown.replace(Some(next));
        self.give();
        if is_same { return }
        self.finding.cancel();
        self.report(first);
        for (_, words) in unused { self.notice(words.clone(), words) }
        self.look_after();
    }

    /// Hands it to the painter, if it is another one than before.
    fn give(&self) {
        let size = self.size.get();
        let look = self.shown.borrow().as_ref().and_then(|wish| self.with_rules(|rules| look_of(wish, rules, size)));
        let Some(mut look) = look else { return };
        if self.compares.get() { look = Look { adds_layer: look.adds_layer, cuts_bars: look.cuts_bars, room: Room::Bright, ..Look::default() } }
        if self.given.borrow().as_ref() == Some(&look) { return }
        self.given.replace(Some(look.clone()));
        self.easel.look(look);
    }

    // What came of it

    /// Soon and often until the painter has settled, and then now and then, because a card can get too much later.
    fn look_after(&self) {
        let me = self.me.clone();
        self.watch.start(async move {
            let (mut wait, mut asks) = (Duration::from_millis(250), 0);
            loop {
                exec::sleep(wait).await;
                let Some(one) = me.upgrade() else { return };
                // A film that stands still is drawn no more, so nothing changes.
                if wait.as_secs() > 0 && !one.plays.get() { continue }
                let (tell, mut answer) = channel();
                one.easel.ask(Box::new(move |painted| tell.send(painted)));
                drop(one);
                let painted = exec::within(Duration::from_secs(2), answer.next()).await.flatten();
                let (Some(one), Some(painted)) = (me.upgrade(), painted) else { continue };
                // The first answer can still be about what was drawn before.
                asks += 1;
                if one.saw(painted, asks) { wait = Duration::from_secs(2) }
            }
        });
    }
    /// Whether it has settled.
    fn saw(&self, painted: Painted, asks: u32) -> bool {
        let is_known = *self.painted.borrow() == painted;
        self.painted.replace(painted.clone());
        let Some(shown) = self.shown.borrow().clone() else { return true };
        if self.compares.get() || asks < 2 || painted.is_preparing && painted.problem.is_none() { return false }
        if is_known && asks > 2 { return true }
        let names = painted.set.and_then(|set| shown.sizes.get(set)).cloned().unwrap_or_default();
        let film = self.open.get().map(|open| open.film);
        let next = if shown.is_lying || shown.is_empty() { return true }
            else if painted.problem.is_some() && !shown.names().is_empty() { return self.failed(DrawingFault::Broken, &shown) }
            else if names.is_empty() && !shown.names().is_empty() && painted.is_eased { return self.failed(DrawingFault::TooSlow, &shown) }
            else if shown.effect.is_some() { PictureState::Working(vec![shown.words(&names, self.lifted(&shown))]) }
            else if names.is_empty() && shown.names().is_empty() { PictureState::Plain }
            else { state_of(&names, &shown, false) };
        if film.is_some() { self.report(next) }
        true
    }
    fn failed(&self, fault: DrawingFault, shown: &Wish) -> bool {
        let words = fault.after(shown, true, 3);
        if let Some(problem) = &self.painted.borrow().problem { PlayerLog::note(&format!("The film shows without its shaders: {problem}")) }
        if let Some(state) = words.state { self.report(state) }
        if let Some(notice) = words.notice { self.notice(if words.is_told_once { "too much".into() } else { notice.clone() }, notice) }
        if fault == DrawingFault::Broken { self.find_broken(shown.names()) }
        true
    }
    /// Which of them it is, for the panel.
    fn find_broken(&self, names: &[String]) {
        let (me, paths) = (self.me.clone(), names.iter().filter(|name| Shaders::is_shader(name) && !is_net(name)).map(|name| (name.clone(), Shaders::path(name))).collect::<Vec<_>>());
        self.finding.start(async move {
            let found = blocking(move || paths.into_iter().find_map(|(name, path)| Some((name, files::problem(&std::fs::read(path).ok()?)?.why)))).await;
            if let (Some(me), Some((name, why))) = (me.upgrade(), found) { me.report(PictureState::Stopped(DrawingFault::broken_words(&name, &why))) }
        });
    }

    fn report(&self, next: PictureState) {
        let next = match &*self.shown.borrow() { Some(shown) => shown.tells(next), None => next };
        if self.state.replace(next.clone()) != next { (self.tell)(PlayerEvent::PictureState(next)) }
    }
    /// Once in a film.
    fn notice(&self, what: String, words: String) {
        if self.told.borrow().contains(&what) { return }
        self.told.borrow_mut().push(what);
        (self.tell)(PlayerEvent::Notice(words));
    }

    // For the statistics

    fn lifted(&self, wish: &Wish) -> f64 { wish.lift.peak(wish.is_drawn, wish.glow).min(Surroundings::now().most_light.max(1.0)) }
    pub fn painted(&self) -> Painted { self.painted.borrow().clone() }
    /// What is drawn, or `None` for a film that only gets its size.
    pub fn words(&self) -> Option<String> {
        let shown = self.shown.borrow();
        let wish = shown.as_ref().filter(|wish| !wish.is_empty())?;
        let names = self.painted.borrow().set.and_then(|set| wish.sizes.get(set)).cloned().unwrap_or_default();
        Some(wish.words(&names, self.lifted(wish)))
    }
    /// How the sizing goes where nothing else is done.
    pub fn sizing_words(&self) -> String {
        let painted = self.painted.borrow();
        FilmEffects::sizing_words(self.shown.borrow().as_ref().is_some_and(|wish| wish.quiets), painted.is_finer, 0.0, painted.millis)
    }
    /// PPlay's network for anime is what enlarges the film now.
    pub fn upscales_anime(&self) -> bool { self.shown.borrow().as_ref().is_some_and(|wish| wish.upscales) }
}

/// What the painter shall do for a wish.
pub(crate) fn look_of(wish: &Wish, rules: &FilmEffects, size: Size) -> Look {
    let sizes = !wish.sizes.is_empty() || rules.shrinks(size) || rules.grows_hdr(size);
    let mut sets: Vec<Vec<Effect>> = wish.sizes.iter().map(|names| names.iter().filter_map(|name| effect(name)).collect()).collect();
    // The steps that eight bits leave in skies.
    if wish.is_smooth { for set in &mut sets { if !set.iter().any(|one| matches!(one, Effect::Steps(_))) { set.insert(0, Effect::Steps(Steps::Light)) } } }
    if wish.quiets && sets.is_empty() { sets.push(vec![Effect::Quiet]) }
    Look {
        colours: colours(wish.colours),
        room: match wish.room { FilmRoom::Bright => Room::Bright, FilmRoom::Dim => Room::Dim, FilmRoom::Dark => Room::Dark },
        grain: wish.grain.strength() as f32,
        detail: match wish.effect { Some(0) => Detail::Fine, Some(1) => Detail::Strong, Some(2) => Detail::Smooth, _ => Detail::Stays },
        lift: match wish.lift {
            HDRLift::Off => Lift::Off,
            HDRLift::Release => Lift::Release(Recipe {
                gamma: wish.recipe.gamma, base: wish.recipe.base, shade: wish.recipe.shade, foot: wish.recipe.foot, white: wish.recipe.white, power: wish.recipe.power,
                tints: wish.recipe.tints.as_ref().map(|tints| tints.iter().map(|tint| *tint as i8).collect::<Arc<[i8]>>()),
            }),
            lift => Lift::Lights { peak: lift.peak(wish.is_drawn, wish.glow) as f32 },
        },
        is_drawn: wish.is_drawn,
        has_softer_highlights: false,
        adds_layer: PictureSettings::adds_second_layer(),
        makes_whole: true,
        cuts_bars: PictureSettings::cuts_bars(),
        sets,
        eases_off: !wish.keeps_size,
        finer: sizes.then(|| FilmEffects::colour_detail(rules.film, rules.fps, rules.megabits) as f32),
    }
}

/// `None` for what isn't done on Windows, such as pictures in between.
fn effect(name: &str) -> Option<Effect> {
    Some(match name {
        Shaders::LESS_NOISE => Effect::Quiet,
        "Deband light" => Effect::Steps(Steps::Light),
        "Deband" => Effect::Steps(Steps::Usual),
        "Deband strong" => Effect::Steps(Steps::Strong),
        name if is_net(name) => Effect::Net(name.to_owned()),
        name if Shaders::is_shader(name) => Effect::File(Shaders::path(name)),
        _ => return None,
    })
}
fn colours(of: PictureColours) -> Colours {
    let part = |value: i64| value as f32 / 100.0;
    Colours { brightness: part(of.brightness), contrast: part(of.contrast), saturation: part(of.saturation), gamma: part(of.gamma), hue: part(of.hue), warmth: 0.0 }
}
