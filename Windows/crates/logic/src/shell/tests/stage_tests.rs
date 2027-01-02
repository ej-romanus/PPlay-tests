//! From Play to the film, with a made-up account and player.

use crate::core::tests::world::{sign_in, with_core};
use crate::core::{AccountState, Core, Url};
use crate::player::player_model::stand_in::StandIn;
use crate::player::sleep::SleepChoice;
use crate::player::touch::Loop;
use crate::player::{FilmMaker, NoTorrents, PlayerModel, PlayerBackend, PlayerReport, PlayerSubtitle, use_films};
use crate::queue::FilmQueue;
use crate::shell::{ChoiceWishes, FilmAhead, Left, Manner, Play, PlayWishes, Showing, Stage, Step, TitleRef};
use crate::title::{KeptSources, SourceAim, SourceChooser, SourceTaste};
use pplay_base::exec::{millis, yield_now};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

fn film(id: &str) -> TitleRef { TitleRef { video: Some(id.into()), ..TitleRef::new("movie", id, &format!("Film {id}")) } }
fn episode() -> TitleRef { TitleRef { video: Some("s2:1:1".into()), ..TitleRef::new("series", "s2", "Series s2") } }

fn is_asking(showing: &Showing) -> bool { showing.step.peek_with(|step| matches!(step, Step::Asking)) }

/// Players that only note what they are asked. A queue that nobody else has.
fn stage() -> Rc<Stage> {
    use_films(FilmMaker::new(Rc::new(|| StandIn::new() as Rc<dyn PlayerBackend>), Rc::new(NoTorrents)));
    let queue: &'static FilmQueue = Box::leak(Box::new(FilmQueue::new()));
    Rc::new(Stage::with(FilmAhead::new(), queue))
}

fn play(stage: &Stage, title: &TitleRef, core: &'static Core) -> Rc<Showing> {
    stage.play(title, PlayWishes::default(), core);
    stage.showing.peek().expect("it shows something")
}

async fn until(what: &str, is_so: impl Fn() -> bool) {
    for _ in 0..500 { if is_so() { return } millis(10).await }
    panic!("never: {what}")
}

/// The next thing that plays after this one.
async fn played(showing: &Showing, after: Option<u64>) -> Rc<Play> {
    for _ in 0..500 {
        if let Step::Playing(play) = showing.step.peek() && Some(play.id) != after { return play }
        showing.look();
        millis(10).await;
    }
    panic!("It didn't start")
}

fn link(play: &Play) -> String { play.item.url.to_string() }
fn file(play: &Play) -> Option<i64> { play.item.magnet.as_ref().and_then(|magnet| magnet.file) }
fn report(play: &Play, to: f64, of: f64) { play.on_report.as_ref().unwrap()(PlayerReport::Moved { to, of }) }
fn subtitles() -> PlayerSubtitle { PlayerSubtitle { url: Url::parse("file:///tmp/a.srt").unwrap(), title: "a".into(), language: String::new(), addon: None } }
fn queued(queue: &FilmQueue) -> Vec<String> { queue.films().iter().map(|film| film.id.clone()).collect() }

#[test]
fn a_film_waits_for_the_addons_of_an_account_that_signs_in() {
    with_core(async |core, _| {
        let stage = stage();
        let showing = play(&stage, &film("f1"), core);
        core.settle().await;
        core.account.update(|account| account.state = AccountState::SigningIn);
        showing.look();
        millis(200).await;
        assert!(is_asking(&showing));

        sign_in(core).await;
        showing.look();
        assert_eq!(link(&*played(&showing, None).await), "https://cdn.example/f1.mkv");
        stage.close();
    })
}

#[test]
fn a_guest_without_addons_hears_that_there_is_no_source() {
    with_core(async |core, _| {
        let stage = stage();
        let showing = play(&stage, &film("f1"), core);
        core.settle().await;
        showing.look();
        until("it gives up", || !is_asking(&showing)).await;
        assert!(matches!(showing.step.peek(), Step::Nothing { tried: 0 }));
        stage.close();
    })
}

