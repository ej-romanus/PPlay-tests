//! Descriptions in the ten languages besides English.

use crate::home::{HomeIdea, HomePlan};
use super::*;
use pplay_base::AppLanguage;
use std::collections::{HashMap, HashSet};

pub(super) const CODES: [&str; 10] = ["es", "pt-BR", "fr", "de", "it", "ru", "tr", "ja", "ko", "zh-Hans"];

fn wish(text: &str, code: &str) -> Option<Wished> { Wished::read(text, 2026, &[WishWords::named(code).unwrap()]) }

/// The same descriptions in every language.
#[test]
fn understands_the_same_everywhere() {
    for (code, texts) in [
        ("es", ["películas coreanas de terror de los años 90", "series policíacas británicas", "comedias de menos de 90 minutos", "películas sobre viajes en el tiempo", "películas de antes de 1970", "joyas ocultas"]),
        ("pt-BR", ["filmes coreanos de terror dos anos 90", "séries policiais britânicas", "comédias com menos de 90 minutos", "filmes sobre viagem no tempo", "filmes de antes de 1970", "joias escondidas"]),
        ("fr", ["films d’horreur coréens des années 90", "séries policières britanniques", "comédies de moins de 90 minutes", "films sur le voyage dans le temps", "films d’avant 1970", "perles rares"]),
        ("de", ["koreanische Horrorfilme aus den 90ern", "britische Krimiserien", "Komödien unter 90 Minuten", "Filme über Zeitreisen", "Filme von vor 1970", "Geheimtipps"]),
        ("it", ["film horror coreani degli anni ’90", "serie poliziesche britanniche", "commedie sotto i 90 minuti", "film sui viaggi nel tempo", "film prima del 1970", "gemme nascoste"]),
        ("ru", ["корейские фильмы ужасов 90-х", "британские криминальные сериалы", "комедии короче 90 минут", "фильмы о путешествиях во времени", "фильмы до 1970 года", "недооценённые фильмы"]),
        ("tr", ["90’ların Kore korku filmleri", "İngiliz polisiye dizileri", "90 dakikadan kısa komediler", "zaman yolculuğu filmleri", "1970’ten önceki filmler", "gizli hazineler"]),
        ("ja", ["90年代の韓国ホラー映画", "イギリスの犯罪ドラマ", "90分以内のコメディ", "タイムトラベルの映画", "1970年より前の映画", "隠れた名作"]),
        ("ko", ["90년대 한국 공포 영화", "영국 범죄 드라마", "90분 이하 코미디", "시간 여행 영화", "1970년 이전 영화", "숨은 명작"]),
        ("zh-Hans", ["90年代的韩国恐怖片", "英国犯罪剧", "90分钟以内的喜剧", "关于时间旅行的电影", "1970年以前的电影", "冷门佳作"]),
    ] {
        let found = texts.map(|text| wish(text, code).unwrap_or_else(|| panic!("{text}")));
        let [korean, british, short, time, old, hidden] = found.each_ref().map(|wish| &wish.ideas);
        let ids = |ideas: &[HomeIdea]| ideas.iter().map(|idea| idea.id.clone()).collect::<Vec<_>>();
        assert!(ids(korean) == ["described/movie"] && korean[0].genres == ["Horror"] && korean[0].countries == ["South Korea"] && korean[0].years == Some(1990..=1999), "{code}");
        assert!(ids(british) == ["described/series"] && british[0].genres == ["Crime"] && british[0].countries == ["United Kingdom"], "{code}");
        assert!(short[0].genres == ["Comedy"] && short[0].longest == Some(90), "{code}");
        assert!(ids(time) == ["described/movie"] && time[0].words.contains(&"time loop") && time[0].genres.is_empty(), "{code}");
        assert_eq!(old[0].years, Some(1900..=1969), "{code}");
        assert!(hidden[0].is_hidden, "{code}");
        assert!(found[..5].iter().all(|wish| wish.is_sure), "{code}");
    }
}

#[test]
fn understands_likeness() {
    for (code, films, something) in [
        ("es", "películas como Heat", "algo parecido a The Long Tide"), ("pt-BR", "filmes como Heat", "algo parecido com The Long Tide"),
        ("fr", "des films comme Heat", "quelque chose dans le genre de The Long Tide"), ("de", "Filme wie Heat", "etwas Ähnliches wie The Long Tide"),
        ("it", "film come Heat", "qualcosa di simile a The Long Tide"), ("ru", "фильмы, похожие на Heat", "что-нибудь вроде The Long Tide"),
        ("tr", "Heat gibi filmler", "The Long Tide’a benzer bir şey"), ("ja", "Heatみたいな映画", "The Long Tideのようなもの"),
        ("ko", "Heat 같은 영화", "The Long Tide 비슷한 거"), ("zh-Hans", "类似Heat的电影", "像The Long Tide一样的东西"),
    ] {
        let (one, other) = (wish(films, code).unwrap(), wish(something, code).unwrap());
        assert!(one.like.as_deref() == Some("heat") && one.like_type == Some("movie"), "{films}: {one:?}");
        let plain = SearchName::new(&other.like.unwrap()).plain().to_owned();
        assert!(plain == "longtide" || plain == "thelongtide", "{something}: {plain}");
        assert_eq!(other.like_type, None, "{something}");
    }
}

