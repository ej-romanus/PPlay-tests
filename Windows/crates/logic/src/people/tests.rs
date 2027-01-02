use super::*;
use crate::anime::{Fetch, Now};
use crate::core::Url;
use pplay_base::Date;
use pplay_base::exec::run_until;
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

const FILE: &str = "Q2263\tTom Hanks\tTom Hanks 2016.jpg\tAmerican actor
Q208026\tTom Hardy\t\tEnglish actor
Q25191\tChristopher Nolan\tNolan.jpg\tBritish and American film director
Q43523\tHayao Miyazaki\t\tJapanese animator
Q39476\tPenélope Cruz\t\tSpanish actress
Q190998\tHeather Graham\t\t
broken";

fn finder() -> PeopleFinder { PeopleFinder::of(PeopleFinder::read(FILE.as_bytes()).into_iter().map(Cow::Owned)) }
fn names(words: &str) -> Vec<String> { finder().find(words).people.into_iter().map(|person| person.name).collect() }

#[test]
fn reads_who_is_shipped() {
    let people = PeopleFinder::read(FILE.as_bytes());
    assert_eq!(people.len(), 6);
    assert_eq!(people[0].about.as_deref(), Some("American actor"));
    assert_eq!(people[0].picture.as_ref().unwrap().as_str(), "https://commons.wikimedia.org/wiki/Special:FilePath/Tom%20Hanks%202016.jpg?width=250");
    assert!(people[5].about.is_none() && people[5].picture.is_none());
    assert!(PeopleFinder::shipped().len() > 1000);
}

#[test]
fn finds_people_by_parts_of_their_names() {
    assert_eq!(names("tom h"), ["Tom Hanks", "Tom Hardy"]);
    assert_eq!(names("nolan"), ["Christopher Nolan"]);
    assert_eq!(names("miyazaki"), ["Hayao Miyazaki"]);
    assert_eq!(names("penelope cruz"), ["Penélope Cruz"]);
    assert_eq!(names("christoper nolan"), ["Christopher Nolan"]);
}

#[test]
fn a_title_is_nobody() {
    assert!(names("heat").is_empty() && names("t").is_empty() && names("the").is_empty());
    assert!(!finder().find("nolan").is_sure);
    assert!(finder().find("tom hanks").is_sure);
}

// The people in a title, what else they did, and the films that belong together, from Wikidata's answers.

