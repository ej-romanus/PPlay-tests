//! Goes along with one film in the player, and looks after everything that isn't playing it: what can be skipped now, the next episode, subtitles for a
//! missed line, pictures on the timeline, the sleep timer, and a source that doesn't work. It hears what the player reports.

use super::next::{Moment, NextCard, UpNext};
use super::player_model::{Phase, PlayerModel};
use super::preview::{FilmPictures, PictureTaker, Previews};
use super::skips::{SkipFinder, SkipList, SkipPart, SkipVote, Skipper, VideoNumber};
use super::sleep::{FilmToStop, SleepChoice, SleepTimer};
use super::tracks::{LendsSubtitles, SubtitleHelp, SubtitleSearch};
use super::touch::{TouchedFilm, Volume};
use super::tracks::TrackOrder;
use super::{Chapter, MemoryNote, MemoryParts, PlayerItem, PlayerReport, PlayerTrack, SmallWindow, StandInClip, SystemPlayback, device};
use crate::core::Episode;
use crate::platform::Device;
use crate::shell::Showing;
use crate::torrents::TorrentFile;
use pplay_base::exec::millis;
use pplay_base::{Signal, TaskSlot, clock, spawn, untracked};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// Opens a film a second time, only for small pictures of it.
pub type MakePictures = Rc<dyn Fn(&PlayerItem, bool) -> Option<Rc<dyn PictureTaker>>>;

thread_local! { static PICTURES: RefCell<Option<MakePictures>> = const { RefCell::new(None) }; }

/// Who makes the pictures on the timeline from now on.
/// - `open`: asked with the film, and whether its server is trusted although it can't prove who it is.
pub fn use_pictures(open: MakePictures) { PICTURES.set(Some(open)) }

/// The way back to the episode that was left in its middle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WayBack { #[default] None, Alone, WithControls }

/// What there is over the film, or in its place, once it is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over { Nothing, Next, After }

/// How long a film is, its chapters, and what the lists say.
type Known = (f64, Vec<Chapter>, Vec<SkipPart>);

pub struct Companion {
    me: Weak<Companion>,
    pub skipper: Skipper,
    pub up_next: UpNext,
    pub help: Rc<SubtitleHelp>,
    pub previews: Rc<Previews>,
    pub sleep: Rc<SleepTimer>,
    /// Subtitles on the internet, for when someone looks for them.
    pub search: Signal<Rc<SubtitleSearch>>,
    /// Where the film came from, and what comes after it. A link has none.
    showing: Option<Weak<Showing>>,
    /// What came is a clip that says that the film isn't ready, or a file that is far too short for it.
    is_stand_in: Cell<bool>,
    refusal: RefCell<String>,
    has_refused: Cell<bool>,
    /// The viewer is doing something, such as dragging the timeline or choosing in a panel, so nothing moves by itself.
    pub is_busy: Cell<bool>,
    model: Weak<PlayerModel>,
    number: Option<VideoNumber>,
    finder: SkipFinder,
    finding: TaskSlot,
    has_asked: Cell<bool>,
    found: RefCell<Vec<SkipPart>>,
    /// What the parts were last made of.
    known: RefCell<Option<Known>>,
    /// Where the credits begin, as whoever counts what is watched has heard it.
    credits: Cell<Option<f64>>,
    /// The torrent's video that this is about.
    file: Cell<Option<i64>>,
    is_other_video: Cell<bool>,
    video_name: RefCell<Option<String>>,
    has_looked: Cell<bool>,
    /// There has been a picture.
    has_shown: Cell<bool>,
    memory: MemoryNote,
    /// The next film is about to take over. Nothing here is about this one any more.
    pub is_leaving: Signal<bool>,
    pub way_back: Signal<WayBack>,
    shown_at: Cell<Option<Instant>>,
    /// How long picture and sound take to go then. 0 when neither is there.
    fade: Cell<f64>,
}

