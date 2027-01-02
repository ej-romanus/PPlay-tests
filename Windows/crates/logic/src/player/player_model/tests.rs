//! What a film on the screen does when its player says something, and what the viewer does then. After Tests/PlayerModelTests.swift, without what is about
//! choosing between two players: here there is one. The clock is turned on by hand.

use super::stand_in::{StandIn, model_of, pass, until};
use super::*;
use crate::player::tracks::{KeptTracks, TrackLabel, TrackMarks};
use crate::player::look::PictureColours;
use crate::player::{FilmDevice, PlaybackSettings, Reach, use_device};
use pplay_base::Settings;
use std::rc::Rc;

fn item() -> PlayerItem { PlayerItem { start: 60.0, ..item_at("https://example.com/a.mkv") } }
fn item_at(link: &str) -> PlayerItem { PlayerItem::new(Url::parse(link).unwrap(), "A") }
fn time(at: f64, duration: f64, buffered: f64) -> PlayerEvent { PlayerEvent::Time { at, duration, buffered } }
fn nobody() -> Rc<TrackWishes> { TrackWishes::new(None, false) }
fn tracks(subtitles: Vec<PlayerTrack>) -> PlayerEvent { PlayerEvent::Tracks { audio: vec![], subtitles } }
fn track(id: i64, selected: bool, label: TrackLabel) -> PlayerTrack { PlayerTrack { id, name: label.language.clone(), selected, label, ..PlayerTrack::default() } }
fn speaks(language: &str) -> TrackLabel { TrackLabel::new(language, "") }
fn from_addon(language: &str, title: &str) -> TrackLabel {
    TrackLabel::marked(language, title, TrackMarks { is_added: true, addon: Some("Subs".into()), ..TrackMarks::default() })
}
fn failed(why: &str) -> Phase { Phase::Failed(why.into()) }

/// Closes its film in the end, as the page does.
struct Plays { model: Rc<PlayerModel>, player: Rc<StandIn> }
impl Drop for Plays { fn drop(&mut self) { self.model.close() } }
impl Plays {
    fn say(&self, event: PlayerEvent) { self.player.say(event) }
    fn phase(&self) -> Phase { self.model.phase.peek() }
    fn playing(&self) -> bool { self.model.choices.peek().playing }
    /// What the player was given the last time it opened the film.
    fn got(&self) -> PlayerChoices { self.player.last().1 }
    fn opened_at(&self) -> f64 { self.player.last().0 }
    fn reports(&self) -> Rc<RefCell<Vec<PlayerReport>>> {
        let all: Rc<RefCell<Vec<PlayerReport>>> = Rc::default();
        self.model.on_report.set({ let all = all.clone(); Rc::new(move |report| all.borrow_mut().push(report)) });
        all
    }
}
fn count(reports: &Rc<RefCell<Vec<PlayerReport>>>, what: &PlayerReport) -> usize { reports.borrow().iter().filter(|one| *one == what).count() }

fn begins_with(item: PlayerItem, wishes: Rc<TrackWishes>, patience: u64) -> Plays {
    let player = StandIn::new();
    let model = model_of(item, &player, wishes, Duration::from_millis(patience));
    Plays { model, player }
}
/// Its link was asked, and hasn't said anything.
fn opening(patience: u64) -> Plays {
    Settings::alone();
    let film = begins_with(item(), nobody(), patience);
    film.model.start();
    film
}
fn playing() -> Plays {
    let film = opening(10_000);
    film.say(PlayerEvent::Ready);
    film.say(time(60.0, 100.0, 80.0));
    film
}
/// At 80 of 1000 seconds.
fn in_the_middle() -> Plays {
    let film = opening(10_000);
    film.say(PlayerEvent::Ready);
    film.say(PlayerEvent::Picture);
    film.say(time(80.0, 1000.0, 90.0));
    film
}

/// Answers with this link, and counts how often it was asked.
fn renews(film: &Plays, fresh: Option<PlayerItem>, after: u64) -> Rc<Cell<u32>> {
    let asked: Rc<Cell<u32>> = Rc::default();
    film.model.on_renew.set({ let asked = asked.clone(); Rc::new(move || {
        asked.set(asked.get() + 1);
        let fresh = fresh.clone();
        Box::pin(async move { exec::millis(after).await; fresh })
    }) });
    asked
}
fn new_link() -> PlayerItem { item_at("https://example.com/new.mkv") }

// Subtitles behind something

/// The sheet with the tracks can open while the viewer still moves the lines, and either is enough to hide them.
#[test]
fn subtitles_hide_while_something_covers_them() {
    let film = playing();
    film.model.cover_subtitles(true);
    film.model.move_subtitles(true);
    film.model.cover_subtitles(false);
    film.model.move_subtitles(false);
    assert_eq!(film.player.hidden.all(), [true, true, true, false]);
}

#[test]
fn subtitles_stay_hidden_when_the_film_opens_again() {
    let film = playing();
    film.model.cover_subtitles(true);
    film.model.retry();
    film.say(PlayerEvent::Ready);
    assert_eq!(film.player.hidden.all(), [true, true]);
}

/// Makes a new player each time.
fn many() -> (Rc<PlayerModel>, Rc<RefCell<Vec<Rc<StandIn>>>>) {
    Settings::alone();
    let made: Rc<RefCell<Vec<Rc<StandIn>>>> = Rc::default();
    let make: MakePlayer = { let made = made.clone(); Rc::new(move || { let player = StandIn::new(); made.borrow_mut().push(player.clone()); player }) };
    (PlayerModel::new(item(), &FilmMaker::new(make, Rc::new(crate::player::NoTorrents)), nobody()), made)
}

/// The viewer still moves the lines, and the new player's own would stand beside the one that moves.
#[test]
fn subtitles_stay_hidden_while_they_are_moved_in_another_player() {
    let (model, made) = many();
    model.start();
    made.borrow()[0].say(PlayerEvent::Ready);
    model.move_subtitles(true);
    model.media_restarted();
    let second = made.borrow()[1].clone();
    second.say(PlayerEvent::Ready);
    assert_eq!(second.hidden.all(), [true]);
    model.move_subtitles(false);
    assert_eq!(second.hidden.all(), [true, false]);
    model.close();
}

