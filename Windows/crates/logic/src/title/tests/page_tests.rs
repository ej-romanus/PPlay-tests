//! What a title's page says: seasons, when something comes, the line over its name, and what the artwork does.

use super::*;
use crate::letterboxd::SeenTitles;
use crate::core::{LoadState, Poster, SourceKind};
use crate::look::{Measures, Theme, ThemeName};
use pplay_base::{Calendar, clock};
use pplay_draw::{Insets, Point, Rect, Size, point, size};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

const DAY: f64 = 86_400.0;

// Seasons and their parts

fn season(count: i64, first: i64) -> Season {
    Season { number: Some(1), episodes: (0..count)
        .map(|place| Episode { id: place.to_string(), season: Some(1), episode: Some(first + place), ..Episode::default() }).collect() }
}

#[test]
fn only_long_seasons_have_parts() {
    AppLanguage::set("en");
    assert!(season(24, 1).parts().is_none() && season(75, 1).parts().is_none());
    let parts = season(120, 1).parts().unwrap();
    assert_eq!(parts.iter().map(EpisodePart::name).collect::<Vec<_>>(), ["1 to 50", "51 to 100", "101 to 120"]);
    assert!(parts.iter().flat_map(|part| part.places.clone()).eq(0..120));
    assert_eq!(season(101, 900).parts().unwrap().last().unwrap().name(), "1000");
}

#[test]
fn what_was_seen_is_left_out_but_for_the_last_one() {
    assert!(EpisodePart::hidden(None) == 0 && EpisodePart::hidden(Some(3)) == 0);
    assert!(EpisodePart::hidden(Some(4)) == 3 && EpisodePart::hidden(Some(20)) == 19);
}

#[test]
fn a_season_is_offered_in_parts() {
    AppLanguage::set("en");
    let one = |number: i64, watched: bool,
        upcoming: bool| Episode { id: number.to_string(), season: Some(2), episode: Some(number), watched, upcoming, ..Episode::default() };
    let plain = |number| one(number, false, false);
    let offers = |episodes: &[Episode], next: &str, here: &[&str]| -> BTreeMap<String, String> {
        SeasonOffer::all(&Season { number: Some(2), episodes: episodes.to_vec() }, Some(next), |episode| here.contains(&&*episode.id)).into_iter()
            .map(|offer| (offer.name, offer.episodes.iter().map(|episode| &*episode.id).collect::<Vec<_>>().join(" "))).collect()
    };
    let map = |all: &[(&str, &str)]| all.iter().map(|(name, ids)| ((*name).to_owned(), (*ids).to_owned())).collect::<BTreeMap<_, _>>();
    let mut all = vec![one(1, true, false), one(2, true, false)];
    all.extend((3..=8).map(plain));
    all.push(one(9, false, true));
    assert_eq!(offers(&all, "4", &[]), map(&[("The next 3", "4 5 6"), ("The 6 you haven’t watched", "3 4 5 6 7 8"), ("8 episodes", "1 2 3 4 5 6 7 8")]));
    assert_eq!(offers(&all, "4", &["5", "6"]).get("The next 3"), None, "only three are left");
    assert_eq!(offers(&all, "in another season", &["3"])["The next 3"], "4 5 6");
    assert_eq!(offers(&[plain(1), plain(2)], "1", &[]), map(&[("All 2 episodes", "1 2")]));
    assert!(offers(&[plain(1), plain(2)], "1", &["1", "2"]).is_empty());
    assert_eq!(offers(&[one(1, true, false), plain(2)], "2", &[]), map(&[("The one you haven’t watched", "2"), ("All 2 episodes", "1 2")]));
}

// When something comes, and how much is left

fn coming_at(season: i64, number: i64, released: Date) -> Episode { Episode { released: Some(released), ..upcoming(season, number) } }

