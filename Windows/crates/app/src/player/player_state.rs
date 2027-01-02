//! One film in the player: what its page remembers, and what its buttons and keys do. What stands in `PlayerView` itself in the Swift app.

use std::cell::Cell;
use std::rc::Weak;
use std::time::Instant;

use pplay_base::clock;
use pplay_logic::downloads::DownloadWords;
use pplay_logic::platform::Device;
use pplay_logic::player::controls::{Covers, LayoutCard, PlayerLayout, PlayerPanel, PlayerWords, SubtitleArea};
use pplay_logic::player::next::{AfterFilm, NextCard};
use pplay_logic::player::sleep::{FilmToStop, SleepChoice};
use pplay_logic::player::skips::SkipOffer;
use pplay_logic::player::touch::{FilmKey, Fingers, TouchedFilm, Volume};
use pplay_logic::player::{
    Companion, CompanionWishes, LockScreen, Over, Phase, PlaybackSettings, PlayerButton, PlayerButtons, PlayerModel, PlayerReport, Reach, SmallWindow, Trouble,
};
use pplay_logic::shell::{Manner, Play, Showing};
use rustc_hash::FxHashSet;

use crate::prelude::*;

pub static SHOWS_STATISTICS: KeptSetting<bool> = KeptSetting::new("ShowsPlaybackInfo", false);
pub static KEPT_BUTTONS: KeptSetting<String> = KeptSetting::new(PlayerButtons::KEY, String::new());

pub struct PlayerState {
    me: Weak<PlayerState>,
    about: Option<FilmAbout>,
    /// Where the film came from. `None` for a link, which has no other sources and no next episode.
    pub showing: Option<Rc<Showing>>,
    /// The same, also for a link.
    from: Option<Rc<Showing>>,
    play: Rc<Play>,
    /// It took over from another film or episode in the player.
    pub follows: bool,
    pub model: Rc<PlayerModel>,
    pub companion: Rc<Companion>,
    pub fingers: Rc<Fingers>,
    pub after: Rc<AfterFilm>,
    pub shows_controls: Signal<bool>,
    /// They go by themselves, and more softly than under a hand.
    pub leaves_slowly: Signal<bool>,
    pub panel: Signal<Option<PlayerPanel>>,
    pub asks_for_link: Signal<bool>,
    pub import_failed: Signal<bool>,
    imports_subtitles: Signal<bool>,
    /// A picture of the film, to keep or send.
    pub picture: Signal<Option<std::path::PathBuf>>,
    /// Into a field in a panel.
    pub is_writing: Signal<bool>,
    /// What to watch next came up before the credits were over.
    pub shows_after: Signal<bool>,
    /// The list of the film's other sources.
    pub chooses_source: Signal<bool>,
    pub dragging: Signal<bool>,
    /// Where the film was when that began.
    dragged_from: Cell<Option<f64>>,
    /// There has been a picture, so the opening screen doesn't come back.
    pub has_shown: Signal<bool>,
    /// It was opened ahead, so there is a picture in a moment, and the opening screen's words would only flash.
    pub is_ready: Signal<bool>,
    /// It has been paused for a while with nobody there, so it says what it is.
    pub is_resting: Signal<bool>,
    /// Someone sent the controls away to look at the picture that stands still.
    wants_picture: Signal<bool>,
    /// More was opened to see which player has the film.
    pub asks_player: Signal<bool>,
    /// How far the film went up, above a sheet in an upright window.
    pub film_is_up: Signal<f64>,
    /// The page has the keys.
    pub has_keys: Signal<bool>,
    touched: Cell<Instant>,
    /// Changes with everything the viewer does.
    pub touches: Signal<u64>,
    /// Counts what was changed in a panel and isn't the film's own, such as what holds for every film. The panels look again then.
    pub setting_changes: Signal<u64>,
    /// What stands in the field for a link.
    pub link: Signal<String>,
    hiding: TaskSlot,
    resting: TaskSlot,
}

impl PlayerState {
    const SLOWLY: f64 = 0.4;