/// What a companion knows besides the film.
#[derive(Default)]
pub struct CompanionWishes {
    /// How the lists of skip times know the film. Without one only its chapters say something.
    pub number: Option<VideoNumber>,
    pub showing: Option<Rc<Showing>>,
    pub finder: SkipFinder,
    pub sleep: Option<Rc<SleepTimer>>,
}

impl Companion {
    /// The next episode's source is looked for this long before it is offered. Whoever skips the credits by hand wants it sooner than that, and a film that
    /// isn't open yet takes seconds to start.
    const AHEAD: f64 = 150.0;

    pub fn new(model: &Rc<PlayerModel>, wishes: CompanionWishes) -> Rc<Companion> {
        let previews = Previews::new({
            let model = Rc::downgrade(model);
            move || {
                let (model, open) = (model.upgrade()?, PICTURES.with_borrow(Clone::clone)?);
                let trusts = model.choices.peek_with(|choices| choices.trusts_server);
                model.item.peek_with(|item| FilmPictures::of(item, |item| open(item, trusts)))
            }
        });
        let memory = MemoryNote::new({
            let (previews, model) = (Rc::downgrade(&previews), Rc::downgrade(model));
            move || MemoryParts {
                all: device().memory(), previews: previews.upgrade().map_or(0, |previews| untracked(|| previews.count())), film: model.upgrade().and_then(|model| model.held()),
                ..MemoryParts::default()
            }
        });
        let lender: Weak<PlayerModel> = Rc::downgrade(model);
        Rc::new_cyclic(|me| Companion {
            me: me.clone(), skipper: Skipper::default(), up_next: UpNext::new(), help: SubtitleHelp::new(lender as Weak<dyn LendsSubtitles>), previews,
            sleep: wishes.sleep.unwrap_or_else(SleepTimer::new), search: Signal::new(SubtitleSearch::new(wishes.number.clone())),
            showing: wishes.showing.as_ref().map(Rc::downgrade), is_stand_in: Cell::new(false), refusal: RefCell::new(StandInClip::reason()), has_refused: Cell::new(false),
            is_busy: Cell::new(false), model: Rc::downgrade(model), number: wishes.number, finder: wishes.finder, finding: TaskSlot::new(), has_asked: Cell::new(false),
            found: RefCell::default(), known: RefCell::default(), credits: Cell::new(None), file: Cell::new(None), is_other_video: Cell::new(false),
            video_name: RefCell::default(), has_looked: Cell::new(false), has_shown: Cell::new(false), memory, is_leaving: Signal::new(false), way_back: Signal::default(),
            shown_at: Cell::new(None), fade: Cell::new(0.0),
        })
    }

    pub fn showing(&self) -> Option<Rc<Showing>> { self.showing.as_ref()?.upgrade() }
    pub fn model(&self) -> Option<Rc<PlayerModel>> { self.model.upgrade() }
    pub fn is_stand_in(&self) -> bool { self.is_stand_in.get() }
    pub fn fade(&self) -> f64 { self.fade.get() }

    /// What the film's file is called, as far as anyone says.
    pub fn file_name(&self) -> String {
        if let Some(name) = &*self.video_name.borrow() { return name.clone() }
        self.showing().and_then(|showing| showing.file()).or_else(|| self.model().map(|model| model.item.peek_with(|item| last_of(&item.url)))).unwrap_or_default()
    }

    /// Whether what happens is about the film, and so counts as watching it. Ask before anyone else hears of it.
    pub fn is_about_film(&self, report: &PlayerReport) -> bool {
        let (false, false, PlayerReport::Moved { of: length, .. }, Some(model)) = (self.is_stand_in.get(), self.has_looked.get(), report, self.model()) else {
            return !self.is_stand_in.get()
        };
        if *length <= 0.0 { return true }
        self.has_looked.set(true);
        // A link of the viewer's own is what it is, and so is a torrent.
        let item = model.item.peek();
        if self.showing.is_none() || item.magnet.is_some() || item.url.scheme() == "file" { return true }
        let name = last_of(&item.url);
        self.is_stand_in.set(StandInClip::is_one(&name, *length, self.number.is_some()));
        // A playlist can still grow.
        if !self.is_stand_in.get() && let Some(expected) = self.showing().and_then(|showing| untracked(|| showing.expected_length()))
            && !name.to_lowercase().ends_with(".m3u8") && StandInClip::is_too_short(*length, expected) {
            self.is_stand_in.set(true);
            self.refusal.replace(StandInClip::short_reason());
        }
        !self.is_stand_in.get()
    }

