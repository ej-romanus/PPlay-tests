//! Home's own rows.

use super::*;
use crate::anime::Fetch;
use crate::letterboxd::SeenTitles;
use crate::taste::{Lately, Sign, Taste, TasteOrder, TasteTable};
use crate::title::{AlikeLibrary, AlikeTitle, PopularLists};
use pplay_base::exec::{millis, run_until};
use pplay_base::{Date, Settings};
use rustc_hash::FxHashSet;
use std::cell::Cell;
use std::future::Future;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

fn title(id: &str) -> AlikeTitle {
    AlikeTitle {
        id: id.into(), r#type: "movie".into(), name: id.into(), release: Some("2015".into()), genres: vec!["Drama".into()], rating: Some(7.0),
        ..AlikeTitle::default()
    }
}

fn about(genres: &[&str], year: &str, country: Option<&str>, minutes: Option<i64>) -> AlikeTitle {
    AlikeTitle {
        genres: genres.iter().map(|one| (*one).into()).collect(), release: Some(year.into()), country: country.map(str::to_owned), minutes, ..title("a")
    }
}

fn awarded(awards: &str) -> AlikeTitle { AlikeTitle { awards: Some(awards.into()), ..title("a") } }

// Which rows there are

#[test]
fn takes_what_fits_all_of_its_rules() {
    let retro = HomeIdea { genres: vec!["Comedy"], years: Some(1980..=1999), countries: vec!["France", "Spain"], longest: Some(90), ..HomeIdea::default() };
    let takes = |genres: &[&str], year: &str, country: Option<&str>, minutes: Option<i64>| retro.takes(&about(genres, year, country, minutes), 0);
    assert!(takes(&["Drama", "Comedy"], "1999–2003", Some("Spain"), Some(90)));
    assert!(!takes(&["Drama"], "1999", Some("Spain"), Some(90)));
    assert!(!takes(&["Comedy"], "2000", Some("Spain"), Some(90)));
    assert!(!takes(&["Comedy"], "1999", Some("Italy"), Some(90)));
    assert!(!takes(&["Comedy"], "1999", Some("Spain"), Some(91)));
    // What nobody knows doesn't fit.
    assert!(!takes(&["Comedy"], "1999", None, Some(90)));
    assert!(!takes(&["Comedy"], "1999", Some("Spain"), None));
}

#[test]
fn a_nomination_is_no_prize() {
    assert!(awarded("Won 6 Oscars. 177 wins & 299 nominations total").has_won("Oscar"));
    assert!(awarded("Won 1 Primetime Emmy. 3 wins total").has_won("Emmy"));
    assert!(!awarded("Nominated for 1 Oscar. 71 wins & 132 nominations total").has_won("Oscar"));
    assert!(!awarded("Won 1 BAFTA Award. Nominated for 2 Oscars").has_won("Oscar"));
    assert!(!title("a").has_won("Oscar"));
    assert_eq!(awarded("Nominated for 1 Oscar. 71 wins & 132 nominations total").wins(), 71);
    assert_eq!(awarded("1 win total").wins(), 1);
}

#[test]
fn gems_are_good_but_not_famous() {
    let gems = HomeIdea { rating: Some(7.5), is_hidden: true, ..HomeIdea::default() };
    let gem = |rating: f64, trend: i64, awards: Option<&str>| {
        gems.takes(&AlikeTitle { rating: Some(rating), trend: Some(trend), awards: awards.map(str::to_owned), ..title("a") }, 10)
    };
    assert!(gem(7.9, 3, None));
    assert!(!gem(9.1, 3, None));
    assert!(!gem(7.9, 300, None));
    assert!(!gem(7.9, 3, Some("Won 2 Oscars. 90 wins total")));
}

#[test]
fn finds_words_and_not_parts_of_others() {
    for (story, is_there) in [("Two dogs run a bank.", true), ("A dogma is questioned.", false), ("A road trip goes wrong.", true),
                              ("The road, a trip.", false),
                              ("Astronauts wait.", true), ("A concert", true)] {
        let title = AlikeTitle { about: Some(story.into()), ..title("a") };
        assert_eq!(title.speaks(&["dog", "road trip", "astronaut", "concert"]), is_there, "{story}");
    }
}

