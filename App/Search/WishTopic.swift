import Foundation

/// What people ask for that no genre is about, such as "christmas movies". Most have a hand-made collection in TasteCollections.json, as the
/// words of a story rarely say it. Home's rows have themes of their own in `HomePlan.themes`.
struct WishTopic: Equatable, Sendable {
    let id: String
    /// In English and without an "s" at the end. `WishLists` has the other languages, by the id.
    let said: [String]
    /// Nobody means a name by these.
    var surely: [String] = []
    var collections: [String] = []
    /// One of them in the name or the story is enough too.
    var words: [String] = []
    /// Everything from there belongs to it.
    var country: String?
    /// All that is over after one year.
    var isOneYear = false
    var genres: [String] = []
    /// Films or series only.
    var type: String?

    static let all = [
        WishTopic(id: "christmas", said: ["christmas", "xmas", "holiday", "christmassy", "festive"], collections: ["christmas"], words: ["christmas", "santa claus"]),
        WishTopic(id: "halloween", said: ["halloween", "spooky"], collections: ["horrorfun", "gentlescary"], words: ["halloween"]),
        WishTopic(id: "musicals", said: ["musical"], surely: ["musicals"], collections: ["musicals"], words: ["musical"]),
        WishTopic(id: "truecrime", said: ["true crime"], collections: ["truecrime"], words: ["true crime"]),
        WishTopic(id: "sad", said: ["sad", "tearjerker", "tear jerker", "heartbreaking", "make me cry", "makes me cry", "make you cry", "makes you cry", "crying"], surely: ["tearjerkers", "tear jerkers"],
                  collections: ["weepies"]),
        WishTopic(id: "twists", said: ["mind bending", "mindbending", "plot twist", "twist", "twist ending"], collections: ["twists", "puzzles"]),
        WishTopic(id: "marvel", said: ["marvel", "mcu"], collections: ["marvel"]),
        WishTopic(id: "superheroes", said: ["superhero", "super hero"], surely: ["superheroes", "super heroes"], collections: ["superheroes", "marvel"], words: ["superhero", "superpower", "superhuman"]),
        WishTopic(id: "martial", said: ["martial art", "kung fu", "karate"], collections: ["martial"], words: ["martial arts", "martial artist", "kung fu"]),
        WishTopic(id: "prison", said: ["prison", "prison break", "prison escape", "jail"], collections: ["prisonbreak"], words: ["prison", "prisoner", "inmate"]),
        WishTopic(id: "disaster", said: ["disaster", "natural disaster", "catastrophe"], collections: ["disaster"], words: ["disaster", "earthquake", "tsunami", "volcano", "tornado"]),
        WishTopic(id: "survival", said: ["survival", "surviving", "stranded"], collections: ["survivaltrue"], words: ["survival", "stranded", "fight to survive"]),
        WishTopic(id: "nature", said: ["nature", "wildlife"], collections: ["naturedocs"], words: ["wildlife", "natural world"]),
        WishTopic(id: "kitchen", said: ["cooking", "cookery", "baking", "food", "chef", "culinary"], collections: ["kitchen"], words: ["chef", "restaurant", "cooking", "baker", "kitchen"]),
        WishTopic(id: "kdramas", said: ["kdrama"], surely: ["kdramas"], collections: ["kromance", "kthriller"], country: "South Korea", type: HomePlan.series),
        WishTopic(id: "ww2", said: ["ww2", "wwii", "world war 2", "world war ii", "world war two", "second world war"], collections: ["warstories"], words: ["world war", "wwii", "nazi", "nazis", "holocaust"]),
        WishTopic(id: "slasher", said: ["slasher"], surely: ["slashers"], words: ["slasher", "masked", "maniac", "psychopath", "serial killer"], genres: ["Horror"]),
        WishTopic(id: "comingofage", said: ["coming of age"], collections: ["teendrama"], words: ["coming of age", "coming-of-age", "teenager", "teenage", "adolescent", "adolescence"]),
        WishTopic(id: "truestory", said: ["true story", "true stories", "real story", "real event", "true event", "real life", "real people"], collections: ["biopics", "survivaltrue"],
                  words: ["true story", "true events", "real-life", "true-life", "based on the life"]),
        WishTopic(id: "miniseries", said: [], surely: ["miniserie", "miniseries"], words: ["miniseries", "mini-series", "limited series"], isOneYear: true, type: HomePlan.series),
    ]

    private static let byId = Dictionary(uniqueKeysWithValues: all.map { ($0.id, $0) })
    static func named(_ id: String) -> WishTopic? { byId[id] }

    private static let bySaid: [String: (topic: WishTopic, isSure: Bool)] = all.reduce(into: [:]) { all, topic in
        for words in topic.said { all[words] = (topic, false); all[words + "s"] = (topic, false) }
        for words in topic.surely { all[words] = (topic, true) }
    }
    private static let longest = 3

    /// What the next words say, and how many of them.
    static func read(_ words: ArraySlice<String>) -> (topic: WishTopic, isSure: Bool, count: Int)? {
        for count in stride(from: min(longest, words.count), to: 0, by: -1) {
            if let found = bySaid[words.prefix(count).joined(separator: " ")] { return (found.topic, found.isSure, count) }
        }
        return nil
    }

    /// The single words, to put a mistyped one right.
    static let singles = bySaid.keys.filter { !$0.contains(" ") }

    /// - Parameter known: of its collections.
    func takes(_ title: AlikeTitle, known: Set<String>) -> Bool {
        known.contains(title.id) || country != nil && title.country == country || title.speaks(of: words) || isOneYear && title.release?.wholeMatch(of: #/\d{4}/#) != nil
    }
}