#[test]
fn another_player_gets_the_same_place_and_choices() {
    let (model, made) = many();
    model.start();
    let first = made.borrow()[0].clone();
    first.say(PlayerEvent::Ready);
    first.say(time(75.0, 100.0, 80.0));
    model.set_speed(1.5);
    model.select_audio(2);
    model.select_subtitles(0);
    model.pause();
    let before = model.choices.peek();
    model.media_restarted();
    let second = made.borrow()[1].clone();
    assert!(first.closed.get() && second.places_opened() == [75.0]);
    let got = second.last().1;
    assert_eq!(got, PlayerChoices { playing: false, speed: 1.5, audio: Some(2), subtitles: Some(0), second_subtitles: Some(0), ..before });
    first.say(time(10.0, 20.0, 20.0));      // too late to count
    assert_eq!(model.time.peek(), 75.0);
    model.close();
}

// The end

#[test]
fn repeats_and_tells_nobody_that_it_ended() {
    let film = playing();
    let reports = film.reports();
    film.model.set_repeats(true);
    // Anywhere else it would be a lost connection.
    film.say(time(99.0, 100.0, 100.0));
    film.say(PlayerEvent::Ended);
    // It starts over only once the player has said that it stopped.
    assert!(film.player.seeks.is_empty());
    until(|| !film.player.seeks.is_empty());
    assert!(count(&reports, &PlayerReport::Ended) == 0 && film.player.seeks.last() == Some(0.0) && film.phase() == Phase::Ready);
    film.model.set_repeats(false);
    film.model.seek(99.0);
    film.say(PlayerEvent::Ended);
    assert_eq!(count(&reports, &PlayerReport::Ended), 1);
}

#[test]
fn the_sleep_timer_comes_before_repeating() {
    let film = playing();
    let reports = film.reports();
    film.model.set_repeats(true);
    film.model.may_repeat.set(Rc::new(|| false));
    film.say(time(99.0, 100.0, 100.0));
    film.say(PlayerEvent::Ended);
    assert!(count(&reports, &PlayerReport::Ended) == 1 && film.phase() == Phase::Ended);
}

#[test]
fn four_turns_are_none() {
    let film = playing();
    film.model.turn_picture();
    assert_eq!(film.model.turns.peek(), 1);
    for _ in 0..3 { film.model.turn_picture() }
    assert_eq!(film.model.turns.peek(), 0);
}

#[test]
fn opens_where_it_stopped() {
    let film = playing();
    assert_eq!(film.player.places_opened(), [60.0]);
    assert!(film.phase() == Phase::Ready && film.model.duration.peek() == 100.0 && !film.model.showing.peek());
    film.say(PlayerEvent::Picture);
    assert!(film.model.showing.peek());
}

#[test]
fn plays_again_from_the_start() {
    let film = playing();
    film.say(time(99.0, 100.0, 100.0));
    film.say(PlayerEvent::Paused(true));
    film.say(PlayerEvent::Ended);
    assert!(film.phase() == Phase::Ended && film.model.time.peek() == 100.0);
    film.model.toggle_play();
    assert!(film.player.seeks.all() == [0.0] && film.phase() == Phase::Ready);
}

#[test]
fn a_film_that_ended_does_not_start_by_itself_after_a_drag_back() {
    let film = playing();
    film.say(time(99.0, 100.0, 100.0));
    film.say(PlayerEvent::Ended);
    film.say(PlayerEvent::Paused(true));
    film.model.seek(50.0);
    assert!(film.phase() == Phase::Ready && film.model.paused.peek() && !film.playing());
}

#[test]
fn a_channel_that_ended_gets_a_new_connection() {
    Settings::alone();
    let film = begins_with(item_at("https://example.com/a.mkv"), nobody(), 10_000);
    film.model.start();
    film.say(PlayerEvent::Ready);
    film.say(time(30.0, 0.0, 30.0));
    film.say(PlayerEvent::Ended);
    assert_eq!(film.phase(), Phase::Ended);
    film.model.toggle_play();
    assert!(film.player.seeks.is_empty() && film.player.places_opened() == [0.0, 0.0] && film.got().playing);
}

// Links that run out

#[test]
fn a_link_that_ran_out_is_replaced_at_the_same_place() {
    let film = playing();
    let mut new = PlayerItem { start: 5.0, title: "Other words".into(), ..new_link() };
    new.headers.insert("Referer".into(), "x".into());
    let (asked, reports) = (renews(&film, Some(new.clone()), 0), film.reports());
    film.say(PlayerEvent::Picture);
    film.say(time(80.0, 100.0, 80.0));
    film.say(PlayerEvent::DecodesSlowly);
    assert!(film.model.notice.peek().is_some());
    film.say(PlayerEvent::Notice("Something else".into()));
    film.say(PlayerEvent::failed("Gone"));
    assert_eq!(film.phase(), Phase::Opening);
    until(|| film.player.opened() == 2);
    // It says that once for a film.
    film.say(PlayerEvent::DecodesSlowly);
    assert_eq!(film.model.notice.peek().as_deref(), Some("Something else"));
    assert!(film.player.link() == new.url.as_str() && film.opened_at() == 80.0);
    let now = film.model.item.peek();
    assert!(now.title == "A" && now.headers == new.headers);
    assert!(count(&reports, &PlayerReport::Failed) == 0 && asked.get() == 1);
    // The new one doesn't work either, so it isn't the link.
    film.say(PlayerEvent::Ready);
    film.say(PlayerEvent::Picture);
    film.say(PlayerEvent::failed("Gone"));
    until(|| film.phase() == failed("Gone"));
    assert_eq!(film.phase(), failed("Gone"));
    assert!(count(&reports, &PlayerReport::Failed) == 1 && asked.get() == 1);
}

#[test]
fn a_link_that_never_played_is_left_to_the_next_source() {
    let film = playing();
    let asked = renews(&film, None, 0);
    film.say(PlayerEvent::failed("Gone"));
    assert!(film.phase() == failed("Gone") && asked.get() == 0);
}

#[test]
fn without_a_new_link_the_old_one_is_tried_again() {
    let film = playing();
    let asked = renews(&film, None, 0);
    film.say(PlayerEvent::Picture);
    film.say(PlayerEvent::failed("Gone"));
    until(|| film.phase() == failed("Gone"));
    assert!(film.phase() == failed("Gone") && asked.get() == 1);
    film.model.retry();
    until(|| film.player.opened() == 2);
    assert!(film.player.opened() == 2 && film.player.link() == item().url.as_str());
}

#[test]
fn out_of_sight_it_waits_for_the_viewer() {
    let film = playing();
    let asked = renews(&film, Some(new_link()), 0);
    film.say(PlayerEvent::Picture);
    film.model.pause();
    film.model.left();
    film.say(PlayerEvent::failed("Gone"));
    assert!(film.phase() == failed("Gone") && asked.get() == 0);
    film.model.returned();
    until(|| film.player.opened() == 2);
    assert!(asked.get() == 1 && !film.got().playing);
}

