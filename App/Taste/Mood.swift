import Foundation

/// Films and series that belong together because they feel alike, where a genre would say too little: a row of Home by hand. Which
/// titles are in it is in TasteCollections.json.
struct Mood: Equatable, Sendable {
    var key: String
    var name: String

    init(_ key: String, _ name: String) { (self.key, self.name) = (key, name) }

    /// Only in its season.
    static let christmas = Mood("christmas", tr("Christmas films"))

    static let all = [
        Mood("antiheroes", tr("Antiheroes you root for")), Mood("mob", tr("Mob families")), Mood("cartel", tr("Kingpins and cartels")),
        Mood("prestigecop", tr("Dark detective stories")), Mood("procedurals", tr("A new case every episode")), Mood("cosymystery", tr("Cosy crime")),
        Mood("bingethriller", tr("Secrets and lies")), Mood("serialkillers", tr("Inside a killer’s mind")), Mood("truecrime", tr("Unbelievable true crime")),
        Mood("heists", tr("Heists and robberies")), Mood("spies", tr("Spies and double agents")), Mood("politics", tr("Power games")),
        Mood("money", tr("Money and ambition")), Mood("lawyers", tr("Lawyers and trials")), Mood("medical", tr("Doctors under pressure")),
        Mood("firstresponders", tr("Fire crews and police")), Mood("smartcomedy", tr("Clever comedies")), Mood("sitcoms", tr("Comfort sitcoms")),
        Mood("cringe", tr("Painfully funny")), Mood("warmcomedy", tr("Kind-hearted comedies")), Mood("dramedy", tr("Funny and sad at once")),
        Mood("kitchen", tr("In the kitchen")), Mood("britcom", tr("British comedy")), Mood("toonadults", tr("Cartoons for grown-ups")),
        Mood("toonfamily", tr("Cartoons for all ages")), Mood("familyfilms", tr("Family film night")), Mood("cerebralscifi", tr("Mind-bending sci-fi")),
        Mood("space", tr("Among the stars")), Mood("starwars", tr("Star Wars")), Mood("endofworld", tr("After the end of the world")),
        Mood("dystopia", tr("Dark futures")), Mood("timetravel", tr("Time travel")), Mood("mysterybox", tr("Towns with dark secrets")),
        Mood("hauntings", tr("Haunted houses and ghosts")), Mood("horrorfun", tr("Horror that makes you laugh")), Mood("modernhorror", tr("Horror that stays with you")),
        Mood("vampires", tr("Vampires and werewolves")), Mood("fantasyepic", tr("Swords and dragons")), Mood("magicschool", tr("Magic and growing up")),
        Mood("superheroes", tr("Superheroes with a dark side")), Mood("marvel", tr("Superheroes to the rescue")), Mood("warstories", tr("Brothers in arms")),
        Mood("tragichistory", tr("History that must not be forgotten")), Mood("empires", tr("Rise and fall of empires")), Mood("periodromance", tr("Romance in another century")),
        Mood("westerns", tr("The Wild West")), Mood("royals", tr("Rich, royal and in trouble")), Mood("teendrama", tr("Growing up is hard")),
        Mood("romanceseries", tr("Great love stories")), Mood("romcoms", tr("Feel-good romance")), Mood("kromance", tr("Korean love stories")),
        Mood("kthriller", tr("Korean thrillers")), Mood("shonen", tr("Anime with great fights")), Mood("darkanime", tr("Dark anime")),
        Mood("cozyanime", tr("Gentle anime")), Mood("romanceanime", tr("Anime love stories")), Mood("isekai", tr("Reborn in another world")),
        Mood("coolanime", tr("Anime with style")), Mood("sportsanime", tr("Underdogs in sport")), Mood("sportsdocs", tr("True stories from sport")),
        Mood("survivalgames", tr("Deadly games")), Mood("realityheart", tr("Real people, real feelings")), Mood("datingshows", tr("Dating shows")),
        Mood("competitions", tr("Who goes home tonight?")), Mood("comedytalk", tr("Late-night laughs")), Mood("naturedocs", tr("Wild nature")),
        Mood("bigdocs", tr("Documentaries that open your eyes")), Mood("twists", tr("Endings you won’t see coming")), Mood("puzzles", tr("Films to watch twice")),
        Mood("neonoir", tr("Neon and shadows")), Mood("crimecapers", tr("Crime gone wrong")), Mood("actionfast", tr("Non-stop action")),
        Mood("martial", tr("Martial arts")), Mood("adventure", tr("Classic adventures")), Mood("eighties", tr("Straight from the eighties")),
        Mood("weepies", tr("Bring tissues")), Mood("inspiring", tr("Stories that lift you up")), Mood("characterdrama", tr("Quiet, brilliant dramas")),
        Mood("queer", tr("Love and pride")), Mood("fierce", tr("Unstoppable women")), Mood("musicstories", tr("Music and musicians")),
        Mood("musicals", tr("Musicals")), Mood("biopics", tr("Extraordinary lives")), Mood("journalism", tr("Chasing the story")),
        Mood("survivaltrue", tr("Against all odds")), Mood("prisonbreak", tr("Behind bars")), Mood("aibots", tr("Robots and artificial minds")),
        Mood("disaster", tr("When everything goes wrong")), Mood("monsters", tr("Giant monsters")), Mood("nordic", tr("Dark tales from the north")),
        Mood("koreanfilm", tr("The best of Korea")), Mood("japanesefilm", tr("The best of Japan")), Mood("frenchfilm", tr("The best of France")),
        Mood("spanishworld", tr("The best of Spain and Latin America")), Mood("indian", tr("The best of India")), Mood("turkish", tr("The best of Turkey")),
        Mood("goldenage", tr("Black-and-white gems")), Mood("seventies", tr("The daring seventies")), Mood("classicsbig", tr("To see once in your life")),
        Mood("cultfavourites", tr("Cult favourites")), Mood("offbeat", tr("Wonderfully odd")), Mood("beauty", tr("Beautiful to look at")),
        Mood("quietfilms", tr("Slow and beautiful")), Mood("roadtrips", tr("On the road")), Mood("petrolheads", tr("Fast cars")),
        Mood("hiddenindies", tr("Small films with a big heart")), Mood("gentlescary", tr("Spooky, but not too scary")), Mood("videogames", tr("From game to screen")),
    ]
}