#[test]
fn says_when_the_next_one_comes() {
    AppLanguage::set("en");
    let (now, calendar) = (Date::from_1970(1_780_000_000.0), Calendar::viewers());
    let coming = |season, number, days: f64| coming_at(season, number, now + days * DAY);
    let next = |episodes: &[Episode]| TitleWords::next_episode(episodes, now, &calendar);
    let out = episode(1, 1);
    assert_eq!(next(&[out.clone()]), None);
    assert_eq!(next(&[out.clone(), upcoming(1, 2)]), None); // nobody knows when
    assert_eq!(next(&[out.clone(), coming(1, 3, 8.0), coming(1, 2, 1.0)]).unwrap(), "New episode tomorrow");
    assert_eq!(next(&[coming(0, 1, 1.0)]), None);
    assert_eq!(next(&[out, coming(2, 1, 1.0)]).unwrap(), "Season 2 begins tomorrow");
    assert!(next(&[coming(1, 2, 9.0)]).unwrap().starts_with("New episode on "));
    let film = |seconds: f64| TitleWords::coming(Some(now + seconds), now, &calendar);
    assert_eq!(film(DAY).unwrap(), "Comes out tomorrow");
    assert!(film(20.0 * DAY).unwrap().starts_with("Comes out on "));
    assert_eq!(film(-60.0), None);
}

#[test]
fn a_film_ends_after_what_is_left_of_it() {
    let mut film = Details::default();
    assert_eq!(TitleWords::rest(&film), None);
    film.runtime = Some("1h 34min".into());
    assert_eq!(TitleWords::rest(&film), Some(5640.0));
    (film.progress, film.left) = (0.5, Some(2460.0));
    assert_eq!(TitleWords::rest(&film), Some(2460.0));
    film.released = Some(Date::now() + 40.0 * DAY);
    assert_eq!(TitleWords::rest(&film), None, "not out yet");
}

#[test]
fn says_how_much_is_left() {
    AppLanguage::set("en");
    let place = |videos: &[Episode], last: &str, progress: f64, left: Option<f64>| {
        let details = Details { left, ..series(videos, Some(last), progress) };
        TitleWords::place(NextUp::of(&details).as_ref(), Some(&details), false)
    };
    let all = [seen(1, 1), episode(1, 2)];
    assert_eq!(place(&all, "1:2", 0.5, Some(29.0 * 60.0)).unwrap().1, "29 min left in Night Shift");
    assert_eq!(place(&all, "1:2", 0.5, None).unwrap().1, "Night Shift");
    // A reader says all of it in full words.
    let details = Details { left: Some(29.0 * 60.0), ..series(&all, Some("1:2"), 0.5) };
    let next = NextUp::of(&details);
    assert_eq!(TitleWords::place(next.as_ref(), Some(&details), true).unwrap().1, "29 minutes left in Night Shift");
    assert_eq!(TitleWords::play(next.as_ref(), Some(&details), true), "Continue season 1 episode 2");
    assert_eq!(TitleWords::play(next.as_ref(), Some(&details), false), "Continue S1 E2");
    assert_eq!(place(&[], "tt1", 0.4, Some(10.0)).unwrap(), (0.4, "1 min left".to_owned()));
    // Play begins something here.
    assert!(place(&all, "1:2", 0.0, None).is_none() && place(&all, "1:2", 0.95, Some(60.0)).is_none() && place(&[], "tt1", 0.95, Some(60.0)).is_none());
}

#[test]
fn play_says_that_it_is_once_more() {
    AppLanguage::set("en");
    let again = series(&[seen(1, 1)], Some("1:1"), 1.0);
    let next = NextUp::of(&again);
    assert_eq!(TitleWords::play(next.as_ref(), Some(&again), false), "Watch again");
    assert_eq!(TitleWords::play(next.as_ref(), Some(&again), true), "Watch again season 1 episode 1");
    let soon = [coming_at(1, 2, Date::now() + 12.0 * DAY)];
    assert!(TitleWords::series_goes_on(&soon, true).unwrap().starts_with("You’re up to date. New episode on "));
    assert!(TitleWords::series_goes_on(&soon, false).unwrap().starts_with("New episode on "));
    assert_eq!(TitleWords::series_goes_on(&[], true), None);
}

#[test]
fn a_year_is_only_said_where_it_helps() {
    AppLanguage::set("en");
    let calendar = Calendar::viewers();
    let now = calendar.date(2026, 12, 29, 12, 0, 0).unwrap();
    let out = |days| {
        let day = calendar.plus_days(now, days);
        let one = coming_at(1, 2, day);
        [TitleWords::coming(Some(day), now, &calendar).unwrap(), TitleWords::note(&one, &series(std::slice::from_ref(&one), None, 0.0), now, false).unwrap()]
    };
    for words in out(7) { assert!(!words.contains("2027") && words.contains('5'), "{words}") }
    for words in out(200) { assert!(words.contains("2027"), "{words}") }
}

#[test]
fn a_covered_episode_still_has_a_name() {
    AppLanguage::set("en");
    assert_eq!(TitleWords::name(&episode(1, 2).covered_if(true)), "Episode 2");
}

