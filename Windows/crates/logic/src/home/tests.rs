use super::*;
use crate::core::{About, AboutVideo, BoardRow, Described, KeptTitle, LoadState, Poster, Url, described};
use crate::shell::TitleRef;
use pplay_base::{AppLanguage, Date, Settings};
use std::path::PathBuf;
use std::sync::Arc;

fn film(id: &str) -> Poster {
    Poster { id: id.into(), r#type: "movie".into(), name: format!("Film {id}"), poster: url(&format!("https://films.example/{id}.jpg")), ..Poster::default() }
}

fn url(address: &str) -> Option<Url> { Url::parse(address).ok() }

fn row(id: &str, state: LoadState, items: &[&str]) -> BoardRow {
    BoardRow {
        id: id.into(),
        name: "Popular".into(),
        r#type: "movie".into(),
        addon: "Films".into(),
        state,
        problem: None,
        items: Arc::new(items.iter().map(|id| film(id)).collect()),
    }
}

fn ready(id: &str, items: &[&str]) -> BoardRow { row(id, LoadState::Ready, items) }
fn of_type(r#type: &str, row: BoardRow) -> BoardRow { BoardRow { r#type: r#type.into(), ..row } }
fn named(name: &str, row: BoardRow) -> BoardRow { BoardRow { name: name.into(), ..row } }

fn kept(id: &str) -> KeptTitle { KeptTitle { id: id.into(), r#type: "movie".into(), name: "Kestrel Station".into(), progress: 0.4, ..KeptTitle::default() } }

fn episode(id: &str, season: i64, episode: i64) -> KeptTitle {
    KeptTitle { r#type: "series".into(), video: Some(format!("{id}:{season}:{episode}")), season: Some(season), episode: Some(episode), ..kept(id) }
}

fn about(id: &str) -> About {
    About {
        id: id.into(),
        r#type: "movie".into(),
        state: LoadState::Ready,
        background: url(&format!("https://films.example/{id}-wide.jpg")),
        ..About::default()
    }
}

fn in_state(state: LoadState, about: About) -> About { About { state, ..about } }
fn without_picture(about: About) -> About { About { background: None, ..about } }
fn series(about: About) -> About { About { r#type: "series".into(), ..about } }

fn board(rows: Vec<BoardRow>) -> HomeNow { HomeNow { board: Arc::new(rows), ..HomeNow::default() } }
fn shown(now: &HomeNow) -> HomeShown { HomeShown::new(now, None) }
fn after(now: &HomeNow, before: &HomeShown) -> HomeShown { HomeShown::new(now, Some(before)) }

fn ids(rows: &[Row]) -> Vec<&str> { rows.iter().map(|row| row.id.as_str()).collect() }
fn posters(row: &Row) -> Vec<&str> { row.items.iter().map(|poster| poster.id.as_str()).collect() }
fn featured(shown: &HomeShown) -> Option<&str> { shown.featured.as_ref().map(|title| title.id.as_str()) }
fn wanted(all: &[Described]) -> Vec<&str> { all.iter().map(|one| one.id.as_str()).collect() }
fn others(shown: &HomeShown) -> Vec<String> { shown.other_cards().into_iter().map(|card| card.title.id).collect() }
fn order(ids: &[&str]) -> HomeOrder { HomeOrder { ids: texts(ids), ..HomeOrder::default() } }
fn texts(all: &[&str]) -> Vec<String> { all.iter().map(|one| (*one).to_owned()).collect() }
fn card(title: KeptTitle) -> HomeKept { HomeKept { title, about: None } }

/// A file of its own, gone with it.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place { Place(std::env::temp_dir().join(format!("pplay-home-{name}-{}", std::process::id()))) }
    fn file(&self) -> PathBuf { self.0.join("Home.json") }
}

impl Drop for Place { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

// Rows

#[test]
fn rows_keep_the_cores_order() {
    let before = shown(&board(vec![ready("b", &["2"]), ready("a", &["1"])]));
    let now = after(&board(vec![row("a", LoadState::Waiting, &[]), ready("c", &["3"]), ready("b", &["4"])]), &before);
    assert_eq!(ids(&now.rows), ["a", "c", "b"]);
    assert_eq!(now.rows.iter().map(|row| row.place).collect::<Vec<_>>(), [Some(0), Some(1), Some(2)]);
    assert_eq!(now.rows.iter().map(posters).collect::<Vec<_>>(), [["1"], ["3"], ["4"]]);
    assert_eq!(now.rows.iter().map(|row| row.is_waiting).collect::<Vec<_>>(), [true, false, false]);
}

#[test]
fn a_row_without_an_answer_shows_what_was_saved() {
    let before = shown(&board(vec![ready("a", &["1", "2"])])).lasting();
    for state in [LoadState::Waiting, LoadState::Loading, LoadState::Failed] {
        assert_eq!(posters(&after(&board(vec![row("a", state, &[])]), &before).rows[0]), ["1", "2"], "{state:?}");
    }
}

/// The next rows on the page are asked for with the one that comes into sight, and never all of them.
#[test]
fn rows_are_asked_for_before_they_are_in_sight() {
    let all: Vec<BoardRow> = ["a", "b", "c", "d", "e"].iter().map(|id| row(id, LoadState::Waiting, &[])).collect();
    let usual = shown(&board(all.clone())).rows;
    assert_eq!(HomeShown::ahead(Some("a"), &usual, 2), [1, 2]);
    assert_eq!(HomeShown::ahead(None, &usual, 3), [0, 1, 2]);
    assert!(HomeShown::ahead(Some("e"), &usual, 2).is_empty() && HomeShown::ahead(Some("gone"), &usual, 2).is_empty());
    // The viewer's order counts, not the core's.
    let own = shown(&HomeNow { order: order(&["d", "a", "e", "b", "c"]), ..board(all.clone()) }).rows;
    assert_eq!(HomeShown::ahead(Some("d"), &own, 2), [0, 4]);
    // Those that are there or on their way bring in no others.
    let some = shown(&board(vec![all[0].clone(), row("b", LoadState::Loading, &[]), ready("c", &["1"]), all[3].clone(), all[4].clone()])).rows;
    assert!(HomeShown::ahead(Some("a"), &some, 2).is_empty());
    assert_eq!(HomeShown::ahead(Some("b"), &some, 2), [3]);
    // One that is only remembered has no place yet.
    assert!(HomeShown::ahead(None, &after(&HomeNow::default(), &shown(&board(vec![ready("a", &["1"])]))).rows, 2).is_empty());
}

/// Nothing comes in above what someone looks at.
#[test]
fn late_rows_go_below_what_was_in_sight() {
    let (seen, usual) = (SeenRows::default(), HomeOrder::default());
    let four = texts(&["a", "b", "c", "d"]);
    assert_eq!(seen.order(four.clone(), &usual), four);
    for id in ["a", "b"] { seen.came(id, &four, &usual) }
    let late = texts(&["a", "coming", "b", "c", "made", "d"]);
    let now = seen.order(late.clone(), &usual);
    assert_eq!(now, ["a", "b", "coming", "c", "made", "d"]);
    // Whoever goes on down and back up finds them where they were, and one that is gone just goes.
    seen.left("a");
    for id in ["coming", "c"] { seen.came(id, &now, &usual) }
    assert_eq!(seen.order([texts(&["x"]), late.clone()].concat(), &usual), ["a", "b", "coming", "c", "x", "made", "d"]);
    assert_eq!(seen.order(texts(&["a", "coming", "c", "d"]), &usual), ["a", "coming", "c", "d"]);
    // The viewer's own order counts at once.
    assert_eq!(seen.order(texts(&["d", "c", "b", "a"]), &order(&["d", "c", "b", "a"])), ["d", "c", "b", "a"]);
    seen.start_again();
    assert_eq!(seen.order(late.clone(), &usual), late);
}

#[test]
fn empty_rows_and_failed_ones_with_nothing_saved_go() {
    let before = shown(&board(vec![ready("a", &["1"])]));
    let now =
        after(&board(vec![row("a", LoadState::Empty, &[]), row("b", LoadState::Failed, &[]), ready("c", &[]), row("d", LoadState::Loading, &[])]), &before);
    assert_eq!(ids(&now.rows), ["d"]);
    assert!(now.rows[0].items.is_empty());
    assert_eq!(now.rows[0].place, Some(3));
}

#[test]
fn saved_rows_stand_in_until_the_board_is_open() {
    let before = shown(&board(vec![ready("a", &["1"])]));
    assert_eq!(after(&HomeNow::default(), &before).rows.iter().map(|row| row.place).collect::<Vec<_>>(), [None]);
    assert!(after(&HomeNow { gives_rows: false, ..HomeNow::default() }, &before).rows.is_empty());
}

/// Such as "TorBox Torrents, other".
#[test]
fn rows_of_files_come_last() {
    let files = of_type("other", ready("files", &["f"]));
    let early = shown(&board(vec![
        files.clone(),
        row("a", LoadState::Loading, &[]),
        of_type("other", ready("more files", &["g"])),
        of_type("series", row("b", LoadState::Loading, &[])),
    ]));
    assert_eq!(ids(&early.rows), ["a", "b", "files", "more files"]);
    assert_eq!(early.rows.iter().map(|row| row.place).collect::<Vec<_>>(), [Some(1), Some(3), Some(0), Some(2)]);
    assert_eq!(featured(&early), None); // the films are still on the way
    assert_eq!(ids(&after(&HomeNow::default(), &early.lasting()).rows), ["files", "more files"]);
    assert_eq!(featured(&after(&board(vec![files.clone(), ready("a", &["1"])]), &early)), Some("1"));
    assert_eq!(featured(&shown(&board(vec![files]))), Some("f"));
}

#[test]
fn the_viewers_order_comes_first() {
    let all = vec![ready("a", &["1"]), of_type("other", ready("files", &["f"])), ready("b", &["2"]), ready("c", &["3"])];
    let mut now = board(all.clone());
    let usual = shown(&now).rows;
    assert_eq!(ids(&usual), ["a", "b", "c", "files"]);
    now.order.move_row("files", 0, usual.clone());
    now.order.hidden = std::iter::once("a".to_owned()).collect();
    let own = shown(&now);
    assert_eq!(ids(&own.rows), ["files", "b", "c"]);
    assert_eq!(featured(&own), Some("2")); // files aren't featured, wherever they are
    assert_eq!(own.rows.iter().map(|row| row.place).collect::<Vec<_>>(), [Some(1), Some(2), Some(3)]);
    // One that is new comes after the one it usually comes after, and one that is gone keeps its place.
    now.board = Arc::new(vec![all[2].clone(), ready("new", &["4"]), all[3].clone()]);
    assert_eq!(ids(&shown(&now).rows), ["b", "new", "c"]);
    now.order.move_row("c", 0, usual[1..=2].to_vec());
    now.board = Arc::new(all);
    assert_eq!(shown(&now).rows[0].id, "c");
    assert_eq!(now.order.ids.len(), 4);
    now.order.move_row("c", 9, usual);
    assert_eq!(now.order.ids[0], "c");
}

#[test]
fn the_order_is_read_back() {
    Settings::alone();
    assert!(HomeOrder::saved().is_usual());
    let own = HomeOrder { hidden: std::iter::once("c".to_owned()).collect(), leads_with_new: true, shows_library: false, ..order(&["b", "a"]) };
    own.save();
    assert_eq!(HomeOrder::saved(), own);
    // One that an older version saved.
    Settings::set(HomeOrder::KEY, br#"{"ids": ["b"], "hidden": []}"#.to_vec());
    assert_eq!(HomeOrder::saved(), order(&["b"]));
    HomeOrder::default().save();
    assert!(!Settings::has(HomeOrder::KEY));
}

#[test]
fn a_title_is_in_a_row_once() { assert_eq!(posters(&shown(&board(vec![ready("a", &["1", "2", "1"])])).rows[0]), ["1", "2"]) }

// The featured title

#[test]
fn what_is_being_watched_is_featured() {
    let now = HomeNow { kept: Arc::new(vec![episode("k", 1, 2), kept("l")]), about: Arc::new(vec![series(about("k"))]), ..board(vec![ready("a", &["1"])]) };
    let shown = shown(&now);
    let title = shown.featured.as_ref().unwrap();
    assert_eq!((title.id.as_str(), title.video.as_deref()), ("k", Some("k:1:2")));
    assert_eq!(title.background, url("https://films.example/k-wide.jpg"));
    assert_eq!(shown.wanted(&[]), [described("series", "k", Some("k:1:2")), described("movie", "l", None), described("movie", "1", None)]);
    assert_eq!(shown.rows_below(), shown.rows);
}

#[test]
fn or_else_the_first_poster_with_a_wide_picture() {
    let mut now = board(vec![row("a", LoadState::Loading, &[]), ready("b", &["1", "2", "3"])]);
    assert_eq!(featured(&shown(&now)), Some("1"));
    now.about = Arc::new(vec![in_state(LoadState::Loading, about("1")), about("2")]);
    assert_eq!(featured(&shown(&now)), Some("1")); // its answer is still on the way
    now.about = Arc::new(vec![without_picture(about("1")), about("2")]);
    let second = shown(&now);
    assert_eq!(featured(&second), Some("2"));
    assert_eq!(posters(second.rows_below().last().unwrap()), ["1", "3"]);
    now.about = Arc::new(vec![without_picture(about("1")), in_state(LoadState::Failed, about("2")), in_state(LoadState::Empty, about("3"))]);
    assert_eq!(featured(&shown(&now)), Some("1"));
}

#[test]
fn the_viewer_can_have_something_new_at_the_top() {
    AppLanguage::set("en");
    let mut now = HomeNow { kept: Arc::new(vec![kept("k")]), about: Arc::new(vec![about("k"), about("1")]), ..board(vec![ready("a", &["k", "1", "2"])]) };
    now.order.leads_with_new = true;
    let new = shown(&now);
    assert_eq!(featured(&new), Some("1")); // not what they are in the middle of
    let card = new.featured_card().unwrap();
    assert!(card.kept.is_none() && card.play_label() == "Play");
    assert_eq!(new.kept_cards().iter().map(HomeKept::id).collect::<Vec<_>>(), ["k"]);
    let mut asked = wanted(&new.wanted(&[])).into_iter().map(str::to_owned).collect::<Vec<_>>();
    asked.sort();
    assert_eq!(asked, ["1", "2", "k"]);
    assert_eq!(posters(&new.rows_below()[0]), ["k", "2"]);
    // Without anything new it stays as it was.
    now.board = Arc::default();
    assert_eq!(featured(&shown(&now)), Some("k"));
}

/// What someone goes on with stays the first, and what isn't known yet isn't among the others.
#[test]
fn others_stand_beside_the_featured_title() {
    let mut now = HomeNow {
        kept: Arc::new(vec![kept("k")]),
        about: Arc::new(vec![about("k"), about("1"), in_state(LoadState::Loading, about("2")), without_picture(about("3")), about("4"), about("6")]),
        ..board(vec![ready("a", &["1", "2", "3", "4", "5", "6"])])
    };
    let first = shown(&now);
    assert_eq!(featured(&first), Some("k"));
    assert_eq!(others(&first), ["1", "4"]);
    assert!(first.other_cards().iter().all(|card| card.title.background.is_some() && !card.is_deciding()));
    // They are there from what was saved, too.
    assert_eq!(others(&after(&HomeNow { kept: now.kept.clone(), ..HomeNow::default() }, &first.lasting())), ["1", "4"]);
    now.kept = Arc::default();
    let new = shown(&now);
    assert_eq!(featured(&new), Some("1"));
    assert_eq!(others(&new), ["4"]);
    assert!(shown(&HomeNow { about: Arc::new(vec![about("1")]), ..board(vec![ready("a", &["1"])]) }).other_cards().is_empty());
}

#[test]
fn what_waits_in_the_library_has_a_row() {
    let waiting = KeptTitle { r#type: "series".into(), season: Some(1), ..kept("s") };
    let mut now = HomeNow { to_watch: Arc::new(vec![kept("w"), waiting]), ..board(vec![ready("a", &["1"])]) };
    let to_watch = |shown: HomeShown| shown.to_watch.map(|all| all.iter().map(|poster| poster.id.clone()).collect::<Vec<_>>());
    assert_eq!(to_watch(shown(&now)), Some(texts(&["w", "s"])));
    assert_eq!(to_watch(shown(&now).only(HomeKind::Films)), Some(texts(&["w"])));
    now.order.shows_library = false;
    assert_eq!(to_watch(shown(&now)), Some(Vec::new()));
}

#[test]
fn only_the_first_twelve_are_asked_about() {
    let twenty: Vec<String> = (0..20).map(|number| number.to_string()).collect();
    let now = HomeNow { kept: Arc::new(twenty.iter().map(|id| kept(id)).collect()), ..HomeNow::default() };
    assert_eq!(wanted(&shown(&now).wanted(&[])), twenty[..12]);
}

#[test]
fn what_was_known_of_a_title_stays_until_there_is_more() {
    let video = AboutVideo { id: "k:1:2".into(), title: "Night Shift".into(), ..AboutVideo::default() };
    let now = |about: About| HomeNow { kept: Arc::new(vec![episode("k", 1, 2)]), about: Arc::new(vec![about]), ..HomeNow::default() };
    let before = shown(&now(About { video: Some(video.clone()), ..series(about("k")) }));
    let loading = after(&now(About { in_library: true, ..in_state(LoadState::Loading, without_picture(series(about("k")))) }), &before);
    assert!(loading.about[0].background.is_some() && loading.about[0].in_library);
    assert_eq!(after(&now(series(about("k"))), &before).about[0].video.as_ref(), Some(&video));
}

// Films or series alone

#[test]
fn each_kind_has_a_featured_title_of_its_own() {
    let mut now = HomeNow {
        kept: Arc::new(vec![kept("k")]),
        about: Arc::new(vec![about("k")]),
        ..board(vec![ready("a", &["1", "2"]), of_type("series", ready("b", &["8", "9"]))])
    };
    let (films, series) = (shown(&now).only(HomeKind::Films), shown(&now).only(HomeKind::Series));
    assert!(featured(&films) == Some("k") && ids(&films.rows) == ["a"] && films.kept.len() == 1);
    assert!(featured(&series) == Some("8") && ids(&series.rows) == ["b"] && series.kept.is_empty());
    // Only what is looked at is asked about.
    assert_eq!(wanted(&shown(&now).wanted(&[])), ["k", "1", "2"]);
    assert_eq!(wanted(&shown(&now).wanted(&[HomeKind::Films])), ["k", "1", "2"]);
    assert_eq!(wanted(&shown(&now).wanted(&[HomeKind::Series])), ["k", "8", "9", "1", "2"]);
    now.alone = vec![HomeKind::Series];
    now.about = Arc::new(vec![about("k"), without_picture(about("8"))]);
    assert_eq!(shown(&now).about.len(), 2);
}

// Numbers

#[test]
fn only_what_is_popular_has_numbers() {
    let twelve: Vec<String> = (1..=12).map(|number| number.to_string()).collect();
    let ten: Vec<&str> = twelve.iter().map(String::as_str).collect();
    let rows = vec![
        named("New", ready("c", &ten)),
        ready("a", &ten),
        ready("b", &ten),
        of_type("series", row("d", LoadState::Loading, &[])),
        of_type("series", ready("e", &["1"])),
    ];
    assert_eq!(HomeShown::ranked(&shown(&board(rows)).rows), ["a", "d"]);
    assert!(HomeShown::ranked(&shown(&board(vec![ready("a", &["1", "2"])])).rows).is_empty());
    // The first one keeps its number below the card that shows it.
    assert_eq!(shown(&board(vec![ready("a", &ten)])).rows_below()[0].items.len(), 12);
}

// Accounts

#[test]
fn another_account_starts_with_nothing() {
    let (one, two) = (HomeShown::owner_of(Some("one@example.com")), HomeShown::owner_of(Some("two@example.com")));
    assert!(one != two && !one.contains("example"));
    let of = |owner: Option<&str>| HomeNow { owner: owner.map(str::to_owned), ..HomeNow::default() };
    let before = shown(&HomeNow { owner: Some(one.clone()), ..board(vec![ready("a", &["1"])]) });
    assert_eq!(after(&of(Some(&one)), &before).rows.len(), 1);
    assert_eq!(after(&of(None), &before).rows.len(), 1); // still signing in
    assert!(after(&of(Some(&two)), &before).rows.is_empty());
    assert!(after(&of(Some(HomeShown::GUEST)), &before).rows.is_empty());
}

// The file

#[test]
fn what_was_shown_is_read_back() {
    let place = Place::new("back");
    assert!(HomeShown::read(&place.file()).is_none());
    let now =
        HomeNow { kept: Arc::new(vec![kept("k")]), about: Arc::new(vec![about("k")]), ..board(vec![ready("a", &["1"]), row("b", LoadState::Loading, &[])]) };
    let lasting = shown(&now).lasting();
    assert_eq!(ids(&lasting.rows), ["a"]);
    lasting.write(&place.file()).unwrap();
    assert_eq!(HomeShown::read(&place.file()), Some(lasting));
}

#[test]
fn a_damaged_or_older_file_counts_as_none() {
    let place = Place::new("damaged");
    std::fs::create_dir_all(&place.0).unwrap();
    std::fs::write(place.file(), br#"{"version": 1, "rows": ["#).unwrap();
    assert!(HomeShown::read(&place.file()).is_none());
    HomeShown { version: 0, ..HomeShown::default() }.write(&place.file()).unwrap();
    assert!(HomeShown::read(&place.file()).is_none());
}

// Words

#[test]
fn rows_have_names_for_people() {
    AppLanguage::set("en");
    for (name, r#type, expected) in [
        ("Popular", "movie", "Popular films"), ("Popular", "series", "Popular series"), ("Popular movies", "movie", "Popular movies"),
        ("TV of the week", "series", "TV of the week"), ("Popular", "anime", "Popular, anime"), ("Anime", "anime", "Anime"), ("", "movie", "Films"),
        ("Filmmakers", "movie", "Filmmakers"), ("Something lighter", "movie", "Something lighter"), ("Late night", "movie", "Late night"),
        ("Top 100", "movie", "Top 100 films"), ("Sci-Fi", "series", "Sci-Fi series"),
    ] {
        assert_eq!(HomeWords::row(name, r#type, false), expected);
    }
}

#[test]
fn the_kind_tells_rows_with_one_name_apart() {
    AppLanguage::set("en");
    let (films, series, other) =
        (named("Netflix", ready("a", &["1"])), named("Netflix ", of_type("series", ready("b", &["2"]))), named("Late night", ready("c", &["3"])));
    let names = |rows: Vec<BoardRow>| shown(&board(rows)).rows.into_iter().map(|row| row.name).collect::<Vec<_>>();
    assert_eq!(names(vec![films.clone(), series, other.clone()]), ["Netflix films", "Netflix series", "Late night"]);
    assert_eq!(names(vec![films, other]), ["Netflix", "Late night"]);
}

#[test]
fn lengths_are_in_hours() {
    AppLanguage::set("en");
    for (text, expected) in [
        ("118 min", "1 h 58 min"),
        ("126", "2 h 6 min"),
        ("1h 58min", "1 h 58 min"),
        ("2 hours", "2 h"),
        ("47 min", "47 min"),
        ("1 hr 5 minutes", "1 h 5 min"),
        ("1:58:00", "1:58:00"),
        ("99999999999999999999", "99999999999999999999"),
    ] {
        assert_eq!(HomeWords::runtime(text).as_deref(), Some(expected));
    }
}

#[test]
fn a_story_is_on_one_line() {
    assert_eq!(HomeWords::story("One line\n without  an end ").as_deref(), Some("One line without an end"));
    assert_eq!(HomeWords::story(" \n"), None);
}

#[test]
fn facts_are_genre_length_and_year() {
    AppLanguage::set("en");
    let mut title = about("1");
    assert!(HomeWords::facts(&title).is_empty());
    (title.genres, title.runtime, title.release) = (texts(&["Mystery", "Drama"]), Some("118 min".into()), Some("2025".into()));
    assert_eq!(HomeWords::facts(&title), ["Mystery", "1 h 58 min", "2025"]);
    (title.seasons, title.release) = (Some(2), Some("2019-2023".into()));
    assert_eq!(HomeWords::facts(&title), ["Mystery", "2 seasons", "2019"]);
    title.rating = Some("8".into());
    let mut card = HomeFeatured { title: TitleRef::new("series", "1", "One"), about: Some(Arc::new(title)), kept: None };
    assert_eq!(card.imdb().as_deref(), Some("8.0"));
    card.about = None;
    assert_eq!(card.imdb(), None);
}

#[test]
fn a_card_says_where_the_viewer_is() {
    AppLanguage::set("en");
    let one = card(KeptTitle { left: Some(29.0 * 60.0), ..episode("k", 1, 2) });
    assert_eq!(one.detail().as_deref(), Some("S1 E2, 29 min left"));
    assert_eq!(one.spoken(), "Kestrel Station, season 1 episode 2, 29 minutes left");
    assert_eq!(one.play_label(), "Continue S1 E2");
    assert_eq!(card(episode("k", 1, 2)).detail().as_deref(), Some("S1 E2"));
    // Every season is a title of its own on sites for anime.
    let anime = card(KeptTitle { video: Some("kitsu:7442:5".into()), episode: Some(5), ..kept("k") });
    assert!(
        anime.detail().as_deref() == Some("E5")
            && anime.play_label() == "Continue E5"
            && anime.spoken().contains("episode 5")
            && !anime.spoken().contains("season")
    );
    assert_eq!(card(KeptTitle { left: Some(61.0 * 60.0), ..kept("k") }).spoken(), "Kestrel Station, 1 hour 1 minute left");
    assert_eq!(card(kept("k")).detail(), None);
}

#[test]
fn a_new_episode_is_looked_up_only_when_the_last_one_is_done() {
    AppLanguage::set("en");
    let done = card(KeptTitle { progress: 0.0, new_episodes: 1, ..episode("k", 1, 2) });
    assert!(done.detail().as_deref() == Some("New episode") && done.next().video.is_none() && done.play_label() == "Play");
    let next = card(KeptTitle { progress: 0.000_000_4, new_episodes: 1, ..episode("k", 1, 3) });
    assert!(next.next().video.as_deref() == Some("k:1:3") && next.play_label() == "Play S1 E3");
    let halfway = card(KeptTitle { new_episodes: 2, ..episode("k", 1, 2) });
    assert!(
        halfway.detail().as_deref() == Some("2 new episodes") && halfway.next().video.as_deref() == Some("k:1:2") && halfway.play_label() == "Continue S1 E2"
    );
}

#[test]
fn a_card_shows_the_episode_and_or_else_the_film_and_or_else_the_poster() {
    Settings::alone();
    AppLanguage::set("en");
    let (still, poster) = (url("https://films.example/still.jpg"), url("https://films.example/poster.jpg"));
    let title = KeptTitle { poster: poster.clone(), ..episode("k", 1, 2) };
    let mut more = series(about("k"));
    more.video = Some(AboutVideo { id: "k:1:2".into(), title: "Night Shift".into(), thumbnail: still.clone(), ..AboutVideo::default() });
    let card = |about: Option<&About>| HomeKept { title: title.clone(), about: about.map(|about| Arc::new(about.clone())) };
    assert_eq!(card(Some(&more)).still().and_then(|still| still.given), still);
    // What stands in when nothing is there.
    assert_eq!(card(Some(&more)).next().background, more.background);
    assert_eq!(card(Some(&more)).film().detail.as_deref(), Some("S1 E2, Night Shift"));
    more.video.as_mut().unwrap().id = "k:1:1".into();
    assert_eq!(card(Some(&more)).still(), None);
    assert!(card(None).next().poster == poster && !card(None).is_deciding());
    more.state = LoadState::Loading;
    assert!(card(Some(&more)).is_deciding());
}

// New titles

#[test]
fn a_poster_says_new_for_some_weeks() {
    let (first, last) = Newness::span(Date::from_iso("2026-03-08T21:00:00Z").unwrap());
    assert_eq!((first.as_str(), last.as_str()), ("2026-01-22", "2026-03-08"));
    let is_new = |day: &str| Newness::is_within(day, &first, &last);
    assert!(is_new("2026-03-08") && is_new("2026-01-22") && !is_new("2026-01-21"));
    assert!(!is_new("2026-03-09"), "it isn't out yet");
    assert!(!Newness::is_new(None));
}

// What the viewer thinks

fn drama(id: &str) -> Poster { Poster { genres: vec!["Drama".into()], ..film(id) } }
fn opinions() -> Opinions { Opinions::with(Box::leak(Box::new(Unwanted::new()))) }

#[test]
fn an_opinion_stays_after_a_restart_and_can_be_changed_and_taken_back() {
    Settings::alone();
    let first = opinions();
    first.say(Some(Thumb::Like), &drama("1"));
    first.say(Some(Thumb::Love), &drama("2"));
    first.say(Some(Thumb::Love), &drama("1"));
    assert_eq!(first.titles(Thumb::Love).iter().map(|title| title.id.as_str()).collect::<Vec<_>>(), ["1", "2"]);
    assert!(first.titles(Thumb::Like).is_empty());

    let next = opinions();
    assert_eq!((next.of("1"), next.of("2"), next.of("3")), (Some(Thumb::Love), Some(Thumb::Love), None));
    assert_eq!(next.titles(Thumb::Love)[0].genres, ["Drama"]);
    next.say(None, &drama("1"));
    next.say(None, &drama("2"));
    assert!(next.of("1").is_none() && !Settings::has(Opinions::KEY));
}

#[test]
fn a_title_is_never_both_liked_and_unwanted() {
    Settings::alone();
    let unwanted: &'static Unwanted = Box::leak(Box::new(Unwanted::new()));
    let opinions = Opinions::with(unwanted);
    opinions.say(Some(Thumb::Love), &drama("1"));
    opinions.say(Some(Thumb::Not), &drama("1"));
    assert!(unwanted.has("1") && unwanted.ids().len() == 1 && opinions.liked().is_empty() && opinions.of("1") == Some(Thumb::Not));
    opinions.say(Some(Thumb::Like), &drama("1"));
    assert!(unwanted.ids().is_empty() && opinions.of("1") == Some(Thumb::Like));
    // From the menu of its poster.
    opinions.say(Some(Thumb::Not), &drama("1"));
    unwanted.remove("1");
    assert_eq!(opinions.of("1"), None);
}

#[test]
fn the_oldest_opinions_go() {
    Settings::alone();
    let opinions = opinions();
    for number in 0..Opinions::MOST + 3 { opinions.say(Some(Thumb::Like), &drama(&number.to_string())) }
    assert!(opinions.liked().len() == Opinions::MOST && opinions.of("2").is_none() && opinions.of("3") == Some(Thumb::Like));
}

// What they don't want

#[test]
fn what_is_unwanted_stays_after_a_restart_and_can_be_taken_back() {
    Settings::alone();
    let first = Unwanted::new();
    for id in ["1", "2", "1"] { first.add(&film(id)) }
    assert_eq!(first.titles().iter().map(|title| title.id.as_str()).collect::<Vec<_>>(), ["2", "1"]);

    let next = Unwanted::new();
    assert_eq!(next.titles().iter().map(|title| title.name.as_str()).collect::<Vec<_>>(), ["Film 2", "Film 1"]);
    assert!(next.has("1") && next.has("2"));
    next.remove("2");
    assert!(Unwanted::new().has("1") && !Unwanted::new().has("2"));
    next.remove("1");
    assert!(!Settings::has(Unwanted::KEY));
}

fn without_the_first(rows: Vec<BoardRow>) -> HomeShown { shown(&HomeNow { unwanted: std::iter::once("1".to_owned()).collect(), ..board(rows) }) }

#[test]
fn home_does_not_show_them() {
    let shown = without_the_first(vec![ready("a", &["1", "2", "3"])]);
    assert_eq!(posters(&shown.rows[0]), ["2", "3"]);
    assert_eq!(featured(&shown), Some("2"));
}

#[test]
fn a_row_with_nothing_else_goes() { assert!(without_the_first(vec![ready("a", &["1"])]).rows.is_empty()) }

#[test]
fn a_row_that_still_loads_stays() { assert_eq!(without_the_first(vec![row("a", LoadState::Loading, &[])]).rows.len(), 1) }