/// The second time would throw away the link that the first one brings.
#[test]
fn trying_again_twice_still_gets_the_new_link() {
    let film = in_the_middle();
    let asked = renews(&film, Some(new_link()), 50);
    film.model.retry();
    film.model.retry();
    until(|| film.player.opened() == 2);
    assert!(asked.get() == 1 && film.player.link() == new_link().url.as_str());
    film.model.close();
    pass(0.1);
    assert_eq!(film.player.opened(), 2);
}

/// Seen on an iPad: a server said nothing for 40 seconds, and opening the film again twice took 18 seconds more.
#[test]
fn a_quiet_server_is_left_for_a_new_link_without_opening_the_film_again() {
    let film = in_the_middle();
    let asked: Rc<Cell<u32>> = Rc::default();
    film.model.on_renew.set({ let asked = asked.clone(); Rc::new(move || {
        asked.set(asked.get() + 1);
        let answer = (asked.get() > 1).then(new_link);
        Box::pin(async move { answer })
    }) });
    // The add-on can't be reached either.
    film.say(PlayerEvent::WantsLink);
    pass(0.05);
    assert!(asked.get() == 1 && film.player.renewed.is_empty());
    film.say(PlayerEvent::WantsLink);
    until(|| !film.player.renewed.is_empty());
    assert!(film.player.renewed.all() == [new_link().url] && film.player.opened() == 1 && film.phase() == Phase::Ready);
    // The link is new, so another one wouldn't help.
    film.say(PlayerEvent::WantsLink);
    pass(0.05);
    assert_eq!(asked.get(), 2);
    // If it has to be opened again after all, then there.
    film.say(PlayerEvent::LostTouch);
    until(|| film.player.opened() == 2);
    assert_eq!(film.player.link(), new_link().url.as_str());
}

/// Seen on an iPad: nothing came for 15 seconds, and then the same silent link was asked once more.
#[test]
fn a_link_that_is_silent_from_the_start_is_left_for_a_new_one() {
    let film = opening(10_000);
    renews(&film, Some(new_link()), 0);
    film.say(PlayerEvent::WantsLink);
    until(|| !film.player.renewed.is_empty());
    assert!(film.player.renewed.all() == [new_link().url] && film.player.opened() == 1);
    assert_eq!(film.model.item.peek().url, new_link().url);
}

/// Seen on an iPad: twice in an evening a link hung after 48 minutes.
#[test]
fn a_link_that_hangs_is_asked_again_a_few_times() {
    let film = in_the_middle();
    for time in 2..=3 {
        film.say(PlayerEvent::LostTouch);
        assert_eq!(film.phase(), Phase::Opening);
        until(|| film.player.opened() == time);
        assert!(film.player.opened() == time && film.opened_at() == 80.0);
    }
    // It got through, so the next time counts afresh.
    film.say(PlayerEvent::Ready);
    film.say(PlayerEvent::Picture);
    for time in 4..=5 {
        film.say(PlayerEvent::LostTouch);
        until(|| film.player.opened() == time);
    }
    assert_eq!(film.player.opened(), 5);
    // That was often enough.
    film.say(PlayerEvent::LostTouch);
    assert!(film.phase() == Phase::Failed(PlaybackFailure::silent()) && film.player.opened() == 5);
}

#[test]
fn a_film_that_lost_touch_goes_on_with_a_new_link() {
    let film = in_the_middle();
    renews(&film, Some(new_link()), 0);
    film.say(PlayerEvent::LostTouch);
    until(|| film.player.opened() == 2);
    assert!(film.player.link() == new_link().url.as_str() && film.opened_at() == 80.0 && !film.player.closed.get());
}

// Silent links

#[test]
fn a_silent_link_is_asked_once_more_and_then_says_so() {
    let film = opening(50);
    until(|| film.player.opened() == 2);
    assert!(film.player.opened() == 2 && film.phase() == Phase::Opening);
    until(|| film.phase() != Phase::Opening);
    assert!(film.phase() == Phase::Failed(PlaybackFailure::silent()) && film.player.opened() == 2);
    film.say(PlayerEvent::Ready);       // it came after all
    assert_eq!(film.phase(), Phase::Ready);
}

#[test]
fn a_link_without_a_word_gives_way_to_another_source() {
    let film = opening(50);
    let reports = film.reports();
    film.model.gives_way.set(Rc::new(|| true));
    until(|| film.phase() != Phase::Opening);
    assert!(film.phase() == Phase::Failed(PlaybackFailure::silent()) && count(&reports, &PlayerReport::Failed) == 1 && film.player.opened() == 1);
    // One that has said something keeps its time, and so does the last one there is.
    for (has_answered, gives_way) in [(true, true), (false, false)] {
        let film = opening(50);
        film.model.gives_way.set(Rc::new(move || gives_way));
        film.player.has_answered.set(has_answered);
        pass(0.15);
        assert_eq!(film.phase(), Phase::Opening);
    }
}

#[test]
fn a_slow_link_gets_one_new_connection() {
    let film = opening(50);
    film.player.has_answered.set(true);
    until(|| film.player.opened() == 2);
    // It is known to answer, so only the player says when it is over.
    pass(0.3);
    assert!(film.phase() == Phase::Opening && film.player.opened() == 2);
}

#[test]
fn a_player_is_left_alone_once_it_knows_the_film() {
    let film = opening(50);
    film.player.knows_tracks.set(true);
    pass(0.3);
    assert_eq!(film.player.opened(), 1);
    // And where it asks again by itself.
    let film = opening(50);
    film.player.has_answered.set(true);
    film.player.asks_again.set(true);
    pass(0.3);
    assert_eq!(film.player.opened(), 1);
}

#[test]
fn a_link_that_fails_once_is_opened_again() {
    let film = opening(10_000);
    film.say(PlayerEvent::failed(PlaybackFailure::not_opened()));
    assert!(film.player.opened() == 2 && film.phase() == Phase::Opening);
    film.say(PlayerEvent::failed(PlaybackFailure::not_opened()));
    assert_eq!(film.phase(), Phase::Failed(PlaybackFailure::not_opened()));
}

/// It opens without playing, and goes on from there.
#[test]
fn a_film_that_is_prepared_waits() {
    Settings::alone();
    let film = begins_with(item(), nobody(), 50);
    film.model.prepare();
    assert!(film.player.waits.get() && film.player.places_opened() == [60.0]);
    pass(1.0);
    assert_eq!(film.player.opened(), 1);
    film.say(PlayerEvent::Ready);
    film.model.start();
    assert!(!film.player.waits.get() && film.player.opened() == 1 && film.phase() == Phase::Ready);
    // One that failed meanwhile is asked again.
    let film = begins_with(item(), nobody(), 50);
    film.model.prepare();
    film.say(PlayerEvent::failed("Busy"));
    film.model.start();
    assert!(!film.player.waits.get() && film.player.opened() == 2 && film.phase() == Phase::Opening);
    // And one that nobody wants goes.
    let film = begins_with(item(), nobody(), 50);
    film.model.prepare();
    film.model.close();
    assert!(film.player.closed.get());
}

