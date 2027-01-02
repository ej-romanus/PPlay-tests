use std::cell::Cell;

use pplay_base::AppLanguage;
use pplay_base::dates::{Calendar, Date};
use pplay_base::exec::run_until;

use super::*;
use crate::core::{Details, Episode, Poster};
use crate::player::SkipChoice;
use crate::player::skips::{SkipKind, SkipPart};

const LENGTH: f64 = 1500.0;
const EVENING: f64 = 3.0 * 3600.0;

fn part(kind: SkipKind, start: f64, end: f64) -> SkipPart { SkipPart { is_sure: true, ..SkipPart::new(kind, start, end) } }
fn credits() -> SkipPart { part(SkipKind::Credits, 1420.0, 1498.0) }
fn moment(parts: &[SkipPart]) -> Moment<'_> { Moment { length: LENGTH, parts, speed: 1.0, alone: 0, untouched: 0.0, is_watching: true } }
fn usual() -> NextWishes { NextWishes::default() }
fn next_card(seconds: Option<i64>, is_in_credits: bool) -> Option<NextCard> { Some(NextCard::Next { seconds, is_in_credits }) }
fn steps(from: f64, to: f64) -> impl Iterator<Item = f64> { (0..).map(move |step| from + 0.5 * f64::from(step)).take_while(move |time| *time < to) }

/// Plays an episode of 45 minutes from `start` on. Gives where it left for the next one, if it did before the end, and the card at `look`.
fn leaves(start: f64, parts: &[SkipPart], wishes: NextWishes, look: f64) -> (Option<f64>, Option<NextCard>) {
    let (next, mut card) = (UpNext::new(), None);
    for time in steps(start, 2700.0) {
        if next.moved(time, Moment { length: 2700.0, ..moment(parts) }, wishes) { return (Some(time), card) }
        if time == look { card = next.card.get() }
    }
    (None, card)
}

#[test]
fn a_single_list_that_may_be_wrong_cuts_nothing_off() {
    let early = part(SkipKind::Credits, 2130.0, 2700.0);
    let agreed = SkipPart { is_agreed: true, ..early.clone() };
    let card = |time| { let (left, card) = leaves(2120.0, &[early.clone()], usual(), time); assert_eq!(left, None); card };
    assert!(card(2135.0) == next_card(None, false) && card(2135.0).unwrap().is_small());
    assert_eq!(card(2200.0), None);
    assert_eq!(card(2690.0), next_card(Some(10), false));
    assert_eq!(leaves(2120.0, &[early], NextWishes { credits: SkipChoice::AtOnce, ..usual() }, 0.0).0, None);
    assert!(leaves(2120.0, &[agreed], usual(), 0.0).0.unwrap() < 2142.0);
    assert!(leaves(2570.0, &[part(SkipKind::Credits, 2580.0, 2700.0)], usual(), 0.0).0.unwrap() < 2592.0);
}

#[test]
fn it_counts_only_in_front_of_the_viewer() {
    let (next, parts) = (UpNext::new(), [credits()]);
    let away = Moment { is_watching: false, ..moment(&parts) };
    for time in steps(1420.0, 1440.0) { assert!(!next.moved(time, away, usual())) }
    for time in steps(1440.0, 1449.0) { assert!(!next.moved(time, moment(&parts), usual())) }
    assert!(next.moved(1450.0, moment(&parts), usual()));
    // Something was opened as the last second ran out.
    let other = UpNext::new();
    for time in steps(1420.0, 1430.0) { other.moved(time, moment(&parts), usual()); }
    assert!(!other.moved(1430.5, away, usual()) && other.moved(1431.0, moment(&parts), usual()));
}

#[test]
fn who_listens_gets_more_time() {
    let (next, parts) = (UpNext::new(), [credits()]);
    for time in steps(1420.0, 1449.0) { assert!(!next.moved(time, moment(&parts), NextWishes { countdown: 30.0, ..usual() })) }
    assert_eq!(next.card.get(), next_card(Some(2), true));
}

#[test]
fn a_short_series_is_not_asked_about_after_three() {
    let (next, parts) = (UpNext::new(), [credits()]);
    next.moved(1421.0, Moment { alone: 2, untouched: 7195.0, ..moment(&parts) }, usual());
    assert_eq!(next.card.get(), next_card(Some(10), true));
    // The two hours pass while it counts.
    next.moved(1424.0, Moment { alone: 2, untouched: 7205.0, ..moment(&parts) }, usual());
    assert_eq!(next.card.get(), next_card(Some(10), true));
    assert!(next.ended(2, 7300.0, true, usual()));
    assert!(!UpNext::new().ended(4, 7300.0, true, usual()));
    assert!(!UpNext::new().ended(1, 60.0, true, NextWishes { limit: 2, ..usual() }));
}