/// What is or could be a name isn't a description, or at least not surely one.
#[test]
fn leaves_names_alone() {
    let all: [(&str, &[&str]); 10] = [
        ("es", &["El Padrino", "Penélope Cruz", "Como agua para chocolate", "1917", "Volver", "Amor", "La casa de papel", "Serie", "El"]),
        ("pt-BR", &["Cidade de Deus", "Central do Brasil", "Tropa de Elite", "Wagner Moura", "2012", "Como", "Filmes"]),
        ("fr", &["Amélie", "Intouchables", "Léa Seydoux", "La Haine", "Comme un avion", "1917", "Films"]),
        ("de", &["Das Boot", "Lola rennt", "Good Bye, Lenin!", "Til Schweiger", "Wie im Himmel", "Dark", "Filme"]),
        ("it", &["La vita è bella", "Sophia Loren", "Il postino", "Come te nessuno mai", "Gomorra", "Serie"]),
        ("ru", &["Брат", "Ирония судьбы", "Данила Козловский", "Как я стал русским", "Сталкер", "Фильмы"]),
        ("tr", &["Babam ve Oğlum", "Haluk Bilginer", "Bir Başkadır", "Ezel", "Filmler"]),
        ("ja", &["千と千尋の神隠し", "君の名は", "宮崎駿", "鬼滅の刃", "半沢直樹", "映画"]),
        ("ko", &["기생충", "오징어 게임", "송강호", "도깨비", "올드보이", "영화"]),
        ("zh-Hans", &["霸王别姬", "三体", "周星驰", "流浪地球", "甄嬛传", "电影"]),
    ];
    for (code, names) in all { for name in names { assert!(!wish(name, code).is_some_and(|wish| wish.is_sure), "{name}") } }
}

#[test]
fn knows_what_every_word_means() {
    for code in CODES {
        let mut meanings: HashMap<String, Vec<&str>> = HashMap::new();
        for (word, meaning) in WishWords::named(code).unwrap().everything() {
            if let Some(other) = meanings.get(&word) { assert_eq!(*other, meaning, "{word}") }
            for one in &meaning {
                // A number that makes sense for each.
                let number = match *one { "minutes" | "decade" => 90, "hours" => 2, _ => 1990 };
                let number = word.contains('#').then_some(number);
                assert!(Findings::default().add(&Said { meaning: one, number, is_sure: false }, 2026), "{word} = {one}");
            }
            meanings.insert(word, meaning);
        }
        // Every genre, theme and country that a list should have.
        let known: HashSet<&str> = meanings.into_values().flatten().collect();
        let missing: Vec<&str> = WishWords::GENRES.into_iter().chain(WishWords::THEMES.iter().map(|(word, _)| *word)).chain(WishTopic::ALL.iter().map(|topic| topic.id))
            .chain(HomePlan::PLACES.iter().map(|place| place.word)).filter(|one| !known.contains(one)).collect();
        assert!(missing.is_empty(), "{code}: {missing:?}");
    }
    assert!(WishWords::THEMES.iter().all(|(_, id)| HomePlan::THEMES.iter().any(|theme| theme.id == *id)));
}

fn in_language<Value>(code: &str, what: impl FnOnce() -> Value) -> Value {
    AppLanguage::set(code);
    let value = what();
    AppLanguage::set("en");
    value
}

/// The search page offers these, so they have to work in the words of each language.
#[test]
fn understands_the_examples() {
    AppLanguage::set("en");
    let examples = DescribeStrip::examples();
    for code in CODES {
        for (example, said) in examples.iter().zip(in_language(code, DescribeStrip::examples)) {
            let wish = wish(&said, code).unwrap_or_else(|| panic!("{example} is {said}"));
            // What the same words in English mean.
            let english = Wished::read(example, 2026, &[]).unwrap();
            let first = |wish: &Wished| {
                let mut idea = wish.ideas[0].clone();
                idea.countries.sort_unstable();
                (idea.years, idea.longest, idea.countries)
            };
            assert_eq!(first(&wish), first(&english), "{said}");
        }
    }
}

/// What the search page offers to ask.
#[test]
fn answers_the_offered_questions() {
    AppLanguage::set("en");
    let questions = DescribeStrip::questions();
    for question in &questions { assert!(Question::new(question, 2026).is_some(), "{question}") }
    for code in CODES {
        for (example, said) in questions.iter().zip(in_language(code, DescribeStrip::questions)) {
            let question = Question::read(&said, 2026, &[WishWords::questions(code).unwrap()]).unwrap_or_else(|| panic!("{example} is {said}"));
            let english = Question::read(example, 2026, &[]).unwrap();
            assert!(question.order == english.order && question.is_highest && question.rater == english.rater && question.types() == english.types(), "{said}");
            assert_eq!(question.name.is_none(), english.name.is_none(), "{said}");
        }
    }
}

/// Six every day, a question and a description in turn, and others the next day.
#[test]
fn offers_others_every_day() {
    AppLanguage::set("en");
    let (one, next) = (DescribeStrip::offered("2026-12-26"), DescribeStrip::offered("2026-12-27"));
    assert!(one.len() == 6 && one != next && one == DescribeStrip::offered("2026-12-26"));
    assert!(one.iter().step_by(2).all(|text| DescribeStrip::questions().contains(text)) && one.iter().skip(1).step_by(2).all(|text| DescribeStrip::examples().contains(text)));
}

#[test]
fn tries_the_viewers_languages_and_then_english() {
    assert_eq!(WishWords::in_use_of("de", &["de-DE", "ko-KR", "en-US", "xx"]).len(), 2);
    let wish = Wished::read("sci-fi movies under 2 hours", 2026, &[WishWords::german(), WishWords::japanese()]).unwrap();
    assert_eq!(wish.ideas[0].longest, Some(120));
    assert!(Wished::read("Filme mit Vampiren", 2026, &[]).is_none());
}
