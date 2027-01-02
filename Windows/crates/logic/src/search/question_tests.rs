use super::*;
use pplay_base::places;
use std::collections::HashSet;

fn read(text: &str) -> Option<Question> { Question::read(text, 2026, &[]) }

/// Who rates, which way, and what else was said, as one line.
fn said(question: Option<Question>) -> String {
    let Some(question) = question else { return "nothing".to_owned() };
    let found = question.findings;
    let mut words = vec![if question.is_highest { "+" } else { "-" }.to_owned(), question.order.raw().to_owned()];
    words.extend(question.rater.map(|rater| rater.raw().to_owned()));
    words.extend(question.count.map(|count| count.to_string()));
    words.extend(found.r#type.iter().chain(&found.genres).chain(&found.countries).map(|word| (*word).to_owned()));
    words.extend(found.years.map(|years| format!("{}-{}", years.start(), years.end())));
    words.extend(question.name.map(|name| format!("“{}”", name.text)));
    words.join(" ")
}

/// Of everything that PPlay ships with.
pub(super) fn all_names() -> Vec<String> {
    let file = places::resource("TasteTitles.tsv").unwrap();
    std::str::from_utf8(&file).unwrap().lines().filter_map(|line| line.split('\t').nth(2)).map(str::to_owned).collect()
}

#[test]
fn understands_what_people_ask() {
    for (text, meaning) in [
    ("highest rated metacritic movie/show", "+ rating metacritic"),
    ("can you give me the highest rated metacritic movie or show?", "+ rating metacritic"),
    ("highest rated movie on letterboxd", "+ rating letterboxd movie"),
    ("letterboxd highest rated movie", "+ rating letterboxd movie"),
    ("best rated korean thriller on imdb", "+ rating imdb Thriller South Korea"),
    ("worst rated movie on rotten tomatoes", "- rating tomatoes movie"),
    ("top 20 horror films by letterboxd rating", "+ rating letterboxd 20 movie Horror"),
    ("best rated series since 2020", "+ rating series 2020-2026"),
    ("lowest rated marvel film", "- rating movie"),
    ("highest rotten tomatoes score", "+ rating tomatoes"),
    ("What is the movie with the highest Rotten Tomatoes audience score?", "+ rating audience movie"),
    ("critics' favourite comedies", "+ rating metacritic Comedy"),
    ("what does letterboxd think is the best film of 1999", "+ rating letterboxd movie 1999-1999"),
    ("which film has the lowest score on imdb", "- rating imdb movie"),
    ("top ten movies of the 90s according to roger ebert", "+ rating ebert 10 movie 1990-1999"),
    ("best anime on myanimelist", "+ rating anime Animation Japan"),
    ("best movies between 1990 and 1995 on trakt", "+ rating trakt movie 1990-1995"),
    ("best film of the year", "+ rating movie 2026-2026"),
    ("longest movie ever", "+ length movie"), ("what's the longest film of all time?", "+ length movie"),
    ("shortest film from the 40s", "- length movie 1940-1949"),
    ("newest nolan movie", "+ day movie “nolan”"),
    ("oldest film with charlie chaplin", "- day movie “charlie chaplin”"),
    ("most oscars", "+ oscars"), ("film with the most oscar wins", "+ oscars movie"), ("which movie won the most academy awards", "+ oscars movie"),
    ("highest grossing movie", "+ money movie"), ("most popular korean series", "+ fame series South Korea"),
    ("best film by nolan", "+ rating movie “nolan”"), ("best film directed by christopher nolan", "+ rating movie “christopher nolan”"),
    ("tom hanks movies ranked", "+ rating movie “tom hanks”"), ("nolan films ranked by metacritic score", "+ rating metacritic movie “nolan”"),
    ("best guillermo del toro films", "+ rating movie “guillermo del toro”"),
    ("best films with oscar isaac", "+ rating movie “oscar isaac”"),
    ("denis villeneuve films in order", "- day movie “denis villeneuve”"),
    ("best movie", "+ rating movie"), ("Best documentaries", "+ rating Documentary"), ("best westerns before 1970", "+ rating Western 1900-1969"),
    // Typos
    ("highest rated letterbox movie", "+ rating letterboxd movie"), ("best movies metacritc", "+ rating metacritic movie"),
    ("best films on rotten tomatos", "+ rating tomatoes movie"), ("best films on letter boxd", "+ rating letterboxd movie"), ("best films on letterboxed", "+ rating letterboxd movie"),

    ] {
        assert_eq!(said(read(text)), meaning, "{text}");
    }
}

/// "By" says that they made it, "with" that they are in it, and without either nobody knows.
#[test]
fn knows_what_someone_did() {
    let role = |text: &str| read(text).and_then(|question| question.name).map(|name| name.role);
    assert_eq!(role("best film by nolan"), Some(Some(Role::Made)));
    assert_eq!(role("best film starring tom hanks"), Some(Some(Role::Played)));
    assert_eq!(read("lowest rated marvel film").unwrap().findings.topics.iter().map(|topic| topic.id).collect::<Vec<_>>(), ["marvel"]);
    assert_eq!(role("nolan films ranked"), Some(None));
}

/// Names, descriptions, and words that only look like a question.
#[test]
fn leaves_the_rest_alone() {
    for text in [
        "The Longest Day", "The Longest Yard", "Best in Show", "The Highest Note", "Top Gun", "Worst Person in the World", "Oldboy", "The Newest Thing", "Top Chef", "Best",
        "Metacritic", "letterboxd", "best comedy", "hidden gems", "best hidden gems", "funny korean series from the 90s", "Tom Hanks", "imdb top 250", "The Greatest Show on Earth",
        "The Best Years of Our Lives", "highest film", "films like Heat", "", "?", "top 10",
    ] {
        assert!(read(text).is_none(), "{text}");
    }
}

/// Nobody who types a film's name gets a question's answer in front of it.
#[test]
fn no_name_is_a_question() {
    let names = all_names();
    assert!(names.len() > 1000);
    let asked: Vec<&String> = names.iter().filter(|name| read(name).is_some()).collect();
    assert!(asked.is_empty(), "{asked:?}");
}

#[test]
fn understands_the_same_everywhere() {
    for (code, texts) in [
        ("es", ["película mejor valorada en Letterboxd", "las 10 mejores películas de terror según Metacritic", "la película más larga de la historia", "la película con más Óscar",
            "peor película en Rotten Tomatoes", "las mejores películas de Christopher Nolan", "la película más taquillera de los años 90"]),
    ("pt-BR", ["filme mais bem avaliado no Letterboxd", "os 10 melhores filmes de terror segundo o Metacritic", "o filme mais longo da história", "o filme com mais Oscars",
               "pior filme no Rotten Tomatoes", "os melhores filmes de Christopher Nolan", "o filme com maior bilheteria dos anos 90"]),
    ("fr", ["film le mieux noté sur Letterboxd", "les 10 meilleurs films d’horreur selon Metacritic", "le plus long film de l’histoire", "le film avec le plus d’Oscars",
            "pire film sur Rotten Tomatoes", "les meilleurs films de Christopher Nolan", "le film le plus rentable des années 90"]),
    ("de", ["bestbewerteter Film auf Letterboxd", "die 10 besten Horrorfilme laut Metacritic", "längster Film aller Zeiten", "Film mit den meisten Oscars",
            "schlechtester Film auf Rotten Tomatoes", "die besten Filme von Christopher Nolan", "umsatzstärkster Film der 90er"]),
    ("it", ["film più votato su Letterboxd", "i 10 migliori film horror secondo Metacritic", "il film più lungo della storia", "il film con più Oscar",
            "peggior film su Rotten Tomatoes", "i migliori film di Christopher Nolan", "il film con maggior incasso degli anni ’90"]),
    ("ru", ["лучший фильм на Letterboxd", "топ 10 фильмов ужасов по версии Metacritic", "самый длинный фильм в истории", "фильм, получивший больше всего Оскаров",
            "худший фильм на Rotten Tomatoes", "лучшие фильмы Christopher Nolan", "самый кассовый фильм 90-х"]),
    ("tr", ["Letterboxd’de en yüksek puanlı film", "Metacritic’e göre en iyi 10 korku filmi", "tüm zamanların en uzun filmi", "en çok Oscar alan film",
            "Rotten Tomatoes’ta en kötü film", "Christopher Nolan’ın en iyi filmleri", "90’ların en çok hasılat yapan filmi"]),
    ("ja", ["Letterboxdで一番評価の高い映画", "Metacriticのホラー映画トップ10", "史上最長の映画", "アカデミー賞最多受賞の映画",
            "Rotten Tomatoesで最悪の映画", "Christopher Nolanの最高の映画", "90年代で一番稼いだ映画"]),
    ("ko", ["Letterboxd에서 평점이 가장 높은 영화", "Metacritic 기준 최고의 공포 영화 톱 10", "역대 가장 긴 영화", "아카데미상을 가장 많이 받은 영화",
            "Rotten Tomatoes에서 최악의 영화", "Christopher Nolan 최고의 영화", "90년대 가장 흥행한 영화"]),
    ("zh-Hans", ["Letterboxd上评分最高的电影", "Metacritic前10名恐怖片", "史上最长的电影", "获奥斯卡最多的电影",
                 "Rotten Tomatoes上最差的电影", "Christopher Nolan最好的电影", "90年代票房最高的电影"]),
    ] {
        let list = WishWords::questions(code).unwrap();
        let found = texts.map(|text| said(Question::read(text, 2026, &[list])));
        assert_eq!(found[0], "+ rating letterboxd movie", "{}", texts[0]);
        assert!(found[1] == "+ rating metacritic 10 movie Horror" || found[1] == "+ rating metacritic 10 Horror", "{}: {}", texts[1], found[1]);
        assert_eq!(found[2], "+ length movie", "{}", texts[2]);
        assert_eq!(found[3], "+ oscars movie", "{}", texts[3]);
        assert_eq!(found[4], "- rating tomatoes movie", "{}", texts[4]);
        assert_eq!(found[5], "+ rating movie “christopher nolan”", "{}", texts[5]);
        assert_eq!(found[6], "+ money movie 1990-1999", "{}", texts[6]);
    }
}

/// Descriptions and names in these languages stay what they are, also as long as the question's words are among the others.
#[test]
fn knows_what_every_word_means() {
    let names = all_names();
    let known: HashSet<&str> = WishWords::GENRES.into_iter().chain(WishWords::THEMES.iter().map(|(word, _)| *word)).collect();
    std::thread::scope(|scope| {
        for code in super::wish_words_tests::CODES {
            let (names, known) = (&names, &known);
            scope.spawn(move || {
                let list = WishWords::questions(code).unwrap();
                for (word, meanings) in list.everything() {
                    for one in meanings {
                        if Meaning::from_raw(one).is_some() || known.contains(one) { continue }
                        let number = match one { "minutes" | "decade" => 90, "hours" => 2, _ => 1990 };
                        assert!(Findings::default().add(&Said { meaning: one, number: Some(number), is_sure: false }, 2026), "{word} = {one}");
                    }
                }
                let asked: Vec<&String> = names.iter().filter(|name| Question::read(name, 2026, &[list]).is_some()).collect();
                assert!(asked.is_empty(), "{code}: {asked:?}");
            });
        }
    });
}