    pub fn new(play: Rc<Play>, from: Option<Rc<Showing>>) -> Rc<PlayerState> {
        let showing = from.clone().filter(|showing| showing.has_more());
        let wishes = from.as_ref().map_or_else(|| pplay_logic::player::tracks::TrackWishes::new(None, false), |from| from.wishes());
        let model = play.model.clone().unwrap_or_else(|| {
            let model = PlayerModel::usual(play.item.clone(), wishes);
            model.set_volume(Volume::SAVED.peek());
            model
        });
        // One that is on the device is there as fast, but its artwork is part of how a film begins by hand.
        let is_ready = play.model.is_some() || play.follows && play.item.url.scheme() == "file";
        // One that follows by itself begins with a clear picture.
        let shows_controls = from.as_ref().is_none_or(|from| from.alone.get() == 0) || Device::reads_aloud();
        let companion = Companion::new(&model, CompanionWishes {
            number: play.number.clone(), showing: showing.clone(), sleep: from.as_ref().map(|from| from.sleep.clone()), ..CompanionWishes::default()
        });
        let fingers = Fingers::new(model.clone() as Rc<dyn TouchedFilm>, None, from.as_ref().is_some_and(|from| from.is_locked.get()));
        fingers.reads_aloud.set(Device::reads_aloud());
        Rc::new_cyclic(|me| PlayerState {
            me: me.clone(), about: from.as_ref().map(|from| from.about.peek()), showing, from, follows: play.follows, play, model, companion, fingers, after: Rc::new(AfterFilm::new()),
            shows_controls: Signal::new(shows_controls), leaves_slowly: Signal::new(false), panel: Signal::new(None), asks_for_link: Signal::new(false), import_failed: Signal::new(false),
            imports_subtitles: Signal::new(false), picture: Signal::new(None), is_writing: Signal::new(false), shows_after: Signal::new(false), chooses_source: Signal::new(false),
            dragging: Signal::new(false), dragged_from: Cell::new(None), has_shown: Signal::new(false), is_ready: Signal::new(is_ready), is_resting: Signal::new(false),
            wants_picture: Signal::new(false), asks_player: Signal::new(false), film_is_up: Signal::new(0.0), has_keys: Signal::new(true), touched: Cell::new(clock::now()), touches: Signal::new(0), setting_changes: Signal::new(0), link: Signal::new(String::new()),
            hiding: TaskSlot::new(), resting: TaskSlot::new(),
        })
    }

    fn is_still() -> bool { MainWindow::shared().system().reduces_motion }

    // From its first moment to its last

    pub fn opens(&self) {
        self.connect();
        self.companion.sleep.set_model(Some(Rc::downgrade(&self.model) as Weak<dyn FilmToStop>));
        // It may have been opened ahead, before the volume was changed.
        self.model.set_volume(Volume::SAVED.peek());
        if let Some(from) = &self.from {
            let manner = from.manner.get();
            manner.apply(&self.model);
            self.fingers.repeats.set(manner.part);
            let (from, model, fingers) = (Rc::downgrade(from), Rc::downgrade(&self.model), Rc::downgrade(&self.fingers));
            self.fingers.on_keep(move || if let (Some(from), Some(model), Some(fingers)) = (from.upgrade(), model.upgrade(), fingers.upgrade()) {
                from.manner.set(pplay_base::untracked(|| Manner::of(&model, &fingers)))
            });
        }
        self.model.start();
        if self.is_ready.peek() {
            let (is_ready, wait) = (self.is_ready.clone(), if self.follows { 2.5 } else { 1.5 });
            spawn(async move { seconds(wait).await; with_animation((!PlayerState::is_still()).then(|| Animation::ease_out(0.3)), || is_ready.set(false)) });
        }
    }

    pub fn closes(&self) {
        self.hiding.cancel();
        self.resting.cancel();
        self.companion.close();
        self.model.close();
    }

    /// What the next film of this showing takes over.
    pub fn manner(&self) -> Manner { Manner::of(&self.model, &self.fingers) }
    pub fn keeps_manner(&self) { if let Some(from) = &self.from { from.manner.set(pplay_base::untracked(|| self.manner())) } }