// The trailer

#[test]
fn trailers_play_in_the_app() {
    for (page, id) in [("https://www.youtube.com/watch?v=dQw4w9WgXcQ", Some("dQw4w9WgXcQ")), ("https://youtu.be/dQw4w9WgXcQ", Some("dQw4w9WgXcQ")),
                       ("https://example.com/watch?v=dQw4w9WgXcQ", None), ("https://www.youtube.com/watch?v=a/b", None), ("https://www.youtube.com/", None)] {
        let trailer = Trailer::of(&Url::parse(page).unwrap(), "One");
        assert_eq!(trailer.as_ref().map(|trailer| &*trailer.id), id);
        assert!(trailer.is_none_or(|trailer| trailer.player().is_some()));
    }
    let (name, value) = Trailer::header();
    assert!(name == "Referer" && value.starts_with("https://com.pplay"));
}

#[test]
fn a_trailer_that_only_stays_where_it_is_is_not_lost() {
    for fault in [TrailerFault::Cancelled, TrailerFault::KeptIn, TrailerFault::Other] { assert_eq!(TrailerState::is_lost(fault), fault == TrailerFault::Other) }
}

// The end of the page

#[test]
fn a_page_ends_with_who_and_where() {
    AppLanguage::set("en");
    let texts = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
    let names = |facts: &[TitleFact]| facts.iter().map(|fact| fact.name.clone()).collect::<Vec<_>>();
    let now = Date::now();
    let mut details = Details { name: "Kestrel Station".into(), genres: texts(&["Drama", "drama", " ", "Mystery"]), ..Details::default() };
    let facts = TitleAbout::facts(&details, None, now);
    assert!(names(&facts) == ["Genres"] && facts[0].value == "Drama, Mystery");
    (details.genres, details.countries) = (texts(&["Drama"]), texts(&["Japan", "France"]));
    let facts = TitleAbout::facts(&details, None, now);
    assert!(names(&facts) == ["Genre", "Made in"] && facts[1].value == "Japan, France");
    details.released = Some(Date::from_1970(922_838_400.0)); // midnight between two days, 31 March 1999
    let all = TitleAbout::facts(&details, Some("Won 4 Oscars. 42 wins"), now);
    assert!(names(&all) == ["Genre", "Came out", "Awards", "Made in"] && all[1].value.contains("31"));
    let columns: Vec<Vec<&str>> = TitleAbout::columns(&all).iter().map(|column| column.iter().map(|fact| &*fact.name).collect()).collect();
    assert_eq!(columns, [vec!["Genre"], vec!["Came out"], vec!["Made in", "Awards"]]);
    assert!(TitleAbout::columns(&all[..2]).len() == 2 && TitleAbout::columns(&[]).is_empty());
    details.released = Some(now + DAY);
    assert!(!names(&TitleAbout::facts(&details, None, now)).contains(&"Came out".to_owned()), "not yet");
    assert_eq!(TitleAbout::names(&(0..40).map(|number| format!("Person {number}")).collect::<Vec<_>>()).len(), 15);
    assert_eq!(TitleAbout::names(&texts(&["Marit Oduya", "Marit Oduya", "marit oduya\n", "Safiya Lind"])), ["Marit Oduya", "Safiya Lind"]);
}

#[test]
fn only_what_has_a_number_has_a_page_to_share() {
    assert_eq!(title("tt0111161").page().unwrap().as_str(), "https://www.imdb.com/title/tt0111161/");
    for id in ["kitsu:7442", "tt", "tt1/../x", "home:secret"] { assert!(title(id).page().is_none()) }
}