/// While the viewer reads about a film, it is opened, and Play goes on with that.
#[test]
fn what_play_would_start_is_open_already() {
    with_core(async |core, _| {
        sign_in(core).await;
        let (made, is_allowed) = (Rc::new(RefCell::new(Vec::<Rc<StandIn>>::new())), Rc::new(Cell::new(true)));
        let (makes, allows) = (made.clone(), is_allowed.clone());
        let ahead = FilmAhead::with(Box::new(move |item, wishes| {
            let player = StandIn::new();
            makes.borrow_mut().push(player.clone());
            PlayerModel::new(item, &FilmMaker::new(Rc::new(move || player.clone() as Rc<dyn PlayerBackend>), Rc::new(NoTorrents)), wishes)
        }), Box::new(move || allows.get()));
        let (stage, now) = (Stage::with(ahead.clone(), stage().waiting), Duration::ZERO);
        let count = || made.borrow().len();

        ahead.prepare(&film("f1"), None, now, None, core);
        ahead.prepare(&film("f1"), None, now, None, core);
        until("it is open", || ahead.is_ready()).await;
        assert!(count() == 1 && made.borrow()[0].waits.get() && made.borrow()[0].link() == "https://cdn.example/f1.mkv");
        let showing = play(&stage, &film("f1"), core);
        assert!(!ahead.is_ready());
        let playing = played(&showing, None).await;
        assert!(playing.model.is_some() && !made.borrow()[0].closed.get());
        assert!(showing.about.peek().source.is_some());
        playing.model.as_ref().unwrap().close();
        stage.close();

        // Another title takes its place, and so does nothing at all.
        ahead.prepare(&film("f1"), None, now, None, core);
        until("it is open again", || ahead.is_ready()).await;
        assert_eq!(count(), 2);
        play(&stage, &film("f2"), core);
        assert!(!ahead.is_ready() && made.borrow()[1].closed.get());
        stage.close();

        // Not where data or power are scarce, and not for a series without knowing its episode.
        is_allowed.set(false);
        ahead.prepare(&film("f1"), None, now, None, core);
        is_allowed.set(true);
        ahead.prepare(&TitleRef::new("series", "s1", "Series s1"), None, now, None, core);
        millis(300).await;
        assert!(!ahead.is_ready() && count() == 2);

        // The page that goes away can say so after the next one asked, and then it is no longer its.
        ahead.prepare(&film("f1"), None, now, Some(1), core);
        ahead.prepare(&film("f1"), None, now, Some(2), core);
        ahead.close_for(1);
        until("it stays", || ahead.is_ready()).await;
        assert_eq!(count(), 3);
        ahead.close_for(2);
        assert!(!ahead.is_ready());
    })
}

#[test]
fn the_next_episode_is_ready_before_this_one_ends() {
    with_core(async |core, _| {
        sign_in(core).await;
        let stage = stage();
        let showing = play(&stage, &episode(), core);
        core.settle().await;
        let first = played(&showing, None).await;
        assert_eq!(file(&first), Some(1));
        // Only this add-on knows the title.
        assert!(first.number.is_none());
        showing.get_to_know();
        let next = showing.next.peek().unwrap();
        assert_eq!(next.id, "s2:1:2");

        report(&first, 1400.0, 1500.0);
        showing.prepare_next();
        until("the next one is ready", || showing.coming.peek().is_some()).await;
        let coming = showing.coming.peek().unwrap();
        assert!(coming.video == "s2:1:2" && coming.source.as_ref().unwrap().1.playback.torrent.as_ref().unwrap().file == Some(2));

        showing.keeps(subtitles());
        showing.manner.set(Manner { speed: 1.5, repeats: true, part: Some(Loop::Between(10.0, 20.0)), ..Manner::default() });
        showing.go_on(&next, true, None, None);
        // How someone watches goes along, and what was only for this episode stays behind.
        assert!(showing.offers().is_empty() && showing.manner.get() == Manner { speed: 1.5, ..Manner::default() });
        assert!(showing.coming.peek().is_none());
        assert_eq!(showing.about.peek().detail.as_deref(), Some("S1 E2, Night Shift"));
        let second = played(&showing, Some(first.id)).await;
        assert!(file(&second) == Some(2) && second.follows);
        assert!(showing.alone.get() == 1 && showing.next.peek().is_none());
        core.settle().await;
        // It jumped to the end, and nobody has watched it by that.
        assert!(!core.title.peek().unwrap().details.as_ref().unwrap().videos[0].watched);
        stage.close();
    })
}