    pub fn hears(&self, report: &PlayerReport) { untracked(|| self.hears_now(report)) }

    fn hears_now(&self, report: &PlayerReport) {
        if self.is_stand_in.get() {
            if self.has_refused.replace(true) { return }
            // Not while the player is still telling what happened.
            let me = self.me.clone();
            spawn(async move {
                let Some(me) = me.upgrade() else { return };
                if !me.showing().is_some_and(|showing| showing.replace_dead()) && let Some(model) = me.model() { model.refuse(me.refusal.borrow().clone()) }
            });
            return;
        }
        match report {
            PlayerReport::Moved { to, of } => self.moved(*to, *of),
            PlayerReport::Ended => self.ended(),
            PlayerReport::Failed => {
                if !self.has_shown.get() && self.model().is_some_and(|model| !model.server_is_unknown.peek() && !model.waits_for_internet())
                    && let Some(showing) = self.showing() { showing.replace_dead(); }
            }
            PlayerReport::Paused(_) | PlayerReport::Learned(_) | PlayerReport::Credits(_) => {}
        }
    }

    fn moved(&self, time: f64, length: f64) {
        let Some(model) = self.model().filter(|_| !self.is_leaving.peek()) else { return };
        if model.showing.peek() { self.has_shown.set(true) }
        self.memory.look();
        self.offer_way_back();
        if !self.has_asked.get() && length > 0.0 && !self.is_other_video.get() { self.find(length) }
        self.know(length, &model.chapters.peek());
        let is_watching = !self.is_busy.get() && !model.paused.peek() && model.showing.peek() && !model.buffering.peek();
        if let Some(place) = self.skipper.moved(time, is_watching) { return model.seek(place) }

        let Some(showing) = self.showing().filter(|_| !self.is_other_video.get() && self.sleep.choice.peek() != Some(SleepChoice::AtEnd) && !model.repeats.peek()) else {
            return self.up_next.clear()
        };
        let parts = self.skipper.parts.peek();
        if showing.next.peek_with(Option::is_none) {
            // Not before it is known that nothing follows.
            return if showing.details.peek_with(Option::is_none) { self.up_next.clear() } else { self.up_next.closes(time, length, &parts) };
        }
        let wishes = showing.next_wishes(Device::reads_aloud());
        let (offer, speed, is_aside) = (UpNext::closing(length, &parts, wishes.credits).offer, model.choices.peek_with(|choices| choices.speed), model.small_window.peek() == SmallWindow::Open);
        // The pages can be used beside the small window, and they need the core for themselves.
        if length > 0.0 && time > offer - Companion::AHEAD * speed.max(1.0) && !is_aside { showing.prepare_next() }
        // In a small window nobody sees that it counts.
        let now = Moment { length, parts: &parts, speed, alone: showing.alone.get(), untouched: showing.untouched(), is_watching: is_watching && self.is_seen() };
        if self.up_next.moved(time, now, wishes) { self.leave_to(None, true) }
    }

    /// A wrong tap is noticed in the first seconds. After that the way back only stands with the controls, and not for long.
    fn offer_way_back(&self) {
        if !self.has_shown.get() || self.showing().is_none_or(|showing| showing.left.peek_with(Option::is_none)) { return }
        let now = clock::now();
        let shown_at = self.shown_at.get().unwrap_or(now);
        self.shown_at.set(Some(shown_at));
        let passed = now.saturating_duration_since(shown_at);
        self.way_back.set(if passed < Duration::from_secs(8) { WayBack::Alone } else if passed < Duration::from_secs(60) { WayBack::WithControls } else { WayBack::None });
    }