    fn connect(&self) {
        let (model, play) = (&self.model, &self.play);
        let companion = || Rc::downgrade(&self.companion);
        let (plays, told) = (companion(), play.on_video.clone());
        model.on_video.set(Rc::new(move |video| { if let Some(companion) = plays.upgrade() { companion.plays(&video) } told(&video) }));
        match &play.on_progress { Some(hear) => model.on_progress.set(hear.clone()), None => model.on_progress.clear() }
        match &play.on_renew { Some(renew) => model.on_renew.set(renew.clone()), None => model.on_renew.clear() }
        model.gives_way.set(play.gives_way.clone());
        let touched = companion();
        model.on_touch.set(Rc::new(move || if let Some(companion) = touched.upgrade() { companion.touched() }));
        model.reaches.set(Rc::new(|| Box::pin(Reach::answers())));
        let from = self.from.as_ref().map(Rc::downgrade);
        model.on_add.set(Rc::new(move |added| if let Some(from) = from.as_ref().and_then(Weak::upgrade) { from.keeps(added) }));
        let skips = companion();
        model.on_skip.set(Rc::new(move |by| if let Some(companion) = skips.upgrade() { companion.help.skipped(by) }));
        let ends = companion();
        model.may_repeat.set(Rc::new(move || ends.upgrade().is_none_or(|companion| companion.sleep.choice.peek() != Some(SleepChoice::AtEnd))));
        // The core hears about the end before the next episode starts.
        let (hears, tell) = (companion(), play.on_report.clone());
        model.on_report.set(Rc::new(move |report: PlayerReport| {
            let companion = hears.upgrade();
            if companion.as_ref().is_none_or(|companion| companion.is_about_film(&report)) && let Some(tell) = &tell { tell(report.clone()) }
            if let Some(companion) = companion { companion.hears(&report) }
        }));
    }

    /// The first picture is there.
    pub fn is_seen(&self) {
        if !self.model.showing.peek() || self.has_shown.peek() { return }
        // The film comes up through its artwork.
        with_animation(Animation::ease_out(0.4), || self.has_shown.set(true));
        self.moves();
        if let Some(showing) = &self.showing {
            if showing.alone.get() > 0 && let Some(detail) = pplay_base::untracked(|| self.film().detail) { self.fingers.say_for(PlayerWords::episode(&detail), Duration::from_millis(2500)) }
            showing.has_picture();
        }
        if let Some(passed_over) = self.play.passed_over { self.fingers.moved(passed_over) }
        #[cfg(debug_assertions)]
        self.shows_as_asked();
    }

    /// To look at something in the player without touching anything: `-panel picture`, `-pause YES`, `-at 20` for another place, or `-left 20` for so much before its end.
    #[cfg(debug_assertions)]
    fn shows_as_asked(&self) {
        if let Some(panel) = Settings::text("panel").and_then(|name| PlayerPanel::from_raw(&name)) { self.panel.set(Some(panel)) }
        let number = |key: &str| Settings::text(key).and_then(|text| text.parse::<f64>().ok()).unwrap_or_default();
        let (left, at, pauses, model) = (number("left"), number("at"), Settings::bool("pause") == Some(true), self.model.clone());
        spawn(async move {
            while model.duration.peek() <= 0.0 && model.phase.peek() != Phase::Ended { millis(100).await }
            if left > 0.0 { model.seek(model.duration.peek() - left) } else if at > 0.0 { model.seek(at) }
            if pauses && !model.paused.peek() { model.toggle_play() }
        });
    }

    pub fn film(&self) -> FilmAbout {
        let title = self.model.item.with(|item| (item.magnet.is_some() && !item.keeps_title, item.title.clone()));
        let Some(about) = &self.about else { return FilmAbout { title: title.1, ..FilmAbout::default() } };
        // A torrent's title changes with the video that is chosen in it.
        if !title.0 { return about.clone() }
        FilmAbout { title: title.1, detail: None, ..about.clone() }
    }

    pub fn lock_screen(&self) -> LockScreen {
        let (film, companion) = (self.film(), Rc::downgrade(&self.companion));
        let has_next = self.has_next();
        LockScreen {
            detail: film.detail, art: film.art.or(film.poster),
            on_next: has_next.then(|| Rc::new(move || if let Some(companion) = companion.upgrade() { companion.play_next() }) as Rc<dyn Fn()>),
        }
    }

    pub fn has_next(&self) -> bool { self.showing.as_ref().is_some_and(|showing| showing.next.with(Option::is_some)) }

    // Other sources

    pub fn other_source(&self) -> Option<Act> {
        let (showing, model) = (self.showing.clone()?, self.model.clone());
        Some(Rc::new(move || showing.play_another(false, model.time.peek() >= 10.0)))
    }

    /// For a stream that stalls, or one that is too large for the connection.
    pub fn leave_source(&self) {
        if self.model.waits_for_internet() { return }
        if let Some(showing) = &self.showing { showing.play_another(self.model.trouble.peek() == Some(Trouble::Slow), self.model.time.peek() >= 10.0) }
    }