// Moving around

#[test]
fn never_seeks_past_the_ends() {
    let film = playing();
    film.model.seek(500.0);
    film.model.seek(-5.0);
    assert_eq!(film.player.seeks.all(), [100.0, 0.0]);
}

/// The timeline is there while a stream connects again, and so are the buttons of headphones.
#[test]
fn a_skip_while_the_film_opens_again_counts() {
    let film = playing();
    film.say(time(50.0, 100.0, 55.0));
    film.say(PlayerEvent::Ended);       // far from its end, so the connection broke
    assert!(film.phase() == Phase::Opening && film.player.opened() == 2);
    film.model.seek(80.0);
    film.model.skip(5.0);
    film.say(time(50.0, 100.0, 50.0));
    assert!(film.model.time.peek() == 85.0 && film.player.seeks.is_empty());
    film.say(PlayerEvent::Ready);
    assert!(film.player.seeks.all() == [85.0] && film.model.time.peek() == 85.0);
}

#[test]
fn a_skip_before_a_film_is_known_is_not_one() {
    let film = opening(10_000);
    film.model.skip(10.0);
    film.say(PlayerEvent::Ready);
    assert!(film.player.seeks.is_empty());
}

/// Nothing was asked to open yet, so it opens there at once.
#[test]
fn a_skip_before_the_new_connection_opens_there() {
    let film = opening(10_000);
    let asked = renews(&film, Some(item()), 100);
    film.say(PlayerEvent::Ready);
    film.say(PlayerEvent::Picture);
    film.say(time(50.0, 100.0, 55.0));
    film.say(PlayerEvent::failed("Gone"));
    until(|| asked.get() == 1);
    film.model.seek(20.0);
    until(|| film.player.opened() == 2);
    film.say(PlayerEvent::Ready);
    assert!(film.opened_at() == 20.0 && film.player.seeks.is_empty());
}

/// Someone drags to a place where the server hangs, and takes another source or closes the film.
#[test]
fn a_jump_is_known_before_it_lands() {
    let film = in_the_middle();
    let reports = film.reports();
    let places = || -> Vec<f64> { reports.borrow().iter().filter_map(|one| if let PlayerReport::Moved { to, .. } = one { Some(*to) } else { None }).collect() };
    film.model.drag(900.0, false);
    assert!(places() == [900.0] && film.player.seeks.all() == [900.0]);
    // Also while the film opens again.
    film.model.retry();
    assert_eq!(film.phase(), Phase::Opening);
    film.model.skip(-100.0);
    assert_eq!(places(), [900.0, 800.0]);
}

/// Who hears of a jump can skip what is there at once, and that counts.
#[test]
fn a_jump_into_a_part_that_is_skipped_ends_behind_it() {
    let film = in_the_middle();
    let me = Rc::downgrade(&film.model);
    film.model.on_report.set(Rc::new(move |report| if let (PlayerReport::Moved { to: 500.0, .. }, Some(model)) = (report, me.upgrade()) { model.seek(560.0) }));
    film.model.seek(500.0);
    assert!(film.model.time.peek() == 560.0 && film.player.seeks.all() == [500.0, 560.0]);
}

/// The film may land up to five seconds before the place, and while it is paused nothing else says so.
#[test]
fn a_paused_film_says_where_it_landed() {
    let film = in_the_middle();
    film.model.pause();
    film.model.skip(100.0);
    film.say(PlayerEvent::Picture);
    film.say(time(176.0, 1000.0, 200.0));
    assert_eq!(film.model.time.peek(), 176.0);
    // While it plays, quick skips go on from where the last one was sent.
    film.model.play();
    film.model.skip(-10.0);
    film.say(PlayerEvent::Picture);
    film.say(time(161.0, 1000.0, 200.0));
    assert_eq!(film.model.time.peek(), 166.0);
}

// Failures

/// Whether the screen was told to stay on.
#[derive(Default)]
struct Lamp(Cell<bool>);
impl FilmDevice for Lamp { fn stay_awake(&self, on: bool) { self.0.set(on) } }

#[test]
fn tries_again_where_it_failed() {
    let lamp: &'static Lamp = Box::leak(Box::default());
    use_device(lamp);
    let film = playing();
    film.say(time(70.0, 100.0, 80.0));
    assert!(lamp.0.get());
    film.say(PlayerEvent::failed("Gone"));
    assert_eq!(film.phase(), failed("Gone"));
    assert!(!lamp.0.get(), "there is nothing left to keep the screen on for");
    assert!(!film.model.server_is_unknown.peek());
    film.model.retry();
    assert!(film.phase() == Phase::Opening && film.opened_at() == 70.0);
}

#[test]
fn the_play_key_tries_again_after_a_failure() {
    let film = playing();
    film.say(PlayerEvent::failed("Gone"));
    film.model.hold();          // such as when headphones are taken out
    film.model.toggle_play();
    assert!(film.phase() == Phase::Opening && !film.model.paused.peek() && film.got().playing);
}

#[test]
fn nothing_is_tried_again_out_of_sight() {
    let film = playing();
    film.say(PlayerEvent::failed("Gone"));
    film.model.left();
    film.model.toggle_play();
    assert_eq!(film.player.opened(), 1);
}

#[test]
fn a_lost_connection_is_not_the_end() {
    let film = playing();
    let saved: Rc<RefCell<Vec<f64>>> = Rc::default();
    film.model.on_progress.set({ let saved = saved.clone(); Rc::new(move |place, _| saved.borrow_mut().push(place)) });
    film.say(time(70.0, 100.0, 70.0));
    film.say(PlayerEvent::Paused(true));        // players do that at the end
    film.say(PlayerEvent::Ended);
    assert!(film.phase() == Phase::Opening && !film.model.paused.peek() && film.opened_at() == 70.0 && film.got().playing);
    // Once more at the same place, and it is up to the viewer.
    film.say(PlayerEvent::Ready);
    film.say(time(71.0, 100.0, 71.0));
    film.say(PlayerEvent::Ended);
    assert!(film.phase() == Phase::Failed(PlaybackFailure::cut_off()) && film.player.opened() == 2);
    assert!(saved.borrow().iter().all(|place| *place < 100.0));
    film.model.retry();
    assert_eq!(film.opened_at(), 71.0);
}