#[test]
fn what_else_there_is_comes_with_the_credits() {
    let (next, parts) = (UpNext::new(), [credits()]);
    for (time, card) in [(1419.0, None), (1421.0, Some(NextCard::Over { stands_alone: true })), (1440.0, Some(NextCard::Over { stands_alone: false }))] {
        next.closes(time, LENGTH, &parts);
        assert_eq!(next.card.get(), card);
    }
    // A scene comes after them.
    next.closes(1421.0, LENGTH, &[part(SkipKind::Credits, 1300.0, 1430.0)]);
    assert_eq!(next.card.get(), None);
}

#[test]
fn the_button_only_fills() {
    let parts: Vec<f64> = (1..=10).rev().map(|seconds| NextButton::part(Some(seconds), 10)).collect();
    assert!(parts.is_sorted() && (parts[0] - 0.1).abs() < 0.001 && parts[9] == 1.0 && NextButton::part(None, 0) == 1.0);
}

#[test]
fn its_moment() {
    let of = |parts: &[SkipPart], choice, length| { let closing = UpNext::closing(length, parts, choice); (closing.offer, closing.is_credits) };
    let offer = |parts: &[SkipPart]| of(parts, SkipChoice::Button, LENGTH);
    assert_eq!(offer(&[]), (1470.0, false));
    assert_eq!(of(&[], SkipChoice::Button, 40.0), (30.0, false));
    assert_eq!(offer(&[credits()]), (1420.0, true));
    assert_eq!(of(&[credits()], SkipChoice::Never, LENGTH), (1492.0, false));
    assert_eq!(offer(&[SkipPart { is_sure: false, ..credits() }]), (1470.0, false));
    // A scene comes after them.
    assert_eq!(offer(&[part(SkipKind::Credits, 1300.0, 1400.0)]), (1492.0, false));
    // A preview does not count as one.
    let agreed = SkipPart { is_agreed: true, ..part(SkipKind::Credits, 1300.0, 1400.0) };
    assert_eq!(offer(&[agreed, part(SkipKind::Preview, 1400.0, 1498.0)]), (1300.0, true));
    assert_eq!(offer(&[part(SkipKind::Credits, 100.0, 1500.0)]), (1470.0, false));
}

#[test]
fn counts_down_in_the_credits() {
    let (next, parts) = (UpNext::new(), [credits()]);
    assert!(!next.moved(1419.0, moment(&parts), usual()) && next.card.get().is_none());
    assert!(!next.moved(1420.0, moment(&parts), usual()));
    let starts = steps(1420.5, 1440.0).find(|time| {
        let starts = next.moved(*time, moment(&parts), usual());
        if *time == 1422.0 { assert_eq!(next.card.get(), next_card(Some(8), true)) }
        starts
    });
    assert!(starts.unwrap() < 1431.0);
}

#[test]
fn a_pause_stops_the_count() {
    let (next, parts) = (UpNext::new(), [credits()]);
    next.moved(1420.0, moment(&parts), usual());
    next.moved(1422.0, moment(&parts), usual());
    for _ in 0..50 { assert!(!next.moved(1422.0, Moment { is_watching: false, ..moment(&parts) }, usual())) }
    assert_eq!(next.card.get(), next_card(Some(8), true));
    // Going back to before the credits starts over.
    next.moved(1300.0, moment(&parts), usual());
    assert_eq!(next.card.get(), None);
    next.moved(1421.0, moment(&parts), usual());
    assert_eq!(next.card.get(), next_card(Some(10), true));
}

#[test]
fn without_credits_it_plays_to_the_end() {
    let next = UpNext::new();
    for time in steps(1470.0, 1500.0) { assert!(!next.moved(time, moment(&[]), usual())) }
    assert_eq!(next.card.get(), next_card(Some(1), false));
    next.moved(1480.0, Moment { speed: 2.0, ..moment(&[]) }, usual());
    assert_eq!(next.card.get(), next_card(Some(10), false));
    assert!(next.ended(0, 0.0, true, usual()));
}