    pub fn is_in_trouble(&self) { if self.model.trouble.peek().is_some() && PlaybackSettings::changes_source() && !self.companion.is_busy.get() { self.leave_source() } }

    // What can be seen

    /// With the timeline or on the picture.
    pub fn is_dragging(&self) -> bool { self.dragging.get() || self.fingers.is_moving.get() }
    /// The small window has the picture.
    pub fn is_elsewhere(&self) -> bool { self.model.small_window.get() == SmallWindow::Open }
    pub fn sees_controls(&self) -> bool { self.shows_controls.get() && !self.fingers.is_locked.get() && !self.is_resting.get() && !self.shows_after.get() }
    pub fn has_sheet(&self) -> bool {
        self.imports_subtitles.get() || self.asks_for_link.get() || self.chooses_source.get() || self.model.chooses_video.get() || self.picture.with(Option::is_some)
    }

    /// The large buttons. A card would cover some of them and a sheet all, and in a low window the question whether anyone is still there lies over them, and has
    /// its own way on.
    pub fn shows_middle(&self, layout: &PlayerLayout) -> bool {
        self.sees_controls() && !self.is_dragging() && self.panel.get().is_none_or(|panel| panel.is_bar() && panel != PlayerPanel::MoveSubtitles && panel != PlayerPanel::Sleep)
            && !(self.companion.is_asking() && layout.is_low())
    }

    /// Tests that look at the controls need them to stay: `-stays YES`.
    fn stays_as_it_is(&self) -> bool { cfg!(debug_assertions) && Settings::bool("stays") == Some(true) }

    pub fn can_hide(&self) -> bool {
        self.model.phase.get() == Phase::Ready && !self.model.paused.get() && !self.is_dragging() && !self.fingers.is_carried.get() && matches!(self.panel.get(), None | Some(PlayerPanel::Speed))
            && !self.has_sheet() && !Device::reads_aloud() && !self.stays_as_it_is()
    }

    pub fn may_rest(&self) -> bool {
        self.model.phase.get() == Phase::Ready && self.model.paused.get() && self.has_shown.get() && !self.wants_picture.get() && !self.shows_after.get() && !self.companion.sleep.is_asleep.get()
            && !self.companion.is_leaving.get() && !self.is_dragging() && self.panel.get().is_none() && !self.has_sheet() && !self.fingers.is_locked.get() && !self.is_elsewhere()
            && !self.companion.is_asking() && !Device::reads_aloud() && !self.stays_as_it_is()
    }

    pub fn ending(&self) -> Over {
        let is_known = self.showing.as_ref().is_some_and(|showing| {
            showing.title.with(|title| title.as_ref().map(TitleRef::is_series)).is_some_and(|is_series| !is_series || showing.details.with(Option::is_some))
        });
        Companion::over(self.model.phase.get() == Phase::Ended, self.companion.is_leaving.get(), self.companion.up_next.card.get(), self.has_next(), is_known)
    }

    /// Everything over the film goes with its picture.
    pub fn fading(&self) -> Option<Animation> { let fade = self.companion.fade(); (fade > 0.0).then(|| Animation::ease_in(fade)) }

    /// The next one was opened ahead, so there is nothing between the two but black. One that was started by hand has its artwork there.
    pub fn comes_through_black(&self) -> bool { self.follows && self.is_ready.get() }

    /// With how high the picture is, as it stands on the screen.
    pub fn measured(&self, layout: PlayerLayout) -> PlayerLayout {
        let shape = self.model.shape.get();
        if self.is_elsewhere() || shape <= 0.0 { return layout }
        let shape = if self.model.turns.get() % 2 == 0 { shape } else { 1.0 / shape };
        PlayerLayout { picture: SubtitleArea::new(Some(shape), layout.size, 0.0, self.model.choices.with(|choices| choices.fills)).picture(), ..layout }
    }