fn plan(only: Option<&'static str>, watching: &[AlikeTitle], loved: &[AlikeTitle], day: &str) -> Vec<HomeIdea> {
    let taste = TasteOrder::of_nobody(TasteTable::none());
    HomePlan::ideas(PlanFor { only, watching, loved, liked: &[], finished: &Lately::default(), taste: &taste, day, seed: day })
}

#[test]
fn the_same_day_has_the_same_rows() {
    let ids = |day: &str| plan(None, &[], &[], day).into_iter().map(|idea| idea.id).collect::<Vec<_>>();
    let first = ids("2026-06-01");
    assert_eq!(first, ids("2026-06-01"));
    assert_ne!(first, ids("2026-06-02"));
    assert_eq!(first.iter().collect::<FxHashSet<_>>().len(), first.len());
    assert!(first.len() > 1000);
    assert!(ids("2026-12-26").iter().any(|id| id == "christmas") && !first.iter().any(|id| id == "christmas"));
}

#[test]
fn loved_films_take_turns_with_watched_ones() {
    let loved: Vec<AlikeTitle> = (0..80).map(|place| title(&format!("l{place}"))).collect();
    let ideas = plan(None, &[title("w0"), title("w1"), title("l3")], &loved, "2026-06-01");
    let likes: Vec<&str> = ideas.iter().filter(|idea| matches!(idea.way, Way::Like(_))).map(|idea| idea.id.split('/').next().unwrap()).collect();
    assert_eq!(likes[..6], ["like", "loved", "like", "loved", "like", "loved"]);
    assert_eq!(likes.len(), 23);
    // The one that is being watched is there once.
    assert_eq!(ideas.iter().filter(|idea| idea.id.ends_with("/l3")).map(|idea| &idea.id).collect::<Vec<_>>(), ["like/l3"]);
    assert!(!plan(Some("series"), &[], &loved, "2026-06-01").iter().any(|idea| idea.id.starts_with("loved")));
}