#[test]
fn at_once() {
    let (next, parts, wishes) = (UpNext::new(), [credits()], NextWishes { credits: SkipChoice::AtOnce, ..usual() });
    assert!(!next.moved(1420.2, Moment { is_watching: false, ..moment(&parts) }, wishes));
    assert!(next.moved(1420.4, moment(&parts), wishes));
    // They went there to see something.
    assert!(!next.moved(1450.0, moment(&parts), wishes));
}

#[test]
fn watching_the_credits() {
    let (next, parts) = (UpNext::new(), [credits()]);
    next.moved(1421.0, moment(&parts), usual());
    next.dismiss();
    for time in steps(1421.5, 1498.0) { assert!(!next.moved(time, moment(&parts), usual())) }
    assert_eq!(next.card.get(), None);
    assert!(next.ended(0, 0.0, true, usual()));
}

#[test]
fn asks_after_three_without_a_touch() {
    let (next, parts) = (UpNext::new(), [credits()]);
    let alone = |alone| Moment { alone, untouched: EVENING, ..moment(&parts) };
    assert!(!next.moved(1421.0, alone(1), usual()));
    assert_eq!(next.card.get(), next_card(Some(10), true));
    assert!(!next.moved(1422.0, alone(2), usual()));
    assert_eq!(next.card.get(), Some(NextCard::Asking { episodes: 3 }));
    assert!(!next.ended(2, EVENING, true, usual()));
    // Somebody is there after all.
    next.moved(1423.0, moment(&parts), usual());
    assert_eq!(next.card.get(), next_card(Some(10), true));
    let unasked = NextWishes { limit: 0, ..usual() };
    assert!(!UpNext::new().moved(1421.0, Moment { alone: 99, ..moment(&parts) }, unasked));
    assert!(UpNext::new().ended(99, 0.0, true, unasked));
}

#[test]
fn only_by_hand() {
    let (next, parts, wishes) = (UpNext::new(), [credits()], NextWishes { plays_next: false, ..usual() });
    for time in steps(1420.0, 1500.0) { assert!(!next.moved(time, Moment { alone: 5, ..moment(&parts) }, wishes)) }
    assert_eq!(next.card.get(), next_card(None, true));
    assert!(!next.ended(5, 0.0, true, wishes));
    assert_eq!(next.card.get(), next_card(None, false));
}

#[test]
fn never_out_of_sight() {
    let next = UpNext::new();
    assert!(!next.ended(0, 0.0, false, usual()));
    assert_eq!(next.card.get(), next_card(None, false));
}

#[test]
fn an_unknown_length_only_ends() {
    let next = UpNext::new();
    assert!(!next.moved(5000.0, Moment { length: 0.0, ..moment(&[]) }, usual()) && next.card.get().is_none());
}

#[test]
fn words() {
    AppLanguage::set("en-GB");
    assert_eq!([Some(8), Some(1), None].map(|seconds| UpNextCard::words(seconds, None)), ["Next in 8 seconds", "Next in 1 second", "Next episode"]);
    assert_eq!([None, Some(8)].map(|seconds| UpNextCard::words(seconds, Some("Next film"))), ["Next film", "Next in 8 seconds"]);
    assert_eq!(UpNextCard::asking(3), "Three episodes have played without a touch.");
}

// After a film.

