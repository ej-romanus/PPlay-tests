//! What people ask for that no genre is about.

use crate::taste::TasteTable;
use crate::title::AlikeTitle;
use rustc_hash::FxHashMap;
use std::sync::LazyLock;

/// What people ask for that no genre is about, such as "christmas movies". Most have a hand-made collection in TasteCollections.json, as the
/// words of a story rarely say it. Home's rows have themes of their own in `HomePlan::THEMES`.
#[derive(Debug, PartialEq, Eq)]
pub struct WishTopic {
    pub id: &'static str,
    /// In English and without an "s" at the end. `WishWords` has the other languages, by the id.
    pub said: &'static [&'static str],
    /// Nobody means a name by these.
    pub surely: &'static [&'static str],
    pub collections: &'static [&'static str],
    /// One of them in the name or the story is enough too.
    pub words: &'static [&'static str],
    /// Everything from there belongs to it.
    pub country: Option<&'static str>,
    /// All that is over after one year.
    pub is_one_year: bool,
    pub genres: &'static [&'static str],
    /// Films or series only.
    pub r#type: Option<&'static str>,
}

const NONE: WishTopic = WishTopic { id: "", said: &[], surely: &[], collections: &[], words: &[], country: None, is_one_year: false, genres: &[], r#type: None };

type Said = (&'static WishTopic, bool);

static BY_SAID: LazyLock<FxHashMap<String, Said>> = LazyLock::new(|| {
    let mut all = FxHashMap::default();
    for topic in WishTopic::ALL {
        for words in topic.said {
            all.insert((*words).to_owned(), (topic, false));
            all.insert(format!("{words}s"), (topic, false));
        }
        for words in topic.surely { all.insert((*words).to_owned(), (topic, true)); }
    }
    all
});
const LONGEST: usize = 3;

impl WishTopic {
    pub const ALL: &'static [WishTopic] = &[
        WishTopic { id: "christmas", said: &["christmas", "xmas", "holiday", "christmassy", "festive"], collections: &["christmas"], words: &["christmas", "santa claus"], ..NONE },
        WishTopic { id: "halloween", said: &["halloween", "spooky"], collections: &["horrorfun", "gentlescary"], words: &["halloween"], ..NONE },
        WishTopic { id: "musicals", said: &["musical"], surely: &["musicals"], collections: &["musicals"], words: &["musical"], ..NONE },
        WishTopic { id: "truecrime", said: &["true crime"], collections: &["truecrime"], words: &["true crime"], ..NONE },
        WishTopic { id: "sad", said: &["sad", "tearjerker", "tear jerker", "heartbreaking", "make me cry", "makes me cry", "make you cry", "makes you cry", "crying"], surely: &["tearjerkers", "tear jerkers"],
                    collections: &["weepies"], ..NONE },
        WishTopic { id: "twists", said: &["mind bending", "mindbending", "plot twist", "twist", "twist ending"], collections: &["twists", "puzzles"], ..NONE },
        WishTopic { id: "marvel", said: &["marvel", "mcu"], collections: &["marvel"], ..NONE },
        WishTopic { id: "superheroes", said: &["superhero", "super hero"], surely: &["superheroes", "super heroes"], collections: &["superheroes", "marvel"], words: &["superhero", "superpower", "superhuman"], ..NONE },
        WishTopic { id: "martial", said: &["martial art", "kung fu", "karate"], collections: &["martial"], words: &["martial arts", "martial artist", "kung fu"], ..NONE },
        WishTopic { id: "prison", said: &["prison", "prison break", "prison escape", "jail"], collections: &["prisonbreak"], words: &["prison", "prisoner", "inmate"], ..NONE },
        WishTopic { id: "disaster", said: &["disaster", "natural disaster", "catastrophe"], collections: &["disaster"], words: &["disaster", "earthquake", "tsunami", "volcano", "tornado"], ..NONE },
        WishTopic { id: "survival", said: &["survival", "surviving", "stranded"], collections: &["survivaltrue"], words: &["survival", "stranded", "fight to survive"], ..NONE },
        WishTopic { id: "nature", said: &["nature", "wildlife"], collections: &["naturedocs"], words: &["wildlife", "natural world"], ..NONE },
        WishTopic { id: "kitchen", said: &["cooking", "cookery", "baking", "food", "chef", "culinary"], collections: &["kitchen"], words: &["chef", "restaurant", "cooking", "baker", "kitchen"], ..NONE },
        WishTopic { id: "kdramas", said: &["kdrama"], surely: &["kdramas"], collections: &["kromance", "kthriller"], country: Some("South Korea"), r#type: Some("series"), ..NONE },
        WishTopic { id: "ww2", said: &["ww2", "wwii", "world war 2", "world war ii", "world war two", "second world war"], collections: &["warstories"], words: &["world war", "wwii", "nazi", "nazis", "holocaust"], ..NONE },
        WishTopic { id: "slasher", said: &["slasher"], surely: &["slashers"], words: &["slasher", "masked", "maniac", "psychopath", "serial killer"], genres: &["Horror"], ..NONE },
        WishTopic { id: "comingofage", said: &["coming of age"], collections: &["teendrama"], words: &["coming of age", "coming-of-age", "teenager", "teenage", "adolescent", "adolescence"], ..NONE },
        WishTopic { id: "truestory", said: &["true story", "true stories", "real story", "real event", "true event", "real life", "real people"], collections: &["biopics", "survivaltrue"],
                    words: &["true story", "true events", "real-life", "true-life", "based on the life"], ..NONE },
        WishTopic { id: "miniseries", said: &[], surely: &["miniserie", "miniseries"], words: &["miniseries", "mini-series", "limited series"], is_one_year: true, r#type: Some("series"), ..NONE },
    ];

    pub fn named(id: &str) -> Option<&'static WishTopic> { WishTopic::ALL.iter().find(|topic| topic.id == id) }

    /// What the next words say, whether nobody means a name by it, and how many of them.
    pub fn read(words: &[String]) -> Option<(&'static WishTopic, bool, usize)> {
        (1..=LONGEST.min(words.len())).rev().find_map(|count| {
            let found = if count == 1 { BY_SAID.get(&words[0]) } else { BY_SAID.get(&words[..count].join(" ")) };
            found.map(|(topic, is_sure)| (*topic, *is_sure, count))
        })
    }

    /// The single words, to put a mistyped one right.
    pub fn singles() -> impl Iterator<Item = &'static str> { BY_SAID.keys().map(String::as_str).filter(|words| !words.contains(' ')) }

    /// One of its collections has it.
    pub fn is_known_to(&self, table: &TasteTable, id: &str) -> bool {
        self.collections.iter().any(|collection| table.collections.get(*collection).is_some_and(|ids| ids.contains(id)))
    }

    /// - `is_known`: one of its collections has it.
    pub fn takes(&self, title: &AlikeTitle, is_known: bool) -> bool {
        let is_over = |release: &str| release.len() == 4 && release.bytes().all(|digit| digit.is_ascii_digit());
        is_known || self.country.is_some() && title.country.as_deref() == self.country || title.speaks(self.words)
            || self.is_one_year && title.release.as_deref().is_some_and(is_over)
    }
}
