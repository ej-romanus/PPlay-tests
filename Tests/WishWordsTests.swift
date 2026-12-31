import Foundation
import Testing
@testable import PPlay

/// Descriptions in the ten languages besides English.
struct WishWordsTests {
    private static let codes = ["es", "pt-BR", "fr", "de", "it", "ru", "tr", "ja", "ko", "zh-Hans"]

    private func wish(_ text: String, _ code: String) throws -> Wished? {
        let list = try #require(WishWords.named(code))
        return Wished(text, year: 2026, languages: [list])
    }

    /// The same descriptions in every language.
    @Test(arguments: [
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
    ])
    func understandsTheSameEverywhere(code: String, texts: [String]) throws {
        let found = try texts.compactMap { try wish($0, code) }
        let unknown = try texts.filter { try wish($0, code) == nil }
        try #require(unknown.isEmpty, "\(unknown)")
        let (korean, british, short, time, old, hidden) = (found[0].ideas, found[1].ideas, found[2].ideas, found[3].ideas, found[4].ideas, found[5].ideas)
        #expect(korean.map(\.id) == ["described/movie"] && korean[0].genres == ["Horror"] && korean[0].countries == ["South Korea"] && korean[0].years == 1990...1999)
        #expect(british.map(\.id) == ["described/series"] && british[0].genres == ["Crime"] && british[0].countries == ["United Kingdom"])
        #expect(short.first?.genres == ["Comedy"] && short.first?.longest == 90)
        #expect(time.map(\.id) == ["described/movie"] && time[0].words.contains("time loop") && time[0].genres.isEmpty)
        #expect(old.first?.years == 1900...1969)
        #expect(hidden.first?.isHidden == true)
        let areSure = found.dropLast().map(\.isSure)
        #expect(!areSure.contains(false), "\(areSure)")
    }

    @Test(arguments: [
        ("es", "películas como Heat", "algo parecido a The Long Tide"), ("pt-BR", "filmes como Heat", "algo parecido com The Long Tide"),
        ("fr", "des films comme Heat", "quelque chose dans le genre de The Long Tide"), ("de", "Filme wie Heat", "etwas Ähnliches wie The Long Tide"),
        ("it", "film come Heat", "qualcosa di simile a The Long Tide"), ("ru", "фильмы, похожие на Heat", "что-нибудь вроде The Long Tide"),
        ("tr", "Heat gibi filmler", "The Long Tide’a benzer bir şey"), ("ja", "Heatみたいな映画", "The Long Tideのようなもの"),
        ("ko", "Heat 같은 영화", "The Long Tide 비슷한 거"), ("zh-Hans", "类似Heat的电影", "像The Long Tide一样的东西"),
    ])
    func understandsLikeness(code: String, films: String, something: String) throws {
        let one = try wish(films, code), other = try wish(something, code)
        #expect(one?.like == "heat" && one?.likeType == "movie")
        #expect(other?.like.map { SearchName($0).plain } == "longtide" || other?.like.map { SearchName($0).plain } == "thelongtide")
        #expect(other?.likeType == nil)
    }

    /// What is or could be a name isn't a description, or at least not surely one.
    @Test(arguments: [
        ("es", ["El Padrino", "Penélope Cruz", "Como agua para chocolate", "1917", "Volver", "Amor", "La casa de papel", "Serie", "El"]),
        ("pt-BR", ["Cidade de Deus", "Central do Brasil", "Tropa de Elite", "Wagner Moura", "2012", "Como", "Filmes"]),
        ("fr", ["Amélie", "Intouchables", "Léa Seydoux", "La Haine", "Comme un avion", "1917", "Films"]),
        ("de", ["Das Boot", "Lola rennt", "Good Bye, Lenin!", "Til Schweiger", "Wie im Himmel", "Dark", "Filme"]),
        ("it", ["La vita è bella", "Sophia Loren", "Il postino", "Come te nessuno mai", "Gomorra", "Serie"]),
        ("ru", ["Брат", "Ирония судьбы", "Данила Козловский", "Как я стал русским", "Сталкер", "Фильмы"]),
        ("tr", ["Babam ve Oğlum", "Haluk Bilginer", "Bir Başkadır", "Ezel", "Filmler"]),
        ("ja", ["千と千尋の神隠し", "君の名は", "宮崎駿", "鬼滅の刃", "半沢直樹", "映画"]),
        ("ko", ["기생충", "오징어 게임", "송강호", "도깨비", "올드보이", "영화"]),
        ("zh-Hans", ["霸王别姬", "三体", "周星驰", "流浪地球", "甄嬛传", "电影"]),
    ])
    func leavesNamesAlone(code: String, names: [String]) throws {
        for name in names {
            let found = try wish(name, code)
            #expect(found?.isSure != true, "\(name)")
        }
    }