fn poster(id: &str) -> Poster { Poster { id: id.to_owned(), r#type: "movie".to_owned(), name: id.to_owned(), ..Poster::default() } }

#[test]
fn it_asks_shortly_before_the_end() {
    assert!(!AfterFilm::is_soon(6000.0, 7200.0) && AfterFilm::is_soon(6700.0, 7200.0));
    assert!(!AfterFilm::is_soon(600.0, 1200.0) && AfterFilm::is_soon(1000.0, 1200.0));
    assert!(!AfterFilm::is_soon(10.0, 0.0));
}

#[test]
fn a_title_is_asked_for_once_and_never_suggests_itself() {
    run_until(async {
        let (after, asked) = (AfterFilm::new(), Cell::new(0));
        let titles = || after.titles.get().iter().map(|one| one.id.clone()).collect::<Vec<_>>();
        for _ in 0..2 { after.look("a", async || { asked.set(asked.get() + 1); vec![poster("a"), poster("b")] }).await }
        assert_eq!((asked.get(), titles()), (1, vec!["b".to_owned()]));
        after.look("b", async || vec![poster("c")]).await;
        assert_eq!(titles(), ["c"]);
    });
}

#[test]
fn films_to_put_behind_this_one() {
    let series = Poster { r#type: "series".to_owned(), ..poster("s") };
    let all = [poster("a"), series, poster("b"), poster("a")];
    assert_eq!(AddFilmsPanel::films(&all, Some("b")).iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), ["a"]);
}

// How it ended.

const NOW: Date = Date::from_1970(1_780_000_000.0);

fn episode(season: Option<i64>, number: Option<i64>, watched: bool, days: Option<f64>, is_out: bool) -> Episode {
    let id = format!("{}:{}", season.unwrap_or(-1), number.unwrap_or(-1));
    let released = days.map(|days| NOW + days * 24.0 * 60.0 * 60.0);
    Episode { id, title: "A".to_owned(), season, episode: number, watched, upcoming: days.is_some() || !is_out, released, ..Episode::default() }
}
fn seen(season: i64, number: i64) -> Episode { episode(Some(season), Some(number), true, None, true) }
fn unseen(season: i64, number: i64) -> Episode { Episode { watched: false, ..seen(season, number) } }

fn ending(videos: Vec<Episode>, video: &str) -> Ending {
    Ending::of_then(Some(&Details { name: "A".to_owned(), videos, ..Details::default() }), Some(video), NOW, &Calendar::new("UTC", 2))
}

#[test]
fn a_film_was_watched() {
    assert_eq!(Ending::of(None, None), Ending::Watched);
    assert_eq!(ending(vec![], "a"), Ending::Watched);
    assert_eq!(ending(vec![episode(None, None, true, None, true)], "-1:-1"), Ending::Watched);
    assert!(Ending::Watched.facts().is_none() && Ending::Watched.dots() == 0);
}

#[test]
fn a_series_is_finished() {
    // The one that has just ended counts, and specials don't.
    let all = || vec![unseen(0, 1), seen(1, 1), seen(1, 2), unseen(2, 1)];
    assert_eq!(ending(all(), "2:1"), Ending::Series { seasons: 2, episodes: 3 });
    assert_eq!(ending(all(), "2:1").dots(), 2);
    assert_eq!(ending(all(), "1:2"), Ending::Watched, "one is left");
    assert_eq!(ending(all(), "0:1"), Ending::Watched, "a special");
}

#[test]
fn not_with_gaps() {
    assert_eq!(ending(vec![unseen(1, 1), seen(1, 2)], "1:2"), Ending::Watched);
    assert_eq!(ending(vec![seen(1, 1), episode(Some(1), Some(2), false, None, false)], "1:1"), Ending::Watched, "it goes on, and nobody knows when");
}

#[test]
fn says_when_it_goes_on() {
    AppLanguage::set("en-GB");
    assert_eq!(ending(vec![seen(1, 1), episode(Some(2), Some(1), false, Some(1.0), true)], "1:1"), Ending::Waits("Season 2 begins tomorrow".to_owned()));
    let waits = Ending::Waits("A".to_owned());
    assert!(!waits.is_finished() && waits.facts().as_deref() == Some("A"));
}

#[test]
fn a_long_series_has_no_endless_row() {
    assert_eq!(Ending::Series { seasons: 34, episodes: 750 }.dots(), 12);
    assert_eq!(Ending::Series { seasons: 1, episodes: 8 }.dots(), 0);
}

// Looking for an episode.

fn found(words: &str, hides_spoilers: bool) -> Option<Vec<String>> {
    let episodes = [(1, 1, "Pilot"), (1, 2, "Night Shift"), (2, 1, "The Night Before"), (2, 12, "Twelve")]
        .map(|(season, number, name)| Episode { title: name.to_owned(), ..unseen(season, number) });
    EpisodesPanel::found(words, &episodes, hides_spoilers).map(|found| found.iter().map(|one| one.id.clone()).collect())
}

#[test]
fn by_name_and_number() {
    assert_eq!(found("  ", false), None);
    for (words, ids) in [("night", &["1:2", "2:1"][..]), ("1", &["1:1", "2:1"]), ("s2e12", &["2:12"]), ("2x01", &["2:1"]), ("S2 E1", &["2:1"]),
        ("zebra", &[])] {
        assert_eq!(found(words, false).unwrap(), ids, "{words}");
    }
}

#[test]
fn a_hidden_name_is_not_given_away() { assert_eq!(found("night", true), Some(Vec::new())) }