    /// What lies over the lower edge of the film, in hundredths of its height.
    pub fn covered(&self, layout: &PlayerLayout) -> i64 {
        let (panel, sees_controls) = (self.panel.get(), self.sees_controls());
        let card = match self.companion.up_next.card.get() {
            _ if self.is_dragging() || panel.is_some() || !self.has_next() => None,
            None | Some(NextCard::Over { .. }) => None,
            Some(card) if card.is_small() || matches!(card, NextCard::Next { .. }) && sees_controls && layout.is_low() => Some(LayoutCard::Pill),
            Some(_) => Some(LayoutCard::Box),
        };
        let moves = panel == Some(PlayerPanel::MoveSubtitles);
        let edge = if moves { 0 } else { self.edge(layout.size) };
        edge.max(layout.covered(sees_controls && !moves, Covers { bar: panel, tracks: panel == Some(PlayerPanel::Tracks), card }))
    }

    fn edge(&self, size: Size) -> i64 {
        self.model.choices.with(|choices| {
            let place = &choices.subtitle_look.sideways;
            if place.is_free() { 0 } else { SubtitleArea::new(Some(self.model.shape.get()), size, 0.0, choices.fills).edge(place) }
        })
    }

    // Controls come and go

    /// The viewer did something. What happens by itself only calls `moves`.
    pub fn touch(&self) { self.moves(); self.companion.touched() }

    /// Whatever goes away by itself counts again from now.
    pub fn moves(&self) {
        self.touched.set(clock::now());
        self.touches.update(|count| *count += 1);
        self.hides_later();
        self.rests_later();
    }

    fn hides_later(&self) {
        let me = self.me.clone();
        self.hiding.start(async move {
            seconds(4.0).await;
            // A pointer that rests on the timeline looks at a picture there, and a menu is being read.
            let mut waited = 0.0;
            while me.upgrade().is_some_and(|me| pplay_base::untracked(|| me.companion.previews.glance().is_some()) && waited < 10.0 || menu_is_open()) { millis(500).await; waited += 0.5 }
            let Some(me) = me.upgrade().filter(|me| pplay_base::untracked(|| me.can_hide())) else { return };
            me.show_controls(false, true);
        });
    }

    pub fn rests_later(&self) {
        // The film plays on at once, so nothing fades away over it.
        self.is_resting.set(false);
        self.resting.cancel();
        if !pplay_base::untracked(|| self.may_rest()) { return }
        let me = self.me.clone();
        self.resting.start(async move {
            seconds(5.0).await;
            while menu_is_open() { millis(500).await }
            if let Some(me) = me.upgrade().filter(|me| pplay_base::untracked(|| me.may_rest())) { with_animation(Motion::FADE, || me.is_resting.set(true)) }
        });
    }

    /// - `slowly`: nobody asked for it, and a film that brightens at once draws the eye.
    pub fn show_controls(&self, shows: bool, slowly: bool) {
        self.leaves_slowly.set(slowly);
        if shows { self.wants_picture.set(false) }
        let is_still = PlayerState::is_still();
        with_animation(if slowly && !is_still { Some(Animation::ease_out(PlayerState::SLOWLY)) } else { Motion::quick(is_still) }, || {
            self.shows_controls.set(shows);
            // The speeds went on for as long as somebody tried them.
            if !shows && self.panel.peek() == Some(PlayerPanel::Speed) { self.panel.set(None) }
        });
    }
    /// How long the shade takes to go with them.
    pub fn shade_fade(&self) -> f64 { if self.leaves_slowly.get() && !self.shows_controls.get() { PlayerState::SLOWLY } else { 0.18 } }

    /// The pointer moved, or a menu closed.
    pub fn wakes(&self) {
        if !self.shows_controls.peek() { with_animation(Animation::ease_out(0.2), || self.shows_controls.set(true)) }
        self.touch();
    }
    pub fn was_touched_lately(&self) -> bool { clock::now().saturating_duration_since(self.touched.get()) < Duration::from_millis(500) }

    pub fn pauses_or_plays(&self) { if !self.model.paused.peek() { self.wants_picture.set(false); self.shows_after.set(false) } }

    pub fn drags(&self, dragging: bool) {
        if !dragging && let Some(from) = self.dragged_from.take() { self.fingers.moved(from) }
        self.dragged_from.set(dragging.then(|| self.model.time.peek()));
    }

    pub fn close_panel(&self) { self.panel.set(None); self.touch() }
    pub fn settings_changed(&self) { self.setting_changes.update(|count| *count += 1); self.touch() }
    pub fn plays_from_start(&self) {
        self.fingers.jump(0);
        if self.model.paused.peek() { self.model.toggle_play() }
        self.close_panel();
    }
    pub fn open_panel(&self, panel: PlayerPanel) { self.panel.set(Some(panel)); self.touch() }