fn answer(rows: &[String]) -> Vec<u8> { format!(r#"{{"head": {{"vars": []}}, "results": {{"bindings": [{}]}}}}"#, rows.join(", ")).into_bytes() }

fn row(values: &[(&str, &str)]) -> String {
    let all: Vec<String> = values.iter().map(|(name, value)| format!(r#""{name}": {{"type": "literal", "value": "{value}"}}"#)).collect();
    format!("{{{}}}", all.join(", "))
}

fn cast() -> Vec<u8> {
    let one = ("person", "http://www.wikidata.org/entity/Q1");
    answer(&[
        row(&[one, ("name", "Zoë Kravitz"), ("about", "American actress")]),
        row(&[one, ("name", "Zoë Kravitz"), ("about", "American actress"),
              ("picture", "http://commons.wikimedia.org/wiki/Special:FilePath/Zo%C3%AB%20Kravitz%20%28cropped%29.jpg")]),
        row(&[one, ("name", "Zoë Kravitz"), ("picture", "http://commons.wikimedia.org/wiki/Special:FilePath/Another.jpg")]),
        row(&[("person", "http://www.wikidata.org/entity/Q2"), ("name", "Zoe Kravitz"), ("picture", "http://commons.wikimedia.org/wiki/Special:FilePath/Namesake.jpg")]),
        row(&[("person", "http://www.wikidata.org/entity/Q3"), ("name", "Somebody"), ("picture", "http://elsewhere.example/a.jpg")]),
        row(&[("person", "nonsense"), ("name", "Nobody")]),
    ])
}

fn folder() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!("pplay-people-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)))
}

fn says(answer: impl Fn(&Url) -> Vec<u8> + 'static) -> Fetch {
    Rc::new(move |address| { let answer = answer(&address); Box::pin(async move { Some((200, answer)) }) })
}

fn now() -> Now { Rc::new(Date::now) }

#[test]
fn everyone_comes_once_with_their_first_picture() {
    let found = Faces::read(&cast()).unwrap();
    let mut ids: Vec<(&str, &str)> = found.iter().map(|(name, person)| (name.as_str(), person.id.as_str())).collect();
    ids.sort();
    assert_eq!(ids, [("somebody", "Q3"), ("zoekravitz", "Q1")]);
    assert_eq!(found["zoekravitz"].picture.as_ref().unwrap().as_str(),
               "https://commons.wikimedia.org/wiki/Special:FilePath/Zo%C3%AB%20Kravitz%20%28cropped%29.jpg?width=250");
    assert!(found["zoekravitz"].about.as_deref() == Some("American actress") && found["somebody"].picture.is_none());
    assert!(Faces::read(&answer(&[])).unwrap().is_empty());
    for odd in ["", "null", "[]", "<html>", r#"{"results": 1}"#] { assert!(Faces::read(odd.as_bytes()).is_none()) }
}

#[test]
fn only_a_titles_number_is_asked_about() {
    run_until(async {
        let folder = folder();
        let faces = Faces::with(&folder, says(|address| {
            assert!(address.host_str() == Some("query.wikidata.org") && address.as_str().contains("tt0133093"));
            cast()
        }), now());
        // The add-on writes the name without the accent.
        let found = faces.people(&["Zoe Kravitz".into(), "Nobody Known".into()], "tt0133093").await;
        assert_eq!(found.keys().collect::<Vec<_>>(), ["Zoe Kravitz"]);
        for other in ["kitsu:42", "tt1\" } DROP", ""] {
            assert!(Faces::address(other).is_none() && FilmOrder::address(other).is_none() && Works::address(other).is_none());
        }
        assert!(faces.people(&["Zoe Kravitz".into()], "kitsu:42").await.is_empty());
        assert_eq!(faces.everyone().await.iter().map(|person| person.id.as_str()).collect::<Vec<_>>(), ["Q1", "Q3"]);
        faces.flush().await;
        let _ = std::fs::remove_dir_all(folder);
    });
}

#[test]
fn a_few_faces_are_worth_a_row() {
    let face = Person { id: "Q1".into(), name: "A".into(), picture: Url::parse("https://films.example/1.jpg").ok(), about: None };
    let known = Person { id: "Q2".into(), name: "B".into(), picture: None, about: None };
    let worth = |people: &[&str], known: &[(&str, &Person)]| {
        let people: Vec<String> = people.iter().map(|name| (*name).to_owned()).collect();
        CastStrip::is_worth_it(&people, &known.iter().map(|(name, person)| ((*name).to_owned(), (*person).clone())).collect::<FxHashMap<_, _>>())
    };
    assert!(worth(&["A", "B", "C", "D"], &[("A", &face), ("B", &face), ("D", &face)]));
    assert!(!worth(&["A", "B", "C", "D"], &[("A", &face), ("B", &face), ("C", &known)]));
    assert!(worth(&["A", "B"], &[("A", &face), ("B", &face)]) && !worth(&["A", "B"], &[("B", &face)]));
    assert!(!worth(&[], &[]));
}

#[test]
fn letters_stand_in_for_a_face() {
    for (name, letters) in [("Keanu Reeves", "KR"), ("Cher", "C"), ("Robert Downey Jr.", "RJ"), ("", "")] { assert_eq!(Faces::initials(name), letters) }
}

// What else they did

fn film(number: i64, day: Option<&str>, job: Job, r#type: &str, fame: i64) -> Work {
    Work { id: format!("tt{number}"), r#type: r#type.into(), name: number.to_string(), day: day.map(str::to_owned), job: Some(job), fame }
}

#[test]
fn a_work_is_read() {
    run_until(async {
        let folder = folder();
        let works = Works::with(&folder, says(|address| {
            assert!(address.as_str().contains("wd%3AQ43416"));
            answer(&[
                row(&[("imdb", "tt0133093"), ("type", "movie"), ("job", "played"), ("called", "The Matrix"), ("first", "1999-03-31T00:00:00Z"), ("fame", "101")]),
                row(&[("imdb", "tt0000002"), ("type", "series"), ("job", "created"), ("called", "Undated"), ("first", "-0044-03-15T00:00:00Z"), ("fame", "2")]),
                row(&[("imdb", "nm0000206"), ("called", "Someone")]),
                row(&[("imdb", "tt0000003")]),
            ])
        }), now());
        let found = works.of("Q43416").await.unwrap();
        let matrix = Work { id: "tt0133093".into(), name: "The Matrix".into(), ..film(1, Some("1999-03-31"), Job::Played, "movie", 101) };
        let undated = Work { id: "tt0000002".into(), name: "Undated".into(), ..film(1, None, Job::Created, "series", 2) };
        assert_eq!(found, [matrix, undated]);
        let poster = found[0].poster();
        assert!(poster.release.as_deref() == Some("1999") && poster.poster.unwrap().as_str().contains("tt0133093"));
        works.flush().await;
        let _ = std::fs::remove_dir_all(folder);
    });
}

fn ids(row: &WorkRow) -> Vec<&str> { row.posters.iter().map(|poster| poster.id.as_str()).collect() }

#[test]
fn the_rows_of_someone() {
    use Job::*;
    let few = [film(1, Some("1999-01-01"), Played, "movie", 5), film(2, Some("2024-01-01"), Played, "movie", 0), film(3, Some("2027-06-01"), Played, "movie", 90),
               film(4, None, Played, "movie", 0), film(1, Some("1999-01-01"), Directed, "movie", 0), film(5, Some("2010-01-01"), Played, "series", 0)];
    let rows = WorkRows::new(&few, "2026-12-27").rows;
    assert_eq!(rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), ["Films", "Series", "Directed"]);
    // The newest first, without what isn't out yet, and what has no day last.
    assert_eq!(ids(&rows[0]), ["tt2", "tt1", "tt4"]);
    assert_eq!(ids(&rows[2]), ["tt1"]);
    let mut many: Vec<Work> = (1..=20).map(|number| film(number, Some(&format!("20{}-01-01", number + 10)), Played, "movie", number % 7)).collect();
    many.push(film(6, Some("2016-01-01"), Directed, "movie", 6));
    let known = WorkRows::new(&many, "2099-01-01").rows.remove(0);
    assert!(known.name == "Best known for" && known.posters.len() == 12);
    assert_eq!(ids(&known).iter().collect::<std::collections::HashSet<_>>().len(), 12);
    assert_eq!(ids(&known)[..3], ["tt13", "tt20", "tt6"]);
    assert!(WorkRows::new(&[], "2026-12-27").rows.is_empty());
}

// Films that belong together

fn member(group: &str, number: i64, day: Option<&str>) -> Member {
    Member { group: group.into(), work: Work { job: None, ..film(number, day, Job::Played, "movie", 0) } }
}

#[test]
fn films_come_in_their_order() {
    let today = "2026-12-27";
    let order = |members: &[Member], title: &str| -> Vec<String> { FilmOrder::order(members, title, today).into_iter().map(|work| work.id).collect() };
    let three = [member("Q1", 3, Some("2003-01-01")), member("Q1", 1, Some("1999-01-01")), member("Q1", 2, Some("2003-05-01")), member("Q1", 4, Some("2030-01-01")),
                 member("Q1", 5, None)];
    assert_eq!(order(&three, "tt1"), ["tt1", "tt3", "tt2"]);
    // The larger group counts, unless it is a whole world of films.
    let six: Vec<Member> = (1..=6).map(|number| member("Q2", number, Some(&format!("200{number}-01-01")))).collect();
    let world: Vec<Member> = (1..=40).map(|number| member("Q3", number, Some("2000-01-01"))).collect();
    assert_eq!(order(&[&three[..], &six, &world].concat(), "tt1").len(), 6);
    assert!(order(&[member("Q1", 1, Some("1999-01-01"))], "tt1").is_empty());
    assert!(order(&six, "tt9").is_empty());
}

#[test]
fn an_answer_is_written_as_it_was() {
    let work = film(1, Some("1999-03-31"), Job::Played, "movie", 3);
    assert_eq!(serde_json::to_string(&work).unwrap(), r#"{"id":"tt1","type":"movie","name":"1","day":"1999-03-31","job":"played","fame":3}"#);
}