    /// It asks whether anyone is still there.
    pub fn is_asking(&self) -> bool { self.up_next.card.with(|card| matches!(card, Some(NextCard::Asking { .. }))) }

    fn ended(&self) {
        let sleeps = self.sleep.choice.peek() == Some(SleepChoice::AtEnd);
        if sleeps { self.sleep.falls_asleep() }
        let Some(showing) = self.showing().filter(|_| !self.is_other_video.get() && !self.is_leaving.peek()) else { return };
        if showing.next.peek_with(Option::is_none) { return self.up_next.clear() }
        let mut wishes = showing.next_wishes(Device::reads_aloud());
        if sleeps { wishes.plays_next = false }
        if self.up_next.ended(showing.alone.get(), showing.untouched(), self.is_seen() && !self.is_busy.get(), wishes) { self.leave_to(None, true) }
    }

    /// The next episode only starts by itself for someone who has the player in front of them.
    fn is_seen(&self) -> bool { !Device::is_away() && self.model().is_some_and(|model| model.small_window.peek() != SmallWindow::Open) }

    // What the viewer does

    /// Someone is there.
    pub fn touched(&self) {
        self.sleep.touched();
        if let Some(showing) = self.showing() { showing.touched() }
    }

    /// The skip button was used.
    pub fn skip(&self) { if let Some(place) = self.skipper.take() && let Some(model) = self.model() { model.seek(place) } }

    pub fn play_next(&self) { self.leave_to(None, false) }
    pub fn go_on(&self, episode: &Episode) { self.leave_to(Some(episode.clone()), false) }

    /// To the episode that was left in its middle.
    pub fn go_back(&self) {
        let Some(showing) = self.showing().filter(|showing| showing.left.peek_with(Option::is_some)) else { return };
        self.leave(false, move || showing.go_back());
    }

    fn leave_to(&self, episode: Option<Episode>, by_itself: bool) {
        let Some(showing) = self.showing() else { return };
        let Some(episode) = episode.or_else(|| showing.next.peek()) else { return };
        // At its end nobody has left it by mistake.
        let from = self.model().filter(|model| model.phase.peek() != Phase::Ended).map(|model| (model.time.peek(), model.duration.peek()));
        self.leave(by_itself, move || showing.go_on(&episode, by_itself, None, from));
    }

    fn leave(&self, by_itself: bool, go_on: impl FnOnce() + 'static) {
        if self.is_leaving.peek() { return }
        let model = self.model();
        if model.as_ref().is_some_and(|model| model.showing.peek() && !model.paused.peek() && model.phase.peek() != Phase::Ended) { self.fade.set(if by_itself { 0.24 } else { 0.12 }) }
        self.is_leaving.set(true);
        self.up_next.clear();
        if let Some(showing) = self.showing() { showing.left_at.set(Some(clock::now())) }
        // Not while the player is still telling what happened.
        let (Some(me), steps) = (self.me.upgrade(), (self.fade.get() / 0.03).round() as u32) else { return };
        spawn(async move {
            for step in 0..steps {
                // The sleep timer has it already.
                if !me.sleep.is_fading.peek() && let Some(model) = &model { model.fade(1.0 - f64::from(step + 1) / f64::from(steps)) }
                millis(30).await;
            }
            me.memory.close();
            // The last one lets go of the sound before the next one takes it.
            SystemPlayback::expect_more();
            if let Some(model) = &model { model.close() }
            me.sleep.set_model(None);
            go_on();
        });
    }