#[test]
fn asks_before_an_unknown_server() {
    let film = playing();
    film.say(PlayerEvent::Failed { reason: "Who?".into(), unknown_server: true });
    assert!(film.model.server_is_unknown.peek());
    film.model.play_from_unknown_server();
    assert!(!film.model.server_is_unknown.peek() && film.got().trusts_server);
}

// Out of sight

#[test]
fn pausing_while_opening_counts() {
    let film = opening(10_000);
    film.player.is_quiet.set(true);
    film.model.toggle_play();
    assert!(film.model.paused.peek() && !film.playing());
    film.model.toggle_play();
    assert!(!film.model.paused.peek() && film.playing());
}

#[test]
fn nothing_starts_out_of_sight() {
    let film = opening(10_000);
    film.model.left();
    assert!(!film.playing());
    film.say(PlayerEvent::Ready);
    assert!(film.model.paused.peek());
    film.model.returned();
    assert!(film.playing() && !film.model.paused.peek());
}

#[test]
fn what_was_paused_stays_paused_on_return() {
    let film = opening(10_000);
    film.model.pause();
    film.model.left();
    film.say(PlayerEvent::Ready);
    film.model.returned();
    assert!(!film.playing() && film.model.paused.peek());
}

/// The link broke while the computer slept.
#[test]
fn a_link_that_is_lost_out_of_sight_waits_for_the_viewer() {
    let film = in_the_middle();
    film.model.left();
    film.say(PlayerEvent::LostTouch);
    pass(0.05);
    assert!(film.player.opened() == 1 && film.phase() == Phase::Opening);
    film.model.returned();
    until(|| film.player.opened() == 2);
    assert!(film.opened_at() == 80.0 && film.got().playing);
    // Closed meanwhile, it stays closed.
    film.say(PlayerEvent::Ready);
    film.model.left();
    film.say(PlayerEvent::LostTouch);
    film.model.close();
    film.model.returned();
    pass(0.05);
    assert!(film.player.opened() == 2 && film.player.closed.get());
}

/// The app may be ended before anybody returns, and the account hears of the place when a film pauses.
#[test]
fn a_film_that_waits_for_the_viewer_tells_where_it_stopped() {
    let film = in_the_middle();
    let (reports, kept) = (film.reports(), Rc::<RefCell<Vec<f64>>>::default());
    film.model.on_progress.set({ let kept = kept.clone(); Rc::new(move |place, _| kept.borrow_mut().push(place)) });
    film.model.left();
    film.say(PlayerEvent::LostTouch);
    assert!(*reports.borrow() == [PlayerReport::Paused(true)] && *kept.borrow() == [80.0] && film.model.paused.peek());
    film.model.returned();
    until(|| film.player.opened() == 2);
    assert!(reports.borrow().last() == Some(&PlayerReport::Paused(false)) && !film.model.paused.peek() && film.got().playing);
}

/// It opened when the app was left, and its link failed while nobody looked.
#[test]
fn a_film_that_failed_out_of_sight_plays_on_return() {
    let film = in_the_middle();
    renews(&film, Some(new_link()), 0);
    film.say(PlayerEvent::Ended);       // far too early, so it opens again
    assert_eq!(film.player.opened(), 2);
    film.model.left();
    assert!(!film.playing());
    film.say(PlayerEvent::failed("x"));
    film.model.returned();
    until(|| film.player.opened() == 3);
    assert!(film.player.opened() == 3 && film.got().playing);
}

/// It was opening when the computer went to sleep, and Windows started its graphics afresh meanwhile.
#[test]
fn a_film_that_waits_for_the_viewer_still_plays_after_windows_restarts_its_media() {
    let (model, _) = many();
    model.start();
    model.left();
    assert!(!model.choices.peek().playing);
    model.media_restarted();
    assert!(!model.choices.peek().playing);
    model.returned();
    assert!(model.choices.peek().playing);
    model.close();
}

// Subtitles

#[test]
fn a_key_turns_on_subtitles_that_the_viewer_can_read() {
    let film = playing();
    let of_the_film = |languages: &[&str]| tracks(languages.iter().enumerate().map(|(place, one)| track(place as i64 + 1, false, speaks(one))).collect());
    let theirs = PlaybackSettings::subtitles();
    film.say(of_the_film(&["ar", "bg", &theirs]));
    assert_eq!(film.model.readable_subtitles().map(|one| one.id), Some(3));
    film.say(of_the_film(&["ar", "bg"]));
    assert!(film.model.readable_subtitles().is_none());
}

#[test]
fn subtitles_stay_moved_in_the_next_episode() {
    Settings::alone();
    let opens = |label: TrackLabel| {
        let film = begins_with(item(), TrackWishes::new(Some("tt1"), false), 10_000);
        film.model.start();
        film.say(PlayerEvent::Ready);
        film.say(tracks(vec![track(1, true, label)]));
        film
    };
    let first = opens(from_addon("en", "One"));
    first.model.set_subtitle_delay(1.0);
    first.model.set_subtitle_delay(1.5);
    drop(first);
    assert_eq!(KeptTracks::of("tt1").delay.map(|delay| delay.seconds), Some(1.5));
    assert_eq!(opens(speaks("en")).model.choices.peek().subtitle_delay, 0.0, "the film's own don't need it");
    let second = opens(from_addon("en", "Two"));
    assert!(second.model.choices.peek().subtitle_delay == 1.5 && second.player.delays.all() == [1.5]);
    second.say(tracks(vec![track(2, true, speaks("fr"))]));
    assert_eq!(second.model.choices.peek().subtitle_delay, 0.0);
    second.model.set_subtitle_delay(0.0);
    drop(second);
    assert!(KeptTracks::of("tt1").delay.is_none());
}