#[test]
fn what_the_viewer_has_seen_is_left_out() {
    let found: Vec<Poster> = (1..=30).map(|number| Poster { id: number.to_string(), r#type: "movie".into(), ..Poster::default() }).collect();
    let shown = |found: &[Poster], seen: &[&str]| {
        let seen = SeenTitles::new(seen.iter().map(|id| (*id).to_owned()), Default::default());
        MoreLikeThis::shown(found, &seen).iter().map(|poster| poster.id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(shown(&found, &["1", "3"])[..3], ["2", "4", "5"]);
    assert_eq!(shown(&found, &[]).len(), 20);
    assert!(shown(&found[..3], &["1"]).is_empty()); // too few for a row
}

#[test]
fn a_page_for_the_browser_is_nothing_to_play() {
    use crate::title::tests::source_help::*;
    let sources = |kinds: &[SourceKind]| {
        let items: Vec<Source> = kinds.iter().map(|kind| bare().kind(*kind)).collect();
        sources_with(&items, None, LoadState::Ready)
    };
    let (pages, none) = (sources(&[SourceKind::Page]), sources(&[]));
    assert_eq!(TitleSources::step_of(&pages, None, false), SourceStep::NoAddons { has_pages: true });
    assert_eq!(TitleSources::step_of(&none, None, false), SourceStep::NoAddons { has_pages: false });
    assert_eq!(TitleSources::step_of(&pages, None, true), SourceStep::Elsewhere(1));
    assert_eq!(TitleSources::step_of(&none, None, true), SourceStep::Nothing(1));
}

#[test]
fn being_told_is_offered_for_a_series() {
    assert_eq!(ComingLine::offer(true, false, false), Some(ComingOffer::Ask));
    assert_eq!(ComingLine::offer(true, true, true), Some(ComingOffer::Told));
    assert_eq!(ComingLine::offer(true, true, false), None);
    assert_eq!(ComingLine::offer(false, false, false), None);
}

// The line over its name

fn known(awards: &str, rating: Option<f64>) -> AlikeTitle {
    AlikeTitle { id: "tt1".into(), r#type: "movie".into(), name: "One".into(), rating, awards: (!awards.is_empty()).then(|| awards.into()),
        ..AlikeTitle::default() }
}

fn aired(season: i64, number: i64, days_ago: f64) -> Episode { Episode { released: Some(callouts_now() - days_ago * DAY), ..episode(season, number) } }
fn callouts_now() -> Date { Date::from_1970(1_780_000_000.0) }

fn callout(rank: Option<i64>, episodes: &[Episode], about: Option<&AlikeTitle>, is_new: bool) -> Option<Callout> {
    Callout::best(CalloutTitle { coming: None, rank, is_series: false, episodes, about, rating: None, is_new }, callouts_now())
}

#[test]
fn the_best_callout_wins() {
    AppLanguage::set("en");
    let (season, prized) = ([aired(1, 1, 400.0), aired(2, 1, 5.0)], known("Won 6 Oscars. 177 wins", Some(9.0)));
    assert_eq!(callout(Some(3), &season, Some(&prized), true), Some(Callout::Popular(3, false)));
    assert_eq!(callout(None, &season, Some(&prized), true), Some(Callout::Season(2)));
    assert_eq!(callout(None, &[], Some(&prized), true), Some(Callout::Won(Prize::Oscar, 6)));
    assert_eq!(callout(None, &[], Some(&known("Nominated for 1 Oscar. 71 wins", Some(9.0))), true), Some(Callout::Nominated));
    assert_eq!(callout(None, &[], Some(&known("", Some(8.5))), true), Some(Callout::Rated));
    assert_eq!(callout(None, &[], Some(&known("", Some(8.4))), true), Some(Callout::New));
    assert!(callout(None, &[], Some(&known("", Some(8.4))), false).is_none() && callout(None, &[], None, false).is_none());
    // When it comes out counts more than how many people wait for it.
    let coming = Callout::best(CalloutTitle { coming: Some("Comes out tomorrow"), rank: Some(1), is_series: false, episodes: &[], about: Some(&prized),
        rating: None,
                                              is_new: false }, callouts_now()).unwrap();
    assert!(coming == Callout::Coming("Comes out tomorrow".into()) && coming.words() == "Comes out tomorrow" && coming.icon() == Some("calendar"));
}

#[test]
fn reads_prizes() {
    for (awards, expected) in [("Won 1 Primetime Emmy. 3 wins total", Some(Callout::Won(Prize::Emmy, 1))),
        ("Won 1 Oscar and 2 Emmys. 12 wins total", Some(Callout::Won(Prize::Oscar, 1))),
                               ("Won 1 BAFTA Award. Nominated for 2 Oscars", None), ("Nominated for 3 Primetime Emmys. 8 wins", None), ("177 wins", None)] {
        assert_eq!(callout(None, &[], Some(&known(awards, None)), false), expected, "{awards}");
    }
}

#[test]
fn a_season_is_new_for_a_month() {
    let of = |episodes: &[Episode]| callout(None, episodes, None, false);
    assert_eq!(of(&[aired(1, 1, 2.0)]), None);
    assert_eq!(of(&[aired(2, 1, 31.0), aired(2, 5, 3.0)]), None);
    assert_eq!(of(&[aired(2, 1, 29.0), Episode { upcoming: true, ..aired(3, 1, -10.0) }]), Some(Callout::Season(2)));
    // The specials are no season.
    assert_eq!(of(&[aired(0, 1, 2.0)]), None);
}

#[test]
fn what_comes_late_waits_for_the_next_time() {
    let film = || TitleRef::new("movie", "tt1", "One");
    let ask = |facts: &Rc<CalloutFacts>| { let facts = facts.clone(); run_until(async move { facts.ask(&film(), || false).await }) };
    let quick = Rc::new(CalloutFacts::with(Rc::new(|_| Box::pin(async { known("Won 6 Oscars. 177 wins", None) }))));
    ask(&quick);
    assert_eq!(quick.shown("tt1").as_deref(), Some(&known("Won 6 Oscars. 177 wins", None)));
    // Its page shows everything else by the time this one answers.
    let slow = Rc::new(CalloutFacts::with(Rc::new(|_| Box::pin(async {
        clock::turn(Duration::from_millis(1100));
        known("Won 6 Oscars. 177 wins", None)
    }))));
    ask(&slow);
    assert!(slow.shown("tt1").is_none());
    ask(&slow);
    assert!(slow.shown("tt1").is_some());
    // Nothing known is no answer.
    let none = Rc::new(CalloutFacts::with(Rc::new(|title| Box::pin(async { title }))));
    ask(&none);
    assert!(none.shown("tt1").is_none());
}

// Beside Play, and in the menu

fn action(slot: usize) -> TitleAction { TitleAction::new("A".into(), "eye", slot, TitleAct::SetWatched(true)) }

#[test]
fn the_library_and_the_trailer_are_always_there() { assert!(!action(0).is_in_menu() && !action(1).is_in_menu()) }

#[test]
fn the_others_come_out_once_they_say_something() {
    for slot in 2..=5 {
        assert!(action(slot).is_in_menu());
        assert!(!action(slot).lit(String::new()).is_in_menu());
        assert!(!TitleAction { is_on_its_way: true, ..action(slot) }.is_in_menu());
    }
}

#[test]
fn a_story_with_one_line_more_is_shown_whole() {
    assert!(Synopsis::fits(88.0, 66.0, 3) && !Synopsis::fits(110.0, 66.0, 3) && Synopsis::fits(44.0, 44.0, 3));
}

#[test]
fn the_dots_fly_off_one_after_another() {
    let start: Vec<f64> = (0..Burst::COUNT).map(|place| Burst::way(place, 0.02)).collect();
    assert!(start.iter().any(|way| *way > 0.0) && start.contains(&0.0));
    assert!((0..Burst::COUNT).all(|place| Burst::way(place, 0.0) == 0.0 && Burst::way(place, Burst::WHOLE) == 1.0));
}

// All of a title's artwork, over its page

fn measures(w: f64, h: f64) -> Measures { Measures::new(size(w, h), Insets::default()) }

/// The rule of `Cut.anchor(of:)`, which belongs to the pictures: the top of a poster is no picture of anyone.
fn anchor_of(picture: Size, part: Size, anchor: (f64, f64)) -> Point {
    if anchor.1 == 0.0 && picture.h > picture.w && part.w > part.h { point(anchor.0, 0.4) } else { point(anchor.0, anchor.1) }
}

fn unroll(picture: Size, window: &Measures) -> Unroll {
    let (art, anchor) = (window.title_art(), window.title_anchor());
    Unroll::new(picture, art, anchor_of(picture, art.size(), (anchor.x, anchor.y)), window.art_room())
}

fn is_near(a: Rect, b: Rect) -> bool { (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01 && (a.w - b.w).abs() < 0.01 && (a.h - b.h).abs() < 0.01 }
fn holds(all: Rect, part: Rect) -> bool { part.x >= all.x - 0.01 && part.y >= all.y - 0.01 && part.max_x() <= all.max_x() + 0.01
    && part.max_y() <= all.max_y() + 0.01 }

#[test]
fn it_only_comes_out_from_under_the_page_where_there_is_room() {
    let window = measures(1512.0, 982.0);
    let (way, art) = (unroll(size(1920.0, 1080.0), &window), window.title_art());
    assert!(way.to.x == art.x && way.to.y == art.y && way.to.w == art.w && way.to.h > art.h + 100.0);
    // The picture itself doesn't move at all.
    assert!(is_near(way.at(0.0).all, way.to) && is_near(way.at(0.5).all, way.to));
}

#[test]
fn all_of_it_is_between_the_bars_in_its_own_shape() {
    for (w, h) in [(1900.0, 1050.0), (834.0, 1210.0), (1210.0, 834.0), (393.0, 852.0), (852.0, 393.0)] {
        for picture in [size(1920.0, 1080.0), size(580.0, 859.0)] {
            let window = measures(w, h);
            let way = unroll(picture, &window);
            assert!(holds(window.art_room(), way.to));
            assert!((way.to.w / way.to.h - picture.w / picture.h).abs() < 0.001);
            // It begins as the page has it, and what is seen is never more than there is.
            assert_eq!(way.at(0.0).seen, window.title_art());
            for part in [0.0, 0.3, 0.8, 1.0] { let now = way.at(part); assert!(holds(now.all, now.seen)) }
            assert!(is_near(way.at(1.0).seen, way.to) && is_near(way.at(1.0).all, way.to));
        }
    }
}

// Artwork that goes over into the page below it

#[test]
fn it_shows_nearly_all_of_a_films_artwork() {
    let large = measures(1512.0, 982.0);
    assert_eq!(large.title_spread(), Some((large.column() * 9.0 / 16.0).floor()));
    let aside = measures(1210.0, 834.0);
    let low = aside.title_spread().unwrap();
    assert!(low > aside.title_hero() && low <= aside.title_hero() + 190.0);
    // An upright window and a narrow one show it another way.
    for (w, h) in [(800.0, 532.0), (834.0, 1210.0), (393.0, 852.0), (852.0, 393.0)] { assert_eq!(measures(w, h).title_spread(), None) }
}

#[test]
fn only_dark_themes_without_frames_have_it() {
    let melting: Vec<ThemeName> = ThemeName::ALL.iter().copied().filter(|name| Theme::new(*name, None, None).melts_art()).collect();
    assert_eq!(melting, [ThemeName::Cinema, ThemeName::Blackout]);
}

// The pages of the public lists

/// Answers with two films for each page that it is asked for, and counts.
fn shelves(folder: &std::path::Path) -> (PopularLists, Rc<RefCell<Vec<String>>>, Rc<Cell<bool>>) {
    let (asked, is_down) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(false)));
    let (notes, down) = (asked.clone(), is_down.clone());
    let fetch: Fetch = Rc::new(move |address| {
        notes.borrow_mut().push(address.to_string());
        let answer = (!down.get()).then(|| (200,
            br#"{"metas": [{"id": "tt1", "type": "movie", "name": "One", "genres": ["Crime"]}, {"id": "tt2", "type": "movie", "name": "Two"}]}"#.to_vec()));
        Box::pin(async move { answer })
    });
    (PopularLists::with(folder.to_owned(), fetch, Rc::new(Date::now)), asked, is_down)
}

#[test]
fn each_list_is_asked_once_and_kept_on_the_device() {
    let folder = file("popular");
    let folder = folder.parent().unwrap().to_owned();
    let page = |genre, number| PopularPage { r#type: "movie", genre, number, list: "top" };
    let (lists, asked, _) = shelves(&folder);
    let lists = Rc::new(lists);
    let here = lists.clone();
    let titles = run_until(async move {
        let titles = here.titles(&[page("Drama", 0), page("", 1)]).await;
        here.titles(&[page("Drama", 0)]).await;
        here.flush().await;
        titles
    }).unwrap();
    assert_eq!(asked.borrow().len(), 2);
    // Each once, with the genre of the list that it is in.
    assert_eq!(titles.iter().map(|title| &*title.id).collect::<Vec<_>>(), ["tt1", "tt2"]);
    assert_eq!(titles[0].genres.iter().map(String::as_str).collect::<BTreeSet<_>>(), BTreeSet::from(["Crime", "Drama"]));
    // After a restart, without a connection.
    let (later, asked, is_down) = shelves(&folder);
    is_down.set(true);
    let (known, none) = run_until(async move { (later.known(&[page("", 1), page("Crime", 0)]).await, later.titles(&[page("Crime", 0)]).await) });
    assert_eq!(known.iter().map(|(title, place)| (&*title.id, *place)).collect::<Vec<_>>(), [("tt1", 50), ("tt2", 51)]);
    assert!(none.is_none() && asked.borrow().len() == 1);
    let _ = std::fs::remove_dir_all(folder);
}