    /// - `card`: what `up_next` offers.
    /// - `has_next`: something follows. It can be gone from there already while the player leaves for it.
    /// - `is_known`: a film, or a series whose episodes are known.
    pub fn over(has_ended: bool, is_leaving: bool, card: Option<NextCard>, has_next: bool, is_known: bool) -> Over {
        if !has_ended || is_leaving { return Over::Nothing }
        match card {
            Some(NextCard::Next { .. } | NextCard::Asking { .. }) => Over::Next,
            Some(NextCard::Over { .. }) | None => if !has_next && is_known { Over::After } else { Over::Nothing },
        }
    }

    // What is known about this film

    /// Another video of the same torrent is about to play, which the lists were not asked about.
    pub fn plays(&self, video: &TorrentFile) {
        let first = self.file.get().unwrap_or(video.index);
        self.file.set(Some(first));
        self.is_other_video.set(video.index != first);
        self.video_name.replace(Some(video.name.clone()));
        self.search.peek().close();
        self.search.put(SubtitleSearch::new(self.number.clone().filter(|_| !self.is_other_video.get())));
        self.finding.cancel();
        self.has_asked.set(false);
        self.found.take();
        self.known.take();
    }

    pub fn close(&self) {
        self.finding.cancel();
        self.help.stop();
        self.memory.close();
        self.previews.close();
        self.search.peek().close();
    }

    fn find(&self, length: f64) {
        self.has_asked.set(true);
        let Some(number) = self.number.clone() else { return };
        let (me, mut parts) = (self.me.clone(), self.finder.parts(number, length));
        self.finding.start(async move {
            while let Some(found) = parts.next().await {
                let Some(me) = me.upgrade() else { return };
                me.found.replace(found);
            }
        });
    }

    /// Looks at the marks again only when there are new ones. This runs several times a second.
    fn know(&self, length: f64, chapters: &[Chapter]) {
        {
            let found = self.found.borrow();
            if self.known.borrow().as_ref().is_some_and(|known| (known.0 - length).abs() < 1.0 && known.1 == chapters && known.2 == *found) { return }
            self.known.replace(Some((length, chapters.to_vec(), found.clone())));
        }
        let found = self.found.borrow().clone();
        let is_anime = self.number.as_ref().is_some_and(VideoNumber::is_anime) || found.iter().any(|part| part.source == SkipList::AniSkip.raw());
        self.skipper.knows(SkipVote::all(&found, chapters, length, is_anime), length, self.number.as_ref().is_some_and(|number| number.is_series));
        let credits = UpNext::credits(length, &self.skipper.parts.peek());
        if credits == self.credits.replace(credits) { return }
        if let Some(hear) = self.model().and_then(|model| model.on_report.get()) { hear(PlayerReport::Credits(credits)) }
    }
}

/// The last part of a link, as the file is called.
fn last_of(link: &crate::core::Url) -> String {
    link.path_segments().and_then(|mut parts| parts.next_back()).map(super::LinkParser::decoded).unwrap_or_default()
}

impl FilmToStop for PlayerModel {
    fn is_paused(&self) -> bool { self.paused.peek() }
    fn pause(&self) { PlayerModel::pause(self) }
    fn fade(&self, part: f64) { PlayerModel::fade(self, part) }
}