#[test]
fn added_subtitles_come_last_and_are_shown() {
    let film = playing();
    let file = std::env::temp_dir().join(format!("Mine {}.srt", std::process::id()));
    std::fs::write(&file, "1\n00:00:01,000 --> 00:00:02,000\nHello\n").unwrap();
    film.say(tracks(vec![track(1, true, speaks("en")), track(2, false, speaks("fr"))]));
    film.model.add_subtitles_from(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(film.player.added_subtitles.all(), [file.file_stem().unwrap().to_string_lossy()]);
    assert_eq!(film.player.chosen_subtitles.all(), [3]);
    film.say(PlayerEvent::failed("Oops"));
    film.model.retry();
    assert!(film.got().subtitles == Some(3) && film.got().added_subtitles.len() == 1);
    // The viewer's file may be gone by then, and the player has a copy.
    assert!(film.got().added_subtitles[0].url.to_file_path().unwrap().exists());
}

/// A file can be dropped onto the window at any moment.
#[test]
fn subtitles_added_while_the_film_opens_are_shown_once_its_own_are_known() {
    let file = "https://example.com/mine.srt";
    let mine = |id| track(id, false, TrackLabel::marked("", "mine", TrackMarks { is_added: true, ..TrackMarks::default() }));
    let film = opening(10_000);
    let own = || tracks((1..=3).map(|id| track(id, id == 1, speaks(""))).chain([mine(4)]).collect());
    assert!(film.model.add_subtitles_at(file));
    assert!(film.player.added_subtitles.all() == ["mine"] && film.player.chosen_subtitles.is_empty());
    film.say(own());
    film.say(PlayerEvent::Ready);
    assert!(film.player.chosen_subtitles.all() == [4] && film.model.choices.peek().subtitles == Some(4));
    // Only once.
    film.model.select_subtitles(1);
    film.say(own());
    assert_eq!(film.player.chosen_subtitles.all(), [4, 1]);
    // Without any of its own, and with subtitles turned off before they are known.
    for is_off in [false, true] {
        let film = opening(10_000);
        assert!(film.model.add_subtitles_at(file));
        if is_off { film.model.select_subtitles(0) }
        film.say(tracks(vec![mine(1)]));
        assert_eq!(film.player.chosen_subtitles.all(), [if is_off { 0 } else { 1 }]);
    }
}

fn languages(all: &[&str], selected: i64, second: i64) -> PlayerEvent {
    tracks((1..).zip(all).map(|(id, one)| PlayerTrack { is_second: id == second, ..track(id, id == selected, speaks(one)) }).collect())
}

/// A player can list them in another way once it knows more.
#[test]
fn picked_subtitles_keep_their_new_number_when_the_film_opens_again() {
    let film = in_the_middle();
    film.say(languages(&["en", "en", "fr", "de"], 0, 0));
    film.model.select_subtitles(3);
    film.model.select_second_subtitles(4);
    film.say(languages(&["en", "fr", "de"], 2, 3));
    film.model.retry();
    assert!(film.got().subtitles == Some(2) && film.got().second_subtitles == Some(3));
}

/// The sound is off, so the film shows subtitles that weren't chosen. They come back after it had to be opened again.
#[test]
fn lent_subtitles_come_back_when_the_film_opens_again() {
    Settings::alone();
    let film = begins_with(item(), TrackWishes::new(Some("tt1"), false), 10_000);
    film.model.start();
    film.say(PlayerEvent::Ready);
    film.say(PlayerEvent::Picture);
    let theirs = film.model.wishes.now().subtitles;
    let own = || languages(&[&theirs], 0, 0);
    film.say(own());
    assert!(film.model.lend_subtitles() && film.player.chosen_subtitles.all() == [1]);
    film.model.retry();
    film.say(PlayerEvent::Ready);
    film.say(own());
    assert_eq!(film.player.chosen_subtitles.all(), [1, 1]);
    film.model.take_subtitles_back();
    assert_eq!(film.player.chosen_subtitles.all(), [1, 1, 0]);
    // Taken back while it opened, they stay away.
    film.model.lend_subtitles();
    film.model.retry();
    film.model.take_subtitles_back();
    film.say(PlayerEvent::Ready);
    film.say(own());
    assert_eq!(film.player.chosen_subtitles.all(), [1, 1, 0, 1]);
}

/// Another source of the same film gets the files that the viewer brought along.
#[test]
fn files_of_the_viewer_are_handed_on() {
    let film = in_the_middle();
    let added: Rc<RefCell<Vec<String>>> = Rc::default();
    film.model.on_add.set({ let added = added.clone(); Rc::new(move |file: PlayerSubtitle| added.borrow_mut().push(file.url.to_string())) });
    assert!(film.model.add_subtitles_at("https://example.com/a.srt"));
    film.model.offer(vec![PlayerSubtitle { url: Url::parse("https://example.com/b.srt").unwrap(), title: String::new(), language: "en".into(), addon: Some("x".into()) }]);
    assert_eq!(*added.borrow(), ["https://example.com/a.srt"]);
}

/// The list of all titles is read and written for it, and the next episode is prepared again.
#[test]
fn a_slider_is_written_down_once_it_rests() {
    Settings::alone();
    let (wishes, writes) = (TrackWishes::new(Some("tt1"), false), Rc::<Cell<u32>>::default());
    wishes.set_on_keep({ let writes = writes.clone(); move || writes.set(writes.get() + 1) });
    let film = begins_with(item(), wishes.clone(), 10_000);
    film.model.start();
    film.say(PlayerEvent::Ready);
    let look = |brightness| PictureLook { colours: PictureColours { brightness, ..PictureColours::default() }, ..PictureLook::default() };
    let kept = || KeptTracks::of("tt1").picture;
    for step in 1..=20 { film.model.set_picture(look(step)) }
    assert!(film.player.pictures.len() == 20 && film.player.pictures.last() == Some(look(20)));
    // It counts at once for whoever asks, and is only not in the list yet.
    assert!(writes.get() == 0 && wishes.now().kept.picture == Some(look(20)) && kept().is_none());
    until(|| writes.get() == 1);
    assert!(writes.get() == 1 && kept() == Some(look(20)));
    // What is chosen meanwhile doesn't take it along or lose it.
    film.model.set_picture(look(30));
    wishes.keep_sound(speaks("fr"));
    assert_eq!(kept(), Some(look(30)));
    // Forgotten is forgotten.
    film.model.set_picture(look(40));
    wishes.forget(|kept| *kept = KeptTracks::default());
    pass(0.6);
    assert!(KeptTracks::of("tt1") == KeptTracks::default());
    // Closing doesn't wait for it.
    film.model.set_picture(look(50));
    film.model.close();
    assert_eq!(kept(), Some(look(50)));
}

// What it tells

#[test]
fn saves_when_paused_and_closed() {
    let film = playing();
    let saved: Rc<RefCell<Vec<f64>>> = Rc::default();
    film.model.on_progress.set({ let saved = saved.clone(); Rc::new(move |place, _| saved.borrow_mut().push(place)) });
    film.say(PlayerEvent::Paused(true));
    film.model.close();
    assert!(*saved.borrow() == [60.0, 60.0] && film.player.closed.get());
    film.model.close();
    assert_eq!(saved.borrow().len(), 2, "once is enough");
}

#[test]
fn reports_what_happens() {
    Settings::alone();
    let film = begins_with(item(), nobody(), 10_000);
    let reports = film.reports();
    film.model.start();
    film.say(time(0.0, 100.0, 0.0));        // not from where the film starts
    film.say(PlayerEvent::Ready);
    film.say(time(60.0, 100.0, 80.0));
    film.model.seek(96.0);
    film.say(time(61.0, 100.0, 80.0));      // from before the skip
    film.say(time(99.0, 100.0, 100.0));
    film.say(PlayerEvent::Paused(true));
    film.say(PlayerEvent::Ended);
    film.model.close();
    let moved = |to| PlayerReport::Moved { to, of: 100.0 };
    assert_eq!(*reports.borrow(), [PlayerReport::Paused(false), moved(60.0), moved(96.0), moved(96.0), moved(96.0), PlayerReport::Paused(true), PlayerReport::Ended]);
}

// Without internet

#[test]
fn a_film_waits_for_the_connection_and_goes_on_by_itself() {
    let film = playing();
    film.model.set_offline(true);
    assert!(film.model.waits_for_internet());
    film.say(PlayerEvent::Waiting(true));
    film.say(PlayerEvent::failed(PlaybackFailure::not_opened()));
    assert!(film.phase() == Phase::Failed(PlaybackFailure::offline()) && film.player.opened() == 1);
    film.model.set_offline(false);
    until(|| film.player.opened() == 2);
    assert!(film.player.places_opened() == [60.0, 60.0] && film.phase() == Phase::Opening && film.got().playing);
    // One that was paused stays so, and one on this computer doesn't mind.
    film.say(PlayerEvent::Ready);
    film.model.pause();
    film.model.set_offline(true);
    film.say(PlayerEvent::failed(PlaybackFailure::not_opened()));
    film.model.set_offline(false);
    until(|| film.player.opened() == 3);
    assert!(film.player.opened() == 3 && !film.got().playing);
    let own = begins_with(item_at("file:///a.mkv"), nobody(), 10_000);
    own.model.set_offline(true);
    assert!(!own.model.waits_for_internet());
}

/// To open it again would leave the television, or throw away what is on its way.
#[test]
fn a_connection_that_is_back_leaves_the_film_where_it_plays() {
    for is_on_television in [true, false] {
        let film = in_the_middle();
        if is_on_television { film.say(PlayerEvent::Television(true)) } else { film.player.asks_again.set(true) }
        film.model.set_offline(true);
        film.say(PlayerEvent::Waiting(true));
        pass(0.4);
        assert!(film.model.buffering.peek());
        film.model.set_offline(false);
        pass(1.3);
        assert_eq!(film.player.opened(), 1);
    }
}

/// Counts how often it was asked, and answers what it is told to.
#[derive(Default)]
struct Internet { is_there: Cell<bool>, asked: Cell<u32> }
fn reaches(film: &Plays, is_there: bool) -> Rc<Internet> {
    let internet = Rc::new(Internet { is_there: Cell::new(is_there), ..Internet::default() });
    film.model.reaches.set({ let internet = internet.clone(); Rc::new(move || {
        internet.asked.set(internet.asked.get() + 1);
        let answer = internet.is_there.get();
        Box::pin(async move { answer })
    }) });
    internet
}

#[test]
fn without_internet_a_film_waits_and_opens_by_itself() {
    let film = opening(80);
    let (internet, reports) = (reaches(&film, false), film.reports());
    film.say(PlayerEvent::WantsLink);
    until(|| film.model.waits_for_internet());
    assert_eq!(film.phase(), Phase::Failed(PlaybackFailure::no_internet()));
    assert_eq!(reports.borrow().last(), Some(&PlayerReport::Failed));
    let opened = film.player.opened();
    film.say(PlayerEvent::failed(PlaybackFailure::not_opened()));       // which is no news
    assert!(film.phase() == Phase::Failed(PlaybackFailure::no_internet()) && film.model.waits_for_internet());
    until(|| internet.asked.get() > 3);
    assert_eq!(film.player.opened(), opened);
    internet.is_there.set(true);
    until(|| film.phase() == Phase::Opening);
    assert!(!film.model.waits_for_internet() && film.phase() == Phase::Opening);
    assert!(film.player.opened() == opened + 1 && film.opened_at() == 60.0);
}

#[test]
fn a_source_is_only_to_blame_when_the_internet_is_there() {
    let film = opening(50);
    let internet = reaches(&film, true);
    film.say(PlayerEvent::WantsLink);
    until(|| film.phase() != Phase::Opening);
    assert!(film.phase() == Phase::Failed(PlaybackFailure::silent()) && !film.model.waits_for_internet() && internet.asked.get() >= 1);
}

#[test]
fn a_film_that_played_waits_for_the_internet_where_it_was() {
    let film = opening(80);
    let internet = reaches(&film, false);
    film.say(PlayerEvent::Ready);
    film.say(PlayerEvent::Picture);
    film.say(time(50.0, 100.0, 55.0));
    film.say(PlayerEvent::failed("Gone"));
    until(|| film.model.waits_for_internet());
    assert_eq!(film.phase(), Phase::Failed(PlaybackFailure::no_internet()));
    internet.is_there.set(true);
    until(|| film.player.opened() == 2);
    assert_eq!(film.player.places_opened(), [60.0, 50.0]);
}

#[test]
fn nothing_opens_out_of_sight_once_the_internet_is_back() {
    let film = opening(80);
    let internet = reaches(&film, false);
    film.say(PlayerEvent::failed("Gone"));
    until(|| film.model.waits_for_internet());
    let opened = film.player.opened();
    film.model.left();
    internet.is_there.set(true);
    pass(0.2);
    assert_eq!(film.player.opened(), opened);
    film.model.returned();
    until(|| film.player.opened() > opened);
    assert_eq!(film.player.opened(), opened + 1);
}

#[test]
fn only_films_from_the_internet_need_it() {
    let needs = |link: &str| Reach::is_needed(&Url::parse(link).unwrap());
    assert!(needs("https://cdn.example.com/a.mkv") && needs("https://a-b.example/a"));
    for link in ["http://127.0.0.1:1234/a", "http://192.168.1.20/a.mkv", "http://nas.local/a", "http://nas:8096/a", "http://[fd00::1]/a.mkv", "file:///a.mkv"] {
        assert!(!needs(link), "{link}") }
}

// Streams that stall

#[test]
fn a_film_stays_open_while_its_player_asks_again_by_itself() {
    let film = in_the_middle();
    film.say(time(80.0, 100.0, 80.0));
    film.player.asks_again.set(true);
    film.say(PlayerEvent::Waiting(true));
    pass(Stall::PATIENCE + 3.0);
    assert!(film.player.opened() == 1 && film.phase() == Phase::Ready);
    assert!(film.model.notice.peek().is_some(), "The viewer hears what it waits for");
    // It has given up.
    film.player.asks_again.set(false);
    pass(10.0);
    assert_eq!(film.player.opened(), 2);
}

// Televisions

#[test]
fn a_film_opens_again_for_a_television_and_stays_open_afterwards() {
    let film = playing();
    film.say(time(75.0, 100.0, 80.0));
    film.model.set_air_play(Some("Living Room"));
    assert!(film.opened_at() == 75.0 && film.got().air_plays && film.model.television_problem.peek().is_none());
    film.say(PlayerEvent::Television(true));
    assert!(film.model.on_television.peek());
    // Back on this computer the film stays where it is.
    film.say(PlayerEvent::Television(false));
    film.model.set_air_play(None);
    assert!(!film.model.on_television.peek() && film.player.opened() == 2);
}

#[test]
fn opens_again_only_when_the_television_cannot_reach_it() {
    for reaches in [true, false] {
        let film = playing();
        film.player.reaches_television.set(reaches);
        film.model.set_air_play(Some("Living Room"));
        assert_eq!(film.player.opened(), if reaches { 1 } else { 2 });
    }
    let film = playing();
    film.player.stays_from_television.set(true);
    film.model.set_air_play(Some("Living Room"));
    assert!(film.player.opened() == 1 && film.model.television_problem.peek() == Some(TelevisionProblem::OnlySound));
}

/// Or a film that is made for the television in the middle would still be made for this computer.
#[test]
fn the_player_hears_that_a_television_was_chosen() {
    let film = playing();
    film.player.reaches_television.set(true);
    for name in [Some("Living Room"), Some("Bedroom"), None] { film.model.set_air_play(name) }
    assert!(film.player.air_plays.all() == [true, false] && film.player.opened() == 1);
}

/// The second one may take what the first couldn't.
#[test]
fn goes_straight_from_one_television_to_another() {
    for reaches in [true, false] {
        let film = playing();
        film.model.set_air_play(Some("Living Room"));
        film.say(PlayerEvent::Ready);
        let opened = film.player.opened();
        film.player.reaches_television.set(reaches);
        film.model.set_air_play(Some("Living Room"));
        assert!(film.player.changes.get() == 0 && film.player.opened() == opened);
        film.model.set_air_play(Some("Bedroom"));
        assert!(film.player.changes.get() == 1 && film.player.opened() == if reaches { opened } else { opened + 1 } && film.got().air_plays);
    }
}

#[test]
fn offers_another_version_while_the_television_has_the_film() {
    let film = playing();
    film.say(PlayerEvent::Television(true));
    film.say(PlayerEvent::TelevisionWays(TelevisionWays { simpler: true, ..TelevisionWays::default() }));
    assert!(film.model.television_ways.peek().simpler);
    film.model.try_television(true);
    assert_eq!(film.player.simpler.all(), [true]);
    film.say(PlayerEvent::Television(false));
    assert_eq!(film.model.television_ways.peek(), TelevisionWays::default());
}

/// The next episode begins on the television by itself, so its media key works too.
#[test]
fn the_next_episode_can_begin_on_the_television() {
    let film = playing();
    film.say(PlayerEvent::Television(true));
    film.model.left();
    assert!(SystemPlayback::can_go_on(&film.model));
    film.say(PlayerEvent::Television(false));
    assert!(!SystemPlayback::can_go_on(&film.model));
}

#[test]
fn a_film_that_a_television_cannot_play_stays_open_here() {
    for problem in [TelevisionProblem::Unreachable, TelevisionProblem::Refused] {
        let film = playing();
        film.model.set_air_play(Some("Living Room"));
        let opened = film.player.opened();
        film.say(PlayerEvent::LeavesTelevision(problem));
        assert!(film.player.opened() == opened && film.model.television_problem.peek() == Some(problem));
    }
}

/// Nobody could read it while the computer was locked.
#[test]
fn says_why_the_film_is_back_once_somebody_looks() {
    let film = playing();
    film.model.set_air_play(Some("Living Room"));
    film.say(PlayerEvent::Ready);
    film.model.left();
    film.say(PlayerEvent::LeavesTelevision(TelevisionProblem::Refused));
    assert!(film.model.television_problem.peek().is_none());
    film.model.returned();
    assert_eq!(film.model.television_problem.peek(), Some(TelevisionProblem::Refused));
}

#[test]
fn an_ended_film_plays_again_on_the_television() {
    let film = playing();
    film.say(time(99.0, 100.0, 100.0));
    film.say(PlayerEvent::Ended);
    film.model.set_air_play(Some("Living Room"));
    assert_eq!(film.player.opened(), 1);
    film.model.play();
    assert!(film.player.opened() == 2 && film.opened_at() == 0.0 && film.got().playing && film.got().air_plays);
}

#[test]
fn the_small_window_stays_open_when_a_television_is_chosen() {
    let film = playing();
    film.model.toggle_small_window();
    film.model.left();
    film.model.set_air_play(Some("Living Room"));
    assert!(film.player.opened() == 1 && film.playing());
    film.model.returned();
    assert_eq!(film.player.opened(), 2);
}

#[test]
fn a_film_on_its_way_to_a_television_starts_with_the_computer_locked() {
    let film = opening(10_000);
    film.model.set_air_play(Some("Living Room"));
    film.model.left();
    assert!(film.playing() && film.got().playing);
}

/// Somebody still watches there.
#[test]
fn a_link_that_is_lost_on_a_television_is_asked_again_at_once() {
    let film = in_the_middle();
    film.model.set_air_play(Some("TV"));
    let before = film.player.opened();
    film.say(PlayerEvent::Ready);
    film.say(PlayerEvent::Picture);
    film.say(PlayerEvent::Television(true));
    film.model.left();
    // The player lets go of the television before it says why.
    film.say(PlayerEvent::Television(false));
    film.say(PlayerEvent::LostTouch);
    until(|| film.player.opened() == before + 1);
    assert!(film.player.opened() == before + 1 && film.got().playing);
}

/// The line was down for longer than two tries.
#[test]
fn tries_out_of_sight_do_not_cost_the_film() {
    let film = in_the_middle();
    film.model.set_air_play(Some("TV"));
    film.say(PlayerEvent::Ready);
    film.say(PlayerEvent::Picture);
    let before = film.player.opened();
    film.model.left();
    for time in 1..=2 {
        film.say(PlayerEvent::LostTouch);
        until(|| film.player.opened() == before + time);
    }
    film.say(PlayerEvent::LostTouch);
    pass(0.05);
    assert!(film.player.opened() == before + 2 && film.phase() == Phase::Opening);
    film.model.returned();
    until(|| film.player.opened() == before + 3);
    assert!(film.player.opened() == before + 3 && film.got().playing);
}