/// Someone closes the player while one episode fades into the next.
#[test]
fn nothing_starts_once_the_player_has_closed() {
    with_core(async |core, _| {
        sign_in(core).await;
        let stage = stage();
        let showing = play(&stage, &episode(), core);
        core.settle().await;
        played(&showing, None).await;
        showing.get_to_know();
        let next = showing.next.peek().unwrap();
        stage.close();
        core.settle().await;
        showing.go_on(&next, true, None, None);
        core.settle().await;
        assert!(showing.title.peek().unwrap().played_id() == "s2:1:1" && showing.alone.get() == 0 && core.playback.peek().is_none());
    })
}

/// A film that was closed while it still started doesn't stay open in the core.
#[test]
fn what_is_closed_while_it_starts_lets_go_of_the_core() {
    with_core(async |core, _| {
        sign_in(core).await;
        let stage = stage();
        let showing = play(&stage, &film("f1"), core);
        core.settle().await;
        showing.look();
        for _ in 0..100_000 { if showing.is_starting() { break } yield_now().await }
        assert!(showing.is_starting());
        stage.close();
        core.settle().await;
        millis(200).await;
        core.settle().await;
        assert!(core.playback.peek().is_none() && !matches!(showing.step.peek(), Step::Playing(_)));
    })
}

/// By then the core is at the next episode.
#[test]
fn a_source_is_left_near_the_end_of_an_episode() {
    with_core(async |core, _| {
        sign_in(core).await;
        let stage = stage();
        let showing = play(&stage, &episode(), core);
        core.settle().await;
        let first = played(&showing, None).await;
        showing.get_to_know();
        report(&first, 1400.0, 1500.0);
        showing.prepare_next();
        until("the next one is ready", || showing.coming.peek().is_some()).await;
        assert_eq!(core.sources.peek().unwrap().video, "s2:1:2");

        showing.play_another(false, false);
        for _ in 0..500 { if !is_asking(&showing) { break } showing.look(); millis(10).await }
        // It had only this one.
        assert!(matches!(showing.step.peek(), Step::Nothing { tried: 1 }));
        assert_eq!(core.sources.peek().unwrap().video, "s2:1:1");
        assert_eq!(showing.coming.peek().unwrap().video, "s2:1:2", "what was ready still is");
        stage.close();
    })
}

#[test]
fn another_source_goes_on_exactly_where_this_one_was() {
    with_core(async |core, _| {
        sign_in(core).await;
        // Near the end the core would start from the beginning again, and elsewhere a little earlier.
        for place in [4968.0, 2160.0] {
            let stage = stage();
            let showing = play(&stage, &film("f1"), core);
            let first = played(&showing, None).await;
            report(&first, place, 5400.0);
            core.settle().await;
            showing.play_another(false, false);
            let second = played(&showing, Some(first.id)).await;
            assert!(second.item.start == place && second.item.url != first.item.url);
            stage.close();
            core.settle().await;
        }
    })
}

#[test]
fn picking_a_source_keeps_what_was_set_for_the_evening() {
    with_core(async |core, _| {
        sign_in(core).await;
        let (stage, title) = (stage(), film("f1"));
        let showing = play(&stage, &title, core);
        let first = played(&showing, None).await;
        showing.sleep.set(Some(SleepChoice::Minutes(30)));
        showing.stays_here.set(true);
        showing.set_queue(Some(vec![]));
        showing.alone.set(2);
        showing.keeps(subtitles());
        showing.keeps(subtitles());
        report(&first, 600.0, 5400.0);
        let taste = SourceTaste::saved(&title, None, SourceAim::saved(), None);
        let other = SourceChooser::ranked_away(core.sources.peek().unwrap(), taste, FxHashSet::default()).await.pop().unwrap();
        stage.play_choice(&other, &title, ChoiceWishes { about: showing.about.peek(), is_picked: true, keeps: true }, core);
        assert!(Rc::ptr_eq(&stage.showing.peek().unwrap(), &showing));
        let second = played(&showing, Some(first.id)).await;
        assert!(second.item.magnet.is_some() && second.item.start == 600.0);
        assert!(showing.sleep.choice.peek() == Some(SleepChoice::Minutes(30)) && showing.stays_here.peek() && showing.queue.peek() == Some(vec![]));
        assert_eq!(showing.alone.get(), 2);
        assert_eq!(showing.offers(), [subtitles()], "the viewer's own subtitles are for every source of this film");
        assert!(KeptSources::has("f1"));

        let other = play(&stage, &film("f3"), core);
        assert!(!Rc::ptr_eq(&other, &showing) && other.sleep.choice.peek().is_none() && !other.stays_here.peek());
        stage.close();
    })
}