impl TouchedFilm for PlayerModel {
    fn time(&self) -> f64 { self.time.peek() }
    fn duration(&self) -> f64 { self.duration.peek() }
    fn is_ready(&self) -> bool { self.phase.peek() == Phase::Ready }
    fn takes_skips(&self) -> bool { PlayerModel::takes_skips(self) }
    fn is_landing(&self) -> bool { self.is_landing.peek() }
    fn is_paused(&self) -> bool { self.paused.peek() }
    fn toggle_play(&self) { PlayerModel::toggle_play(self) }
    fn skip(&self, seconds: f64) { PlayerModel::skip(self, seconds) }
    fn drag(&self, to: f64) { PlayerModel::drag(self, to, false) }
    fn seek(&self, to: f64) { PlayerModel::seek(self, to) }
    fn step(&self, way: i64) { PlayerModel::step(self, way) }
    fn speed(&self) -> f64 { self.choices.with(|choices| choices.speed) }
    fn set_speed(&self, speed: f64) { PlayerModel::set_speed(self, speed) }
    fn volume(&self) -> f64 { self.choices.peek_with(|choices| choices.volume) }
    fn set_volume(&self, volume: f64) { Volume::set(volume, self) }
    fn fills(&self) -> bool { self.choices.peek_with(|choices| choices.fills) }
    fn set_fills(&self, fills: bool) { PlayerModel::set_fills(self, fills) }
    fn chapters(&self) -> Vec<Chapter> { self.chapters.peek() }
    fn audio(&self) -> Vec<PlayerTrack> { self.audio.peek() }
    fn select_audio(&self, id: i64) { PlayerModel::select_audio(self, id) }
    fn subtitles(&self) -> Vec<PlayerTrack> { self.subtitles.peek() }
    fn listed_subtitles(&self) -> Vec<PlayerTrack> { self.subtitles.peek_with(|all| TrackOrder::listed(all).into_iter().cloned().collect()) }
    fn order_of_subtitles(&self) -> Vec<i64> { untracked(|| PlayerModel::order_of_subtitles(self, false)) }
    fn readable_subtitles(&self) -> Option<PlayerTrack> { untracked(|| PlayerModel::readable_subtitles(self)) }
    fn select_subtitles(&self, id: i64) { PlayerModel::select_subtitles(self, id) }
    fn subtitle_delay(&self) -> f64 { self.choices.peek_with(|choices| choices.subtitle_delay) }
    fn set_subtitle_delay(&self, delay: f64) { PlayerModel::set_subtitle_delay(self, delay) }
    fn picture_name(&self) -> Option<String> { untracked(|| PlayerModel::picture_name(self)) }
    fn show_original_briefly(&self) { PlayerModel::show_original_briefly(self) }
    fn toggle_small_window(&self) -> bool {
        PlayerModel::toggle_small_window(self);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::player_model::stand_in::{StandIn, model_of};
    use super::super::tracks::TrackWishes;
    use super::super::{PlayerEvent, PlayerItem};
    use super::*;
    use crate::core::Url;
    use crate::player::skips::{SkipKind, SkipOffer};

    #[test] fn moves_the_film_past_its_opening() {
        pplay_base::Settings::alone();
        let player = StandIn::new();
        let model = model_of(PlayerItem::new(Url::parse("https://example.com/a.mkv").unwrap(), "A"), &player, TrackWishes::new(None, false), Duration::from_secs(10));
        let companion = Companion::new(&model, CompanionWishes::default());
        model.on_report.set({ let companion = companion.clone(); Rc::new(move |report| companion.hears(&report)) });
        model.start();
        player.say(PlayerEvent::Ready);
        player.say(PlayerEvent::Chapters(Chapter::all(&[("Scene", 0.0), ("Opening", 60.0), ("Scene", 150.0)], 1500.0)));
        player.say(PlayerEvent::Picture);
        player.say(PlayerEvent::Time { at: 61.0, duration: 1500.0, buffered: 100.0 });
        let offer = companion.skipper.offer.peek();
        assert!(matches!(&offer, Some(SkipOffer::Skip(part)) if part.kind == SkipKind::Opening && part.start == 60.0 && part.end == 150.0 && part.is_sure && part.is_agreed), "{offer:?}");
        companion.skip();
        assert_eq!(player.seeks.all(), [150.0]);
        companion.close();
        model.close();
    }

    #[test] fn while_it_leaves_nothing_says_that_all_is_over() {
        assert_eq!(Companion::over(true, false, None, false, true), Over::After);
        assert_eq!(Companion::over(true, true, None, false, true), Over::Nothing);
        assert_eq!(Companion::over(true, false, Some(NextCard::Next { seconds: None, is_in_credits: false }), true, true), Over::Next);
        assert_eq!(Companion::over(true, false, None, false, false), Over::Nothing);
        assert_eq!(Companion::over(false, false, None, false, true), Over::Nothing);
    }
}