    @Test(arguments: codes) func knowsWhatEveryWordMeans(code: String) throws {
        let list = try #require(WishWords.named(code))
        var meanings: [String: [String]] = [:]
        for (word, meaning) in list.everything {
            let other = meanings[word] ?? meaning
            #expect(other == meaning, "\(word)")
            meanings[word] = meaning
            for one in meaning {
                // A number that makes sense for each.
                let number = ["minutes": 90, "hours": 2, "decade": 90][one] ?? 1990
                var found = Findings()
                let isUnderstood = found.add(WishWords.Said(meaning: one, number: word.contains("#") ? number : nil, isSure: false), year: 2026)
                #expect(isUnderstood, "\(word) = \(one)")
            }
        }
        // Every genre, theme and country that a list should have.
        let known = Set(meanings.values.joined())
        let missing = WishWords.genres.union(WishWords.themes.keys).union(WishTopic.all.map(\.id)).union(HomePlan.places.map(\.word)).subtracting(known)
        #expect(missing.isEmpty)
        #expect(WishWords.themes.values.allSatisfy { id in HomePlan.themes.contains { $0.id == id } })
    }

    /// The search page offers these, so they have to work in the words of each language.
    @Test(arguments: codes) func understandsTheExamples(code: String) throws {
        let list = try #require(WishWords.named(code)), folder = try #require(Bundle.main.path(forResource: code, ofType: "lproj"))
        let words = try #require(Bundle(path: folder))
        #expect(DescribeStrip.examples.count == 20)
        for example in DescribeStrip.examples {
            let said = words.localizedString(forKey: example, value: "", table: nil), wish = Wished(said, year: 2026, languages: [list])
            #expect(wish != nil, "\(example) is \(said)")
            // What the same words in English mean.
            let english = Wished(example, year: 2026, languages: [])
            #expect(wish?.ideas.first?.years == english?.ideas.first?.years && wish?.ideas.first?.longest == english?.ideas.first?.longest, "\(said)")
            #expect(Set(wish?.ideas.first?.countries ?? []) == Set(english?.ideas.first?.countries ?? []), "\(said)")
        }
    }

    /// What the search page offers to ask.
    @Test(arguments: DescribeStrip.questions) func answersTheOfferedQuestions(question: String) { #expect(Question(question, year: 2026) != nil) }

    @Test(arguments: codes) func answersTheOfferedQuestions(code: String) throws {
        let list = try #require(WishWords.questions(code)), folder = try #require(Bundle.main.path(forResource: code, ofType: "lproj"))
        let words = try #require(Bundle(path: folder))
        for example in DescribeStrip.questions {
            let said = words.localizedString(forKey: example, value: "", table: nil), question = Question(said, year: 2026, languages: [list])
            let english = Question(example, year: 2026, languages: [])
            #expect(question?.order == english?.order && question?.isHighest == true && question?.rater == english?.rater && question?.types == english?.types, "\(said)")
            #expect((question?.name == nil) == (english?.name == nil), "\(said)")
        }
    }

    @Test func triesTheViewersLanguagesAndThenEnglish() {
        #expect(WishWords.inUse("de", ["de-DE", "ko-KR", "en-US", "xx"]).count == 2)
        #expect(Wished("sci-fi movies under 2 hours", year: 2026, languages: [.german, .japanese])?.ideas.first?.longest == 120)
        #expect(Wished("Filme mit Vampiren", year: 2026, languages: []) == nil)
    }
}