#[test]
fn what_nobody_has_lets_the_next_one_in_the_queue_go_first() {
    with_core(async |core, _| {
        sign_in(core).await;
        let stage = stage();
        let queue = stage.waiting;
        queue.add(film("f4"));
        let showing = play(&stage, &film("f1"), core);
        played(&showing, None).await;
        showing.get_to_know();
        for _ in 0..500 { if showing.next.peek().is_some() { break } showing.learn(); millis(10).await }
        assert!(showing.next.peek().unwrap().id == "f4" && !showing.lacks_next());
        showing.prepare_next();
        until("nobody has it", || showing.lacks_next()).await;
        // Alone it waits for the viewer, instead of ending in an error.
        assert!(!showing.next_wishes(false).plays_next && showing.coming.peek().is_none());
        queue.add(film("f3"));
        showing.find_next();
        assert!(showing.next.peek().unwrap().id == "f3" && !showing.lacks_next() && queue.holds("f4"));
        showing.set_queue(None);
        assert_eq!(showing.next.peek().unwrap().id, "f4", "it may be there by now");
        stage.close();
    })
}

#[test]
fn the_queue_goes_on_after_a_film_and_after_the_last_episode() {
    with_core(async |core, _| {
        sign_in(core).await;
        let stage = stage();
        let queue = stage.waiting;
        // As a list has it, without knowing which video it is.
        queue.add(TitleRef::new("movie", "f3", "Film f3"));
        queue.add(film("f1"));
        let showing = play(&stage, &episode(), core);
        core.settle().await;
        let first = played(&showing, None).await;
        showing.get_to_know();
        let next = || showing.next.peek().unwrap();
        // Its own episodes come first.
        assert!(next().id == "s2:1:2" && !showing.goes_to_film() && showing.next_name() == "Next episode");
        showing.go_on(&next(), true, None, None);
        let second = played(&showing, Some(first.id)).await;
        showing.get_to_know();
        showing.find_next();
        assert!(next().id == "f3" && showing.goes_to_film() && showing.next_name() == "Next film");
        assert!(showing.upcoming().is_empty());

        showing.prepare_next();
        until("the film is ready", || showing.coming.peek().is_some()).await;
        assert_eq!(showing.coming.peek().unwrap().source.as_ref().unwrap().1.playback.torrent.as_ref().unwrap().file, Some(3));
        assert_eq!(queued(queue), ["f3", "f1"]);
        showing.go_on(&next(), true, None, None);
        let third = played(&showing, Some(second.id)).await;
        assert_eq!(file(&third), Some(3));
        let title = showing.title.peek().unwrap();
        assert!(title.id == "f3" && title.video.as_deref() == Some("f3") && showing.details.peek().unwrap().name == "Film f3");
        let about = showing.about.peek();
        assert!(about.title == "Film f3" && about.detail.is_none() && about.art == Url::parse("https://films.example/f3-wide.jpg").ok());
        assert_eq!(showing.alone.get(), 2);
        // It left the queue, and the next one has moved up.
        assert_eq!(queued(queue), ["f1"]);
        showing.find_next();
        assert_eq!(next().id, "f1");

        showing.go_on(&next(), false, None, None);
        played(&showing, Some(third.id)).await;
        assert!(showing.title.peek().unwrap().id == "f1" && showing.alone.get() == 0);
        showing.find_next();
        assert!(queued(queue).is_empty() && showing.next.peek().is_none());
        stage.close();
    })
}

#[test]
fn a_film_without_a_source_stays_in_the_queue() {
    with_core(async |core, _| {
        sign_in(core).await;
        let stage = stage();
        stage.waiting.add(film("f9"));
        let showing = play(&stage, &film("f9"), core);
        core.settle().await;
        for _ in 0..500 { if !is_asking(&showing) { break } showing.look(); millis(10).await }
        assert!(matches!(showing.step.peek(), Step::Nothing { .. }) && stage.waiting.holds("f9"));
        stage.close();
    })
}

#[test]
fn only_an_episode_left_in_its_middle_is_worth_going_back_to() {
    assert!(!Left::is_worth(30.0, 1500.0) && Left::is_worth(600.0, 1500.0) && !Left::is_worth(1400.0, 1500.0));
}