#[test]
fn films_alone_have_no_series() {
    for (only, other, own, others) in [("movie", "series", "like/f", "like/s"), ("series", "movie", "like/s", "like/f")] {
        let ideas = plan(Some(only), &[title("f"), AlikeTitle { r#type: "series".into(), ..title("s") }], &[], "2026-12-26");
        assert!(ideas.iter().flat_map(|idea| &idea.pages).all(|page| page.r#type == only));
        assert!(ideas.iter().any(|idea| idea.id == own) && !ideas.iter().any(|idea| idea.id == others));
        assert!(!HomePlan::further(0, Some(only)).iter().any(|idea| idea.id.contains(&format!("/{other}/"))));
    }
}

#[test]
fn dice_go_on_with_their_seed() {
    let (mut whole, mut parts) = (Dice::new("2026-06-01tt1"), Dice::new("2026-06-01").and("tt1"));
    assert_eq!(whole.throw(), parts.throw());
    let mut list: Vec<usize> = (0..50).collect();
    whole.shuffle(&mut list);
    assert_ne!(list, (0..50).collect::<Vec<_>>());
    list.sort_unstable();
    assert_eq!(list, (0..50).collect::<Vec<_>>());
    assert!((0..1000).all(|_| (0.0..0.35).contains(&whole.number(0.35))));
    assert_eq!(whole.pick::<u8>(&[]), None);
}

// Making them

/// Stands in for the add-on with the lists: thirty titles on each of the first four pages of a genre, and nothing after that.
#[derive(Default)]
struct Shelves { is_down: Cell<bool>, asked: Cell<usize> }

impl Shelves {
    fn answer(&self, address: &str) -> Option<(u16, Vec<u8>)> {
        self.asked.set(self.asked.get() + 1);
        if self.is_down.get() { return None }
        let Some((r#type, rest)) = address.split_once("/catalog/").and_then(|(_, rest)| rest.split_once("/top/genre=")) else { return Some((404, Vec::new())) };
        let rest = rest.trim_end_matches(".json");
        let (genre, skip) = rest.split_once("&skip=").unwrap_or((rest, "0"));
        let page = skip.parse::<usize>().unwrap() / 50;
        let titles: Vec<serde_json::Value> = (0..if page > 3 { 0 } else { 30 }).map(|place| {
            let id = format!("tt{type}{genre}{page}{place}");
            serde_json::json!({
                "id": id, "type": r#type, "name": id, "poster": format!("https://pictures.example/{id}.jpg"), "releaseInfo": (1960 + place * 2).to_string(),
                "background": format!("https://pictures.example/{id}-wide.jpg"), "logo": format!("https://pictures.example/{id}.png"), "genres": [genre],
                "imdbRating": "8.9", "popularities": {"trakt": place},
            })
        }).collect();
        Some((200, serde_json::json!({ "metas": titles }).to_string().into_bytes()))
    }

    fn rows(self: &Rc<Self>, day: &str, table: Option<fn() -> &'static TasteTable>) -> RowsFor {
        let shelves = self.clone();
        let fetch: Fetch = Rc::new(move |address| { let answer = shelves.answer(address.as_str()); Box::pin(async { answer }) });
        let (folder, known) = (folder(), table.map_or(TasteTable::none(), |table| table()));
        let lists = PopularLists::with(folder.clone(), fetch.clone(), Rc::new(Date::now));
        let alike = AlikeLibrary::new(folder, lists.clone(), table, fetch, Rc::new(Date::now));
        RowsFor { taste: Rc::new(move || Box::pin(async move { Arc::new(TasteOrder::of_nobody(known)) })), ..RowsFor::day(day, lists, alike) }
    }
}

fn folder() -> PathBuf {
    thread_local! { static COUNT: Cell<usize> = const { Cell::new(0) }; }
    COUNT.set(COUNT.get() + 1);
    std::env::temp_dir().join(format!("pplay-rows-{}-{}-{}", std::process::id(), Date::now().since_1970(), COUNT.get()))
}

fn maker(shelves: &Rc<Shelves>, only: Option<&'static str>) -> RowMaker { RowMaker::new(RowsFor { only, ..shelves.rows("2026-06-01", None) }) }

fn next(maker: &Rc<RowMaker>, count: usize, seen: SeenTitles) -> RowAnswer {
    let maker = maker.clone();
    run_until(async move { maker.next(count, &seen).await })
}

fn made(maker: RowMaker, count: usize) -> Vec<MadeRow> { next(&Rc::new(maker), count, SeenTitles::default()).rows }
fn seen(ids: impl IntoIterator<Item = String>) -> SeenTitles { SeenTitles { ids: Arc::new(ids.into_iter().collect()), ..SeenTitles::default() } }

#[test]
fn makes_a_few_at_a_time_with_the_most_watched_first() {
    let shelves = Rc::new(Shelves::default());
    let answer = next(&Rc::new(maker(&shelves, None)), 5, SeenTitles::default());
    assert!(answer.rows.len() == 5 && !answer.has_failed && !answer.is_over);
    assert_eq!([&answer.rows[0].name, &answer.rows[1].name], ["Good places to start", "Trending now"]);
    let watched: Vec<i64> = answer.rows[1].items.iter().filter_map(|item| item.release.as_ref()?.parse().ok()).collect();
    assert!(watched[..8].iter().sum::<i64>() > watched[watched.len() - 8..].iter().sum());
    // Only what these need was asked for, not every list there is.
    assert!(shelves.asked.get() < 40);
}

#[test]
fn some_rows_have_wide_artwork() {
    let rows = made(maker(&Rc::default(), Some("movie")), 12);
    assert!(!rows[0].is_wide);
    let wide: Vec<usize> = (0..rows.len()).filter(|place| rows[*place].is_wide).collect();
    assert!(wide.first() == Some(&1) && wide.windows(2).all(|two| two[1] - two[0] == 4), "{wide:?}");
    let title = &rows[1].items[0];
    assert!(title.background.as_ref().unwrap().as_str().ends_with(&format!("/{}-wide.jpg", title.id)) && title.logo.is_some());
    assert_eq!(crate::shell::TitleRef::from(title).background, title.background);
}

#[test]
fn leaves_out_what_the_viewer_has_seen() {
    let first = made(maker(&Rc::default(), None), 1).remove(0);
    let ids: Vec<String> = first.items.iter().take(3).map(|item| item.id.clone()).collect();
    let again = next(&Rc::new(maker(&Rc::default(), None)), 1, seen(ids.clone())).rows.remove(0);
    assert!(!again.items.iter().any(|item| ids.contains(&item.id)));
}

#[test]
fn goes_on_until_the_lists_end() {
    let maker = Rc::new(maker(&Rc::default(), Some("movie")));
    let (mut rows, mut is_over) = (Vec::new(), false);
    while !is_over && rows.len() < 3000 {
        let answer = next(&maker, 20, SeenTitles::default());
        rows.extend(answer.rows);
        is_over = answer.is_over;
        if answer.has_failed { break }
    }
    assert!(is_over);
    assert!(rows.len() > 60);
    let count = |of: fn(&MadeRow) -> &String| rows.iter().map(of).collect::<FxHashSet<_>>().len();
    assert!(count(|row| &row.id) == rows.len() && count(|row| &row.name) == rows.len());
    assert!(rows.iter().all(|row| row.items.len() >= 5 && row.items.iter().map(|item| &item.id).collect::<FxHashSet<_>>().len() == row.items.len()));
    assert!(rows.last().unwrap().name.starts_with("More "));
}

#[test]
fn waits_when_the_lists_dont_answer() {
    let shelves = Rc::new(Shelves::default());
    let maker = Rc::new(maker(&shelves, None));
    shelves.is_down.set(true);
    let nothing = next(&maker, 5, SeenTitles::default());
    assert!(nothing.rows.is_empty() && nothing.has_failed && !nothing.is_over);
    shelves.is_down.set(false);
    assert_eq!(next(&maker, 5, SeenTitles::default()).rows.len(), 5);
}

// On the page

fn wait(rows: &'static EndlessRows, count: usize) {
    run_until(async move { for _ in 0..1000 { if rows.rows().len() >= count { break } millis(5).await } });
    assert_eq!(rows.rows().len(), count);
}

fn endless() -> &'static EndlessRows {
    Settings::alone();
    let shelves = Rc::new(Shelves::default());
    let make = move |_: Option<HomeKind>, viewer: &Viewer| RowMaker::new(RowsFor {
        watching: viewer.watching.clone(), loved: viewer.own.clone(), ..shelves.rows(&viewer.day, None)
    });
    Box::leak(Box::new(EndlessRows::new(None, make)))
}

fn now<R: 'static>(work: impl Future<Output = R> + 'static) -> R { run_until(work) }
fn place(rows: &'static EndlessRows, place: usize) { let id = rows.rows()[place].id.clone(); rows.reached(&id, &SeenTitles::default()) }
fn ids(rows: &EndlessRows) -> Vec<String> { rows.rows().iter().map(|row| row.id.clone()).collect() }

#[test]
fn more_come_near_the_end_and_they_start_again_the_next_day() {
    let (rows, nothing) = (endless(), SeenTitles::default());
    let mut viewer = Viewer { owner: "a".into(), day: "2026-06-01".into(), ..Viewer::default() };
    rows.open(viewer.clone(), &nothing);
    wait(rows, 5);
    place(rows, 0); // far from the end
    now(millis(50));
    assert_eq!(rows.rows().len(), 5);
    place(rows, 3);
    wait(rows, 10);
    // The same page again, a moment later.
    rows.open(viewer.clone(), &nothing);
    assert_eq!(rows.rows().len(), 10);
    viewer.day = "2026-06-02".into();
    rows.open(viewer.clone(), &nothing);
    assert!(rows.rows().is_empty());
    wait(rows, 5);
    // Letterboxd's answer came after the first rows did.
    viewer.loved = Arc::new(vec![AlikeTitle { rating: Some(8.0), ..title("ttmovieDrama00") }]);
    rows.open(viewer, &nothing);
    assert!(rows.rows().is_empty());
    wait(rows, 5);
}

#[test]
fn what_is_loved_gets_a_row_below_what_was_seen() {
    let (rows, nothing) = (endless(), SeenTitles::default());
    let mut viewer = Viewer { owner: "a".into(), day: "2026-06-01".into(), ..Viewer::default() };
    rows.open(viewer.clone(), &nothing);
    wait(rows, 5);
    place(rows, 1);
    wait(rows, 10);
    let (before, film) = (ids(rows), title("ttmovieDrama00"));
    let love = |title: &AlikeTitle, is_still: bool| {
        let title = title.clone(); now(async move { rows.love(&title, &SeenTitles::default(), || is_still).await })
    };
    assert!(love(&film, true));
    let mut after = before.clone();
    after.insert(2, HomeIdea::loved(&film).id);
    assert_eq!(ids(rows), after);
    assert!(!rows.rows()[2].items.iter().any(|item| item.id == film.id));
    // Neither a second time nor for the thumb itself do the rows start again.
    assert!(love(&film, true));
    viewer.own = vec![film.clone()];
    rows.open(viewer, &nothing);
    assert_eq!(rows.rows().len(), 11);
    // Taken back before it was seen.
    rows.forget(&film.id);
    assert_eq!(ids(rows), before);
    // Taken back while it was made.
    assert!(!love(&film, false));
    assert_eq!(ids(rows), before);
    // Without a connection and without lists there is none, and nothing says that there is.
    assert!(!love(&AlikeTitle { genres: vec!["No such genre".into()], ..title("x") }, true));
    assert_eq!(rows.rows().len(), 10);
}

#[test]
fn the_lowest_place_goes_up_with_the_viewer() {
    assert_eq!(EndlessRows::lowest(None, 3), 3);
    assert_eq!(EndlessRows::lowest(Some(3), 5), 5);
    assert_eq!(EndlessRows::lowest(Some(20), 5), 11);
    assert_eq!(EndlessRows::lowest(Some(7), 5), 7);
}

// With the real table, as in the app.

/// Interstellar, Inception, Blade Runner 2049 ...
const SPACE: [&str; 7] = ["tt0816692", "tt1375666", "tt1856101", "tt0133093", "tt3659388", "tt0475784", "tt5753856"];

fn tasteful(count: usize, only: Option<&'static str>, ids: &[&str], day: &str) -> Vec<MadeRow> {
    let table = TasteTable::shared();
    let liked = SPACE.iter().filter_map(|id| table.titles.iter().find(|title| title.id == *id)).map(|title| Sign { title: title.clone(), weight: 1.0 })
        .collect();
    let taste = Arc::new(TasteOrder::new(&Taste::new(liked, Vec::new()), table));
    let maker = RowMaker::new(RowsFor {
        only, taste: Rc::new(move || { let taste = taste.clone(); Box::pin(async { taste }) }),
        chart: Rc::new(|| Box::pin(async { TasteTable::shared().titles[TasteTable::shared().titles.len() - 30..].to_vec() })),
        ..Rc::new(Shelves::default()).rows(day, Some(TasteTable::shared))
    });
    next(&Rc::new(maker), count, seen(ids.iter().map(|id| (*id).to_owned()))).rows
}

#[test]
fn the_best_for_the_viewer_comes_first() {
    let rows = tasteful(40, None, &SPACE, "2026-06-01");
    let first = &rows[0];
    assert!(first.name == "Top picks for you" && first.items.len() >= 20);
    assert!(!rows.iter().flat_map(|row| &*row.items).any(|item| SPACE.contains(&item.id.as_str())));
    assert!(first.items.iter().any(|item| item.r#type == "series") && first.items.iter().any(|item| item.r#type == "movie"));
    let names: Vec<&String> = first.items.iter().map(|item| &item.name).collect();
    assert!(first.items.iter().filter(|item| item.genres.iter().any(|genre| genre == "Sci-Fi" || genre == "Mystery")).count() >= 10, "{names:?}");
    let moods: Vec<&str> = rows.iter().filter_map(|row| row.id.strip_prefix("mood/")).collect();
    assert!(moods.len() >= 12, "{moods:?}");
    let fitting = ["cerebralscifi", "space", "aibots", "puzzles", "twists", "dystopia", "timetravel", "mysterybox", "beauty"];
    assert!(moods[..8].iter().filter(|mood| fitting.contains(mood)).count() >= 4, "{moods:?}");
}

#[test]
fn nothing_comes_twice_among_the_first_rows() {
    let rows = tasteful(12, None, &[], "2026-06-01");
    let ids: Vec<&String> = rows.iter().filter(|row| !row.id.starts_with("like") && !row.id.starts_with("person")).flat_map(|row| &*row.items)
        .map(|item| &item.id).collect();
    assert_eq!(ids.iter().collect::<FxHashSet<_>>().len(), ids.len());
}

#[test]
fn series_alone_have_only_series() {
    assert!(tasteful(15, Some("series"), &[], "2026-06-01").iter().flat_map(|row| &*row.items).all(|item| item.r#type == "series"));
}

#[test]
fn another_day_has_others() {
    let (one, two) = (tasteful(10, None, &[], "2026-06-01"), tasteful(10, None, &[], "2026-06-02"));
    let ids = |rows: &[MadeRow]| rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
    assert!(ids(&one) != ids(&two) && one[0].items != two[0].items);
}