    pub fn changes_panel(&self) {
        let panel = self.panel.peek();
        self.model.laid_over(panel.as_ref().map(PlayerPanel::raw));
        if panel.is_some() {
            self.wants_picture.set(false);
            // Someone opened it by a key or a click on the film. A panel goes with the bar, and with what closes it beside it.
            if !self.shows_controls.peek() { self.show_controls(true, false) }
        }
        if panel != Some(PlayerPanel::More) { self.asks_player.set(false) }
    }

    pub fn changes_phase(&self) {
        let phase = self.model.phase.peek();
        if matches!(phase, Phase::Failed(_)) { self.fingers.unlock(); self.panel.set(None) }
        if phase != Phase::Ended { return }
        if !pplay_base::untracked(|| self.has_next()) { self.fingers.unlock() }
        // What comes next has the screen for itself, and so has the question whether anyone is still there.
        if pplay_base::untracked(|| self.ending()) == Over::Nothing && !self.companion.is_leaving.peek() { self.show_controls(true, false) }
    }

    pub fn show_after(&self) {
        self.model.pause();
        with_animation(Motion::quick(PlayerState::is_still()), || self.shows_after.set(true));
        self.touch();
    }

    /// Escape closes the film, but whoever listens also uses it to be rid of what just came up.
    fn puts_card_away(&self) -> bool {
        if !Device::reads_aloud() || self.model.phase.peek() == Phase::Ended || !matches!(self.companion.up_next.card.peek(), Some(NextCard::Next { .. })) { return false }
        self.companion.up_next.dismiss();
        self.touch();
        true
    }

    pub fn close(&self) { Stage::shared().close() }

    fn escape(&self) {
        if self.panel.peek().is_some() { return self.panel.set(None) }
        if self.puts_card_away() { return }
        if MainWindow::shared().window().is_some_and(|window| window.fills_screen()) { return MainWindow::shared().toggle_full_screen() }
        self.close();
    }

    // Buttons

    fn has_episodes(&self) -> bool {
        self.showing.as_ref().is_some_and(|showing| showing.details.with(|details| details.as_ref().is_some_and(|details| details.videos.len() > 1 && details.videos.iter().any(|video| video.number().is_some()))))
    }

    /// What this film has any use for.
    pub fn possible(&self) -> FxHashSet<PlayerButton> {
        use PlayerButton::*;
        let mut all: FxHashSet<PlayerButton> = [Speed, Tracks, Picture, Moment, Sleep, Turn, Fill, Window].into_iter().collect();
        if self.model.chapters.with(Vec::len) > 1 { all.insert(Chapters); }
        if self.showing.is_some() { all.insert(Sources); }
        if self.has_episodes() { all.insert(Episodes); }
        if self.has_next() { all.insert(Next); }
        all
    }

    pub fn row(&self, layout: &PlayerLayout) -> Vec<PlayerButton> { PlayerButtons::new(&KEPT_BUTTONS.get()).row(&self.possible(), layout.most_buttons()) }

    /// For a button without a panel.
    pub fn act(&self, button: PlayerButton) {
        match button {
            PlayerButton::Next => self.companion.play_next(),
            PlayerButton::Sources => { self.panel.set(None); self.chooses_source.set(true) }
            PlayerButton::Fill => self.fingers.set_fills(!self.model.choices.peek_with(|choices| choices.fills)),
            PlayerButton::Turn => self.model.turn_picture(),
            PlayerButton::Window => { self.panel.set(None); self.model.toggle_small_window() }
            _ => {}
        }
        self.touch();
    }

    pub fn hold(&self, button: PlayerButton) { self.fingers.hold(button, &self.companion.sleep); self.touch() }

    /// The labels at the top open More at the line that says which player has the film.
    pub fn ask_player(&self) {
        let asks = self.panel.peek() != Some(PlayerPanel::More);
        self.panel.set(asks.then_some(PlayerPanel::More));
        self.asks_player.set(asks);
        self.touch();
    }

