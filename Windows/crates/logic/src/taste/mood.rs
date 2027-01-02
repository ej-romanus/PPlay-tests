//! Films and series that belong together because they feel alike.

use pplay_base::tr_str;

/// Films and series that belong together because they feel alike, where a genre would say too little: a row of Home by hand. Which
/// titles are in it is in TasteCollections.json.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mood {
    pub key: &'static str,
    pub name: &'static str,
}

const fn mood(key: &'static str, name: &'static str) -> Mood { Mood { key, name } }

impl Mood {
    /// Only in its season.
    pub fn christmas() -> Mood { mood("christmas", tr_str!("Christmas films")) }

    pub fn all() -> Vec<Mood> {
        vec![
            mood("antiheroes", tr_str!("Antiheroes you root for")), mood("mob", tr_str!("Mob families")), mood("cartel", tr_str!("Kingpins and cartels")),
            mood("prestigecop", tr_str!("Dark detective stories")), mood("procedurals", tr_str!("A new case every episode")),
            mood("cosymystery", tr_str!("Cosy crime")), mood("bingethriller", tr_str!("Secrets and lies")),
            mood("serialkillers", tr_str!("Inside a killer’s mind")), mood("truecrime", tr_str!("Unbelievable true crime")),
            mood("heists", tr_str!("Heists and robberies")), mood("spies", tr_str!("Spies and double agents")), mood("politics", tr_str!("Power games")),
            mood("money", tr_str!("Money and ambition")), mood("lawyers", tr_str!("Lawyers and trials")), mood("medical", tr_str!("Doctors under pressure")),
            mood("firstresponders", tr_str!("Fire crews and police")), mood("smartcomedy", tr_str!("Clever comedies")),
            mood("sitcoms", tr_str!("Comfort sitcoms")), mood("cringe", tr_str!("Painfully funny")), mood("warmcomedy", tr_str!("Kind-hearted comedies")),
            mood("dramedy", tr_str!("Funny and sad at once")), mood("kitchen", tr_str!("In the kitchen")), mood("britcom", tr_str!("British comedy")),
            mood("toonadults", tr_str!("Cartoons for grown-ups")), mood("toonfamily", tr_str!("Cartoons for all ages")),
            mood("familyfilms", tr_str!("Family film night")), mood("cerebralscifi", tr_str!("Mind-bending sci-fi")), mood("space", tr_str!("Among the stars")),
            mood("starwars", tr_str!("Star Wars")), mood("endofworld", tr_str!("After the end of the world")), mood("dystopia", tr_str!("Dark futures")),
            mood("timetravel", tr_str!("Time travel")), mood("mysterybox", tr_str!("Towns with dark secrets")),
            mood("hauntings", tr_str!("Haunted houses and ghosts")), mood("horrorfun", tr_str!("Horror that makes you laugh")),
            mood("modernhorror", tr_str!("Horror that stays with you")), mood("vampires", tr_str!("Vampires and werewolves")),
            mood("fantasyepic", tr_str!("Swords and dragons")), mood("magicschool", tr_str!("Magic and growing up")),
            mood("superheroes", tr_str!("Superheroes with a dark side")), mood("marvel", tr_str!("Superheroes to the rescue")),
            mood("warstories", tr_str!("Brothers in arms")), mood("tragichistory", tr_str!("History that must not be forgotten")),
            mood("empires", tr_str!("Rise and fall of empires")), mood("periodromance", tr_str!("Romance in another century")),
            mood("westerns", tr_str!("The Wild West")), mood("royals", tr_str!("Rich, royal and in trouble")), mood("teendrama", tr_str!("Growing up is hard")),
            mood("romanceseries", tr_str!("Great love stories")), mood("romcoms", tr_str!("Feel-good romance")),
            mood("kromance", tr_str!("Korean love stories")), mood("kthriller", tr_str!("Korean thrillers")),
            mood("shonen", tr_str!("Anime with great fights")), mood("darkanime", tr_str!("Dark anime")), mood("cozyanime", tr_str!("Gentle anime")),
            mood("romanceanime", tr_str!("Anime love stories")), mood("isekai", tr_str!("Reborn in another world")),
            mood("coolanime", tr_str!("Anime with style")), mood("sportsanime", tr_str!("Underdogs in sport")),
            mood("sportsdocs", tr_str!("True stories from sport")), mood("survivalgames", tr_str!("Deadly games")),
            mood("realityheart", tr_str!("Real people, real feelings")), mood("datingshows", tr_str!("Dating shows")),
            mood("competitions", tr_str!("Who goes home tonight?")), mood("comedytalk", tr_str!("Late-night laughs")),
            mood("naturedocs", tr_str!("Wild nature")), mood("bigdocs", tr_str!("Documentaries that open your eyes")),
            mood("twists", tr_str!("Endings you won’t see coming")), mood("puzzles", tr_str!("Films to watch twice")),
            mood("neonoir", tr_str!("Neon and shadows")), mood("crimecapers", tr_str!("Crime gone wrong")), mood("actionfast", tr_str!("Non-stop action")),
            mood("martial", tr_str!("Martial arts")), mood("adventure", tr_str!("Classic adventures")), mood("eighties", tr_str!("Straight from the eighties")),
            mood("weepies", tr_str!("Bring tissues")), mood("inspiring", tr_str!("Stories that lift you up")),
            mood("characterdrama", tr_str!("Quiet, brilliant dramas")), mood("queer", tr_str!("Love and pride")), mood("fierce", tr_str!("Unstoppable women")),
            mood("musicstories", tr_str!("Music and musicians")), mood("musicals", tr_str!("Musicals")), mood("biopics", tr_str!("Extraordinary lives")),
            mood("journalism", tr_str!("Chasing the story")), mood("survivaltrue", tr_str!("Against all odds")), mood("prisonbreak", tr_str!("Behind bars")),
            mood("aibots", tr_str!("Robots and artificial minds")), mood("disaster", tr_str!("When everything goes wrong")),
            mood("monsters", tr_str!("Giant monsters")), mood("nordic", tr_str!("Dark tales from the north")), mood("koreanfilm", tr_str!("The best of Korea")),
            mood("japanesefilm", tr_str!("The best of Japan")), mood("frenchfilm", tr_str!("The best of France")),
            mood("spanishworld", tr_str!("The best of Spain and Latin America")), mood("indian", tr_str!("The best of India")),
            mood("turkish", tr_str!("The best of Turkey")), mood("goldenage", tr_str!("Black-and-white gems")),
            mood("seventies", tr_str!("The daring seventies")), mood("classicsbig", tr_str!("To see once in your life")),
            mood("cultfavourites", tr_str!("Cult favourites")), mood("offbeat", tr_str!("Wonderfully odd")), mood("beauty", tr_str!("Beautiful to look at")),
            mood("quietfilms", tr_str!("Slow and beautiful")), mood("roadtrips", tr_str!("On the road")), mood("petrolheads", tr_str!("Fast cars")),
            mood("hiddenindies", tr_str!("Small films with a big heart")), mood("gentlescary", tr_str!("Spooky, but not too scary")),
            mood("videogames", tr_str!("From game to screen")),
        ]
    }
}
