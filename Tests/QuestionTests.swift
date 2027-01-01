import Foundation
import Testing
@testable import PPlay

struct QuestionTests {
    private func read(_ text: String) -> Question? { Question(text, year: 2026, languages: []) }

    /// Who rates, which way, and what else was said, as one line.
    private func said(_ question: Question?) -> String {
        guard let question else { return "nothing" }
        let found = question.findings
        var words = [question.isHighest ? "+" : "-", question.order.rawValue, question.rater?.rawValue, question.count.map(String.init), found.type]
        words += found.genres + found.countries + [found.years.map { "\($0.lowerBound)-\($0.upperBound)" }, question.name.map { "“\($0.text)”" }]
        return words.compactMap { $0 }.joined(separator: " ")
    }

    @Test(arguments: [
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
    ])
    func understandsWhatPeopleAsk(text: String, meaning: String) { #expect(said(read(text)) == meaning) }

    /// "By" says that they made it, "with" that they are in it, and without either nobody knows.
    @Test func knowsWhatSomeoneDid() {
        #expect(read("best film by nolan")?.name?.role == .made && read("best film starring tom hanks")?.name?.role == .played)
        #expect(read("lowest rated marvel film")?.findings.topics.map(\.id) == ["marvel"])
        #expect(read("nolan films ranked").map { $0.name != nil && $0.name?.role == nil } == true)
    }

    /// Names, descriptions, and words that only look like a question.
    @Test(arguments: ["The Longest Day", "The Longest Yard", "Best in Show", "The Highest Note", "Top Gun", "Worst Person in the World", "Oldboy", "The Newest Thing", "Top Chef", "Best",
                      "Metacritic", "letterboxd", "best comedy", "hidden gems", "best hidden gems", "funny korean series from the 90s", "Tom Hanks", "imdb top 250", "The Greatest Show on Earth",
                      "The Best Years of Our Lives", "highest film", "films like Heat", "", "?", "top 10"])
    func leavesTheRestAlone(text: String) { #expect(read(text) == nil) }

    /// Nobody who types a film's name gets a question's answer in front of it.
    @Test func noNameIsAQuestion() {
        let asked = TasteTable.shared.titles.map(\.name).filter { read($0) != nil }
        #expect(asked.isEmpty)
    }

    @Test(arguments: [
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
    ])
    func understandsTheSameEverywhere(code: String, texts: [String]) throws {
        let list = try #require(WishWords.questions(code))
        let found = texts.map { said(Question($0, year: 2026, languages: [list])) }
        #expect(found[0] == "+ rating letterboxd movie", "\(texts[0])")
        #expect(found[1] == "+ rating metacritic 10 movie Horror" || found[1] == "+ rating metacritic 10 Horror", "\(texts[1])")
        #expect(found[2] == "+ length movie", "\(texts[2])")
        #expect(found[3] == "+ oscars movie", "\(texts[3])")
        #expect(found[4] == "- rating tomatoes movie", "\(texts[4])")
        #expect(found[5] == "+ rating movie “christopher nolan”", "\(texts[5])")
        #expect(found[6] == "+ money movie 1990-1999", "\(texts[6])")
    }

    /// Descriptions and names in these languages stay what they are, also as long as the question's words are among the others.
    @Test(arguments: ["es", "pt-BR", "fr", "de", "it", "ru", "tr", "ja", "ko", "zh-Hans"]) func knowsWhatEveryWordMeans(code: String) throws {
        let list = try #require(WishWords.questions(code)), names = TasteTable.shared.titles.map(\.name)
        let known = Set(WishWords.genres).union(WishWords.themes.keys)
        for (word, meanings) in list.everything {
            for one in meanings where Question.Meaning(rawValue: one) == nil && !known.contains(one) {
                var found = Findings()
                let isUnderstood = found.add(WishWords.Said(meaning: one, number: ["minutes": 90, "hours": 2, "decade": 90][one] ?? 1990, isSure: false), year: 2026)
                #expect(isUnderstood, "\(word) = \(one)")
            }
        }
        let asked = names.filter { Question($0, year: 2026, languages: [list]) != nil }
        #expect(asked.isEmpty)
    }
}