    /// Keeps what plays on the device. `None` for a link, and for what is on the device already.
    pub fn download(&self) -> Option<(String, Act)> {
        let showing = self.showing.clone()?;
        let (panel, fingers) = (self.panel.clone(), self.fingers.clone());
        if let Some(download) = showing.download() {
            return Some((DownloadWords::now(&download), Rc::new(move || { panel.set(None); fingers.say(DownloadWords::now(&download)) })));
        }
        if !showing.can_download() { return None }
        Some((tr!("Download it"), Rc::new(move || {
            panel.set(None);
            fingers.say(tr!("Starting the download"));
            let (showing, fingers) = (showing.clone(), fingers.clone());
            spawn(async move { let problem = showing.start_download().await; fingers.say(problem.unwrap_or_else(|| tr!("It downloads while you watch"))) });
        })))
    }

    // Subtitles from elsewhere

    /// Asks for a file with subtitles.
    pub fn add_file(&self) {
        let Some(window) = MainWindow::shared().window() else { return };
        let kinds = ["srt", "ass", "ssa", "vtt", "sub", "sup", "txt"].into_iter().map(str::to_owned).collect();
        let wish = pplay_window::FileWish { title: tr!("Add a file"), kinds: vec![(tr!("Subtitles"), kinds)], ..pplay_window::FileWish::default() };
        self.imports_subtitles.set(true);
        let (asked, me) = (pplay_window::ask_for_files(&window, wish), self.me.clone());
        spawn(async move {
            let files = asked.await;
            let Some(me) = me.upgrade() else { return };
            me.imports_subtitles.set(false);
            if let Some(file) = files.first() && me.model.add_subtitles_from(file).is_err() { me.import_failed.set(true) }
        });
    }
    pub fn add_link(&self, link: &str) { if !self.model.add_subtitles_at(link) { self.import_failed.set(true) } }

    // Keys

    pub fn press(&self, key: FilmKey) {
        if self.companion.sleep.is_asleep.peek() { return self.touch() }
        if self.shows_after.peek() {
            // Back to the credits, which stand still behind the page.
            if matches!(key, FilmKey::Play | FilmKey::Close) { self.model.play() }
            return;
        }
        if self.fingers.is_locked.peek() { return if key == FilmKey::Close { self.fingers.unlock() } else { self.fingers.offer_unlock() } }
        if matches!(self.model.phase.peek(), Phase::Failed(_)) && !matches!(key, FilmKey::Play | FilmKey::Close) { return }
        // The film stands still for that.
        if self.panel.peek() == Some(PlayerPanel::MoveSubtitles) && key != FilmKey::Close { return }
        pplay_base::untracked(|| self.does(key));
        self.touch();
    }

    fn does(&self, key: FilmKey) {
        let companion = &self.companion;
        match key {
            FilmKey::Play if companion.is_asking() => companion.play_next(),
            FilmKey::Take => match companion.up_next.card.peek() {
                None => if companion.skipper.offer.peek_with(Option::is_some) { companion.skip() },
                Some(NextCard::Over { .. }) => if !self.after.titles.peek_with(Vec::is_empty) { self.show_after() },
                Some(_) => companion.play_next(),
            },
            FilmKey::Skip if companion.skipper.offer.peek_with(Option::is_some) => companion.skip(),
            FilmKey::Next => {
                if self.has_next() { return companion.play_next() }
                let is_film = self.showing.as_ref().is_some_and(|showing| showing.title.peek_with(|title| title.as_ref().is_some_and(|title| !title.is_series())));
                self.fingers.say(if is_film { tr!("Nothing plays after this one.") } else { tr!("No next episode") });
            }
            FilmKey::Episodes => if self.has_episodes() { self.panel.set((self.panel.peek() != Some(PlayerPanel::Episodes)).then_some(PlayerPanel::Episodes)) },
            FilmKey::Statistics => SHOWS_STATISTICS.toggle(),
            FilmKey::Close => self.escape(),
            FilmKey::Frame | FilmKey::LastFrame => { self.fingers.press(key); self.wants_picture.set(true) }
            _ => self.fingers.press(key),
        }
    }

    pub fn jump(&self, tenth: i64) {
        if self.panel.peek() == Some(PlayerPanel::MoveSubtitles) || self.shows_after.peek() { return }
        if self.companion.sleep.is_asleep.peek() { return self.touch() }
        if self.fingers.is_locked.peek() { self.fingers.offer_unlock() } else { self.fingers.jump(tenth) }
        self.touch();
    }

    /// Something that was skipped by itself, or can be.
    pub fn offers_skip(&self) -> Option<SkipOffer> { self.companion.skipper.offer.get() }
}
