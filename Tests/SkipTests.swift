import Foundation
import Testing
@testable import PPlay

@Suite struct ChapterTests {
    @Test func endWhereTheNextOneStarts() {
        let chapters = Chapter.all([("Arrival", 0), ("Chapter 02", 60), ("The Reply", 200), ("Lost", 900)], length: 600)
        #expect(chapters == [Chapter(title: "Arrival", start: 0, end: 60), Chapter(title: "", start: 60, end: 200),
                             Chapter(title: "The Reply", start: 200, end: 600)])
        #expect(chapters.at(199)?.start == 60)
        #expect(chapters.at(200)?.title == "The Reply")
        #expect([Chapter]().at(5) == nil)
    }

    @Test(arguments: ["Chapter 4", "4", "Kapitel 12", "00:12:31.100", "", "  ", "Chapitre 3"])
    func numbersAreNoNames(title: String) { #expect(Chapter.all([(title, 0)], length: 10).first?.title == "") }

    @Test func gapsOnTheTimeline() {
        let chapters = Chapter.all([("", 0), ("", 250), ("", 251), ("", 500), ("", 999)], length: 1000)
        #expect(TimelinePlace.gaps(chapters, duration: 1000) == [0.25, 0.5])
        #expect(TimelinePlace.gaps(chapters, duration: 0).isEmpty)
    }
}

@Suite struct SkipNamesTests {
    @Test(arguments: ["Opening", "OP", "OP1", "Intro", "Main Titles", "Vorspann", "Générique", "オープニング", "Opening Credits", "Опенинг", "Sigla"])
    func openings(name: String) { #expect(SkipNames.kind(of: name) == .opening) }

    @Test(arguments: ["Credits", "End Credits", "ED", "Ending", "Abspann", "Générique de fin", "エンディング", "Outro", "Sigla finale"])
    func credits(name: String) { #expect(SkipNames.kind(of: name) == .credits) }

    @Test(arguments: ["Recap", "Previously on Lost", "Was bisher geschah", "前回のあらすじ"])
    func recaps(name: String) { #expect(SkipNames.kind(of: name) == .recap) }

    @Test(arguments: ["Post-credits scene", "Cold open", "Operation", "Credits Scene", "Opening night", "Introspection", "Education", "The Reply", "", "No intro"])
    func scenes(name: String) { #expect(SkipNames.kind(of: name) == nil) }

    @Test func plainCreditsAtTheStartAreAnOpening() {
        let chapters = Chapter.all([("Scene", 0), ("Credits", 60), ("Scene", 150), ("Credits", 1300)], length: 1400)
        #expect(SkipNames.parts(in: chapters).map(\.kind) == [.opening, .credits])
        #expect(SkipNames.parts(in: chapters).allSatisfy { $0.isSure })
    }

    @Test func ninetySecondsOnADiscOfAnime() {
        let chapters = Chapter.all([("", 0), ("", 120), ("", 210), ("", 1290), ("", 1380)], length: 1440)
        #expect(SkipNames.unnamed(in: chapters, length: 1440, besides: []).map(\.kind) == [.opening, .credits])
        #expect(SkipNames.unnamed(in: chapters, length: 1440, besides: [SkipPart(kind: .opening, start: 0, end: 90, isSure: true)]).map(\.kind) == [.credits])
    }
}

@Suite struct SkipVoteTests {
    private func opening(_ start: Double, _ end: Double, _ source: String, _ weight: Double = 1) -> SkipPart {
        SkipPart(kind: .opening, start: start, end: end, source: source, weight: weight)
    }

    @Test func twoThatAgreeAreSure() {
        let parts = SkipVote.settled([opening(60, 150, "A"), opening(62, 149, "B")], isFinal: false)
        #expect(parts.count == 1)
        #expect(parts.first?.isSure == true)
        #expect(parts.first?.end == 149)       // rather a little early
    }

    @Test func oneAloneIsSureOnlyAtTheEnd() {
        #expect(SkipVote.settled([opening(60, 150, "A")], isFinal: false).map(\.isSure) == [false])
        #expect(SkipVote.settled([opening(60, 150, "A")], isFinal: true).map(\.isSure) == [true])
        #expect(SkipVote.settled([opening(60, 150, "A", 0.5)], isFinal: true).map(\.isSure) == [false])
    }

    @Test func twoThatDifferOnlyGiveButtons() {
        let parts = SkipVote.settled([opening(60, 150, "A"), opening(400, 490, "B")], isFinal: true)
        #expect(parts.count == 2)
        #expect(parts.allSatisfy { !$0.isSure })
    }

    @Test func aWeakGuessNextToAGoodOneIsLeftOut() {
        let parts = SkipVote.settled([opening(60, 150, "A"), opening(400, 490, "B", 0.4)], isFinal: true)
        #expect(parts.map(\.start) == [60])
        #expect(parts.first?.isSure == true)
    }

    @Test func aListCountsOnce() {
        #expect(SkipVote.settled([opening(60, 150, "A"), opening(61, 151, "A")], isFinal: false).map(\.isSure) == [false])
    }

    @Test func movesToTheChaptersOfThisCopy() {
        let chapters = Chapter.all([("", 0), ("", 95), ("", 185), ("", 900)], length: 1400)
        #expect(SkipVote.fitted([opening(60, 150, "A")], to: chapters).map(\.start) == [95])
        #expect(SkipVote.fitted([opening(60, 150, "A")], to: []).map(\.start) == [60])
    }

    @Test func theFilmsOwnChaptersComeFirst() {
        let chapters = Chapter.all([("Scene", 0), ("Opening", 90), ("Scene", 180)], length: 1400)
        let parts = SkipVote.all([opening(10, 100, "A"), SkipPart(kind: .credits, start: 1300, end: 1400, source: "A")], chapters, length: 1400, isAnime: false)
        #expect(parts.map(\.kind) == [.opening, .credits])
        #expect(parts.first?.start == 90)
    }
}

@Suite struct SkipListTests {
    private let episode = VideoNumber(title: TitleRef(type: "series", id: "tt0903747", name: "A name"), video: "tt0903747:1:2")!

    private func read(_ list: SkipList, _ json: String, length: Double = 3000) -> SkipList.Answer {
        list.read(try? JSONSerialization.jsonObject(with: Data(json.utf8)), for: episode, length: length)
    }

    @Test func numbers() {
        #expect(episode.number == "tt0903747" && episode.season == 1 && episode.episode == 2 && episode.isSeries)
        let anime = VideoNumber(title: TitleRef(type: "series", id: "kitsu:7442", name: ""), video: "kitsu:7442:5")
        #expect(anime?.site == .kitsu && anime?.number == "7442" && anime?.season == nil && anime?.episode == 5)
        let film = VideoNumber(title: TitleRef(type: "movie", id: "tmdb:1396", name: ""), video: nil)
        #expect(film?.site == .tmdb && film?.isSeries == false)
        #expect(VideoNumber(title: TitleRef(type: "movie", id: "home:the-film", name: ""), video: "home:the-film") == nil)
        // The add-on's own title with IMDb's episodes.
        #expect(VideoNumber(title: TitleRef(type: "series", id: "home:7", name: ""), video: "tt0903747:3:4")?.season == 3)
    }

    /// Nothing about the viewer or the source goes to them.
    @Test func onlyNumbersAndTheLengthAreSent() {
        let sent = SkipList.addresses(for: episode, length: 3000).map(\.1.absoluteString)
        #expect(sent == [
            "https://api.theintrodb.org/v4/media?duration_ms=3000000&episode=2&imdb_id=tt0903747&season=1",
            "https://api.introdb.app/segments?episode=2&imdb_id=tt0903747&season=1",
            "https://api.skipdb.tv/api/segments?duration=3000&episode=2&imdb_id=tt0903747&season=1",
            "https://introhater.com/api/v1/segments/tt0903747:1:2",
        ])
        let film = VideoNumber(title: TitleRef(type: "movie", id: "tt1254207", name: ""), video: "tt1254207")!
        #expect(SkipList.addresses(for: film, length: 0).map(\.1.absoluteString) == [
            "https://api.theintrodb.org/v4/media?imdb_id=tt1254207", "https://api.introdb.app/segments?imdb_id=tt1254207&is_movie=true",
            "https://api.skipdb.tv/api/segments?imdb_id=tt1254207",
        ])
    }

    @Test func theIntroDB() {
        let answer = read(.theIntroDB, #"{"intro":[{"start_ms":null,"end_ms":62000,"confidence":0.9},{"start_ms":900000,"end_ms":960000,"confidence":0.2}],"credits":[{"start_ms":2900000,"end_ms":null}],"recap":[]}"#)
        #expect(answer.parts.map(\.kind) == [.opening, .credits])
        #expect(answer.parts.map(\.start) == [0, 2900])
        #expect(answer.parts.map(\.end) == [62, 3000])
    }

    @Test func introDB() {
        let answer = read(.introDB, #"{"intro":{"start_sec":61.5,"end_sec":150,"confidence":1},"recap":null,"outro":{"start_ms":2950000,"end_ms":3002000}}"#)
        #expect(answer.parts.map(\.start) == [61.5, 2950])
        #expect(answer.parts.last?.end == 3000)
    }

    @Test func skipDB() {
        let answer = read(.skipDB, #"{"segments":{"intro":{"start_ms":60000,"end_ms":150000,"match":"out-of-range"},"no_intro":false}}"#)
        #expect(answer.parts.map(\.weight) == [0.4])
        #expect(read(.skipDB, #"{"segments":{"no_intro":true}}"#).hasNoOpening)
        #expect(read(.introDB, #"{"intro":{"start_ms":0,"end_ms":0}}"#).hasNoOpening)
    }

    @Test func introHater() {
        let answer = read(.introHater, """
        [{"videoId":"tt0903747:1:2","start":60,"end":140,"label":"Intro"},
         {"videoId":"tt0903747:1:3","start":10,"end":90,"label":"Intro"},
         {"videoId":"tt0903747:1:2","start":116,"end":206,"label":"Intro"},
         {"videoId":"tt0903747:1:2","start":70,"end":150,"label":"Intro","seriesSkip":true},
         {"videoId":"tt0903747:1:2","start":70,"end":150,"label":"Intro","reportCount":2}]
        """)
        #expect(answer.parts.map(\.start) == [60])
        #expect(answer.parts.map(\.weight) == [0.5])
    }

    @Test func aniSkip() {
        let answer = read(.aniSkip, """
        {"found":true,"results":[{"interval":{"startTime":90.5,"endTime":180.5},"skipType":"op","episodeLength":1440},
         {"interval":{"startTime":1300,"endTime":1390},"skipType":"mixed-ed","episodeLength":1500}]}
        """, length: 1441)
        #expect(answer.parts.map(\.weight) == [1, 0.4])
        #expect(answer.parts.map(\.isMixed) == [false, true])
    }

    @Test func timesThatCantBeRightAreLeftOut() {
        #expect(read(.introDB, #"{"intro":{"start_sec":60,"end_sec":61}}"#).parts.isEmpty)
        #expect(read(.introDB, #"{"intro":{"start_sec":60,"end_sec":500}}"#).parts.isEmpty)
        #expect(read(.introDB, #"{"intro":{"start_sec":150,"end_sec":60}}"#).parts.isEmpty)
        #expect(read(.introDB, #"{"intro":{"start_sec":2950,"end_sec":3100}}"#).parts.isEmpty)
        #expect(read(.introDB, #"{"error":"Not found"}"#).parts.isEmpty)
        #expect(read(.introHater, "not json").parts.isEmpty)
    }

    @Test func findsAsTheyAnswer() async {
        let finder = SkipFinder(ask: { url in
            switch url.host {
            case "api.theintrodb.org": Data(#"{"intro":[{"start_ms":60000,"end_ms":150000}]}"#.utf8)
            case "api.introdb.app": Data(#"{"intro":{"start_sec":61,"end_sec":151}}"#.utf8)
            default: nil
            }
        }, patience: .seconds(60))
        var last: [SkipPart] = []
        for await parts in finder.parts(of: episode, length: 3000) { last = parts }
        #expect(last.count == 1)
        #expect(last.first?.isSure == true)
    }

    @Test func whatTheListsSaidIsKept() async throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: "Skips \(UUID())", directoryHint: .isDirectory)
        defer { try? FileManager.default.removeItem(at: folder) }
        let time = Clock(), asked = Asked(), memory = SkipMemory(folder: folder, now: { time.now })
        let plain = try #require(URL(string: "https://lists.example/media?episode=2&imdb_id=tt1")), exact = try #require(URL(string: "https://lists.example/media?duration_ms=3000&episode=2&imdb_id=tt1"))
        let other = try #require(URL(string: "https://lists.example/media?episode=3&imdb_id=tt1"))
        let answers: SkipFinder.Ask = { await asked.add($0); return Data("one".utf8) }, silent: SkipFinder.Ask = { await asked.add($0); return nil }
        #expect(await memory.ask(plain, with: silent) == nil)
        #expect(await memory.ask(plain, with: answers) == Data("one".utf8))
        #expect(await memory.ask(plain, with: silent) == Data("one".utf8))
        #expect(await asked.all.count == 2)
        // Another copy asks for itself, and without a connection what is known has to do.
        #expect(await memory.ask(exact, with: silent) == Data("one".utf8))
        #expect(await asked.all.count == 3)
        #expect(await memory.ask(other, with: silent) == nil)
        time.now += 15 * 24 * 60 * 60
        #expect(await memory.ask(plain, with: { _ in Data("two".utf8) }) == Data("two".utf8))
        #expect(await memory.ask(plain, with: silent) == Data("two".utf8))
        // It is on the device for the next start of the app too.
        #expect(await SkipMemory(folder: folder, now: { time.now }).ask(plain, with: silent) == Data("two".utf8))
    }

    private final class Clock: @unchecked Sendable { var now = Date(timeIntervalSince1970: 1_800_000_000) }

    @Test func onlyAgreedCreditsToTheEndEndAFilm() {
        func credits(_ start: Double, _ end: Double, agreed: Bool = true) -> SkipPart { SkipPart(kind: .credits, start: start, end: end, isSure: true, isAgreed: agreed) }
        #expect(UpNext.credits(2700, [credits(2350, 2696)]) == 2350)
        #expect(UpNext.credits(2700, [credits(2350, 2696, agreed: false)]) == nil)
        // Something of the story comes after them.
        #expect(UpNext.credits(2700, [credits(2350, 2600)]) == nil)
        #expect(UpNext.credits(2700, [credits(2350, 2660), SkipPart(kind: .preview, start: 2662, end: 2698, isSure: true)]) == 2350)
    }

    @Test func animeGoesByItsOwnNumbers() async {
        let asked = Asked()
        let finder = SkipFinder(ask: { url in
            await asked.add(url)
            if url.path.hasSuffix("/api/v2/ids") { return Data(#"{"myanimelist":11061,"imdb":"tt2098220","thetvdb-season":1}"#.utf8) }
            if url.host == "api.aniskip.com" {
                return Data(#"{"results":[{"interval":{"startTime":100,"endTime":190},"skipType":"op","episodeLength":1440}]}"#.utf8)
            }
            return nil
        }, patience: .seconds(60))
        let anime = VideoNumber(title: TitleRef(type: "series", id: "kitsu:6448", name: ""), video: "kitsu:6448:5")!
        var last: [SkipPart] = []
        for await parts in finder.parts(of: anime, length: 1440) { last = parts }
        #expect(last.map(\.start) == [100])
        #expect(await asked.all.contains { $0.contains("skip-times/11061/5") })
    }

    private actor Asked {
        var all: [String] = []
        func add(_ url: URL) { all.append(url.absoluteString) }
    }
}

@Suite struct SkipperTests {
    private let opening = SkipPart(kind: .opening, start: 60, end: 150, isSure: true)

    private func skipper(_ choice: SkipChoice, _ parts: [SkipPart]? = nil, isSeries: Bool = true) -> Skipper {
        let skipper = Skipper { _ in choice }
        skipper.knows(parts ?? [opening], length: 1500, isSeries: isSeries)
        return skipper
    }

    @Test func theButtonIsThereWhileThePartLasts() {
        let skipper = skipper(.button)
        #expect(skipper.moved(to: 59, isWatching: true) == nil && skipper.offer == nil)
        #expect(skipper.moved(to: 60, isWatching: true) == nil && skipper.offer == .skip(opening) && skipper.standsAlone)
        _ = skipper.moved(to: 140, isWatching: true)
        #expect(skipper.standsAlone)
        _ = skipper.moved(to: 149, isWatching: true)
        #expect(skipper.offer == nil)
        _ = skipper.moved(to: 70, isWatching: true)
        #expect(skipper.take() == 150)
        #expect(skipper.offer == .back(opening), "A single list may be wrong")
        // It lands a little before the end, which isn't a reason to offer the rest.
        _ = skipper.moved(to: 146, isWatching: true)
        #expect(skipper.offer == .back(opening))
        #expect(skipper.take() == 70)
        _ = skipper.moved(to: 70, isWatching: true)
        #expect(skipper.take() == 150)
        _ = skipper.moved(to: 157, isWatching: true)
        #expect(skipper.offer == nil)
    }

    @Test func whatTwoListsSayNeedsNoWayBack() {
        var sure = opening
        sure.isAgreed = true
        let skipper = skipper(.button, [sure])
        _ = skipper.moved(to: 70, isWatching: true)
        #expect(skipper.take() == 150 && skipper.offer == nil)
        _ = skipper.moved(to: 146, isWatching: true)
        #expect(skipper.offer == nil)
        _ = skipper.moved(to: 70, isWatching: true)
        #expect(skipper.offer == .skip(sure))
    }

    @Test func theShortButtonGoesByItself() {
        let skipper = skipper(.brief)
        _ = skipper.moved(to: 61, isWatching: true)
        #expect(skipper.standsAlone)
        _ = skipper.moved(to: 65, isWatching: true)
        #expect(!skipper.standsAlone)
        #expect(skipper.offer == .skip(opening))        // with the controls it is still there
    }

    @Test func skipsAtOnceButOnlyOnce() {
        let skipper = skipper(.atOnce)
        #expect(skipper.moved(to: 60, isWatching: false) == nil)       // paused, or a finger on the timeline
        #expect(skipper.moved(to: 60.5, isWatching: true) == 150)
        #expect(skipper.offer == .back(opening))
        #expect(skipper.moved(to: 151, isWatching: true) == nil && skipper.offer == .back(opening))
        #expect(skipper.take() == 60)
        #expect(skipper.moved(to: 60, isWatching: true) == nil)
        #expect(skipper.offer == .skip(opening))
    }

    @Test func theWayBackGoesAfterAMoment() {
        let skipper = skipper(.atOnce)
        _ = skipper.moved(to: 60, isWatching: true)
        _ = skipper.moved(to: 157, isWatching: true)
        #expect(skipper.offer == nil)
    }

    @Test func anOpeningRightAfterARecapGoesToo() {
        let recap = SkipPart(kind: .recap, start: 0, end: 60, isSure: true), skipper = skipper(.atOnce, [recap, opening])
        #expect(skipper.moved(to: 1, isWatching: true) == 150)
        #expect(skipper.offer == .back(recap) && skipper.take() == 0)
        // One button for both, too.
        let byHand = self.skipper(.button, [recap, opening])
        _ = byHand.moved(to: 1, isWatching: true)
        #expect(byHand.takesOpening && byHand.take() == 150)
        // With a scene between them there are two steps.
        let apart = self.skipper(.atOnce, [SkipPart(kind: .recap, start: 0, end: 40, isSure: true), opening])
        #expect(apart.moved(to: 1, isWatching: true) == 40)
        #expect(apart.moved(to: 60.2, isWatching: true) == 150)
    }

    @Test func leavesAloneWhatItIsToldTo() {
        let skipper = skipper(.never)
        #expect(skipper.moved(to: 70, isWatching: true) == nil && skipper.offer == nil)
    }

    @Test func onlyAsksWhenItIsNotSure() {
        var guess = opening
        guess.isSure = false
        #expect(skipper(.atOnce, [guess]).moved(to: 70, isWatching: true) == nil)
        #expect(skipper(.atOnce, isSeries: false).moved(to: 70, isWatching: true) == nil)
        // An opening can't be that late.
        #expect(skipper(.atOnce, [SkipPart(kind: .opening, start: 1000, end: 1090, isSure: true)]).moved(to: 1010, isWatching: true) == nil)
    }

    @Test func creditsAtTheEndLeadNowhere() {
        let last = skipper(.button, [SkipPart(kind: .credits, start: 1400, end: 1500, isSure: true)])
        #expect(last.moved(to: 1420, isWatching: true) == nil && last.offer == nil)
        let early = skipper(.atOnce, [SkipPart(kind: .credits, start: 1380, end: 1450, isSure: true)])
        #expect(early.moved(to: 1385, isWatching: true) == 1450)
    }
}

@Suite @MainActor struct CompanionTests {
    @Test func movesTheFilmPastItsOpening() {
        let player = StandIn(), model = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A"), mpv: { player })
        let companion = Companion(model: model, number: nil)
        model.onReport = { companion.hears($0) }
        model.start()
        defer { model.close() }
        player.say(.ready)
        player.say(.chapters(Chapter.all([("Scene", 0), ("Opening", 60), ("Scene", 150)], length: 1500)))
        player.say(.picture)
        player.say(.time(61, duration: 1500, buffered: 100))
        #expect(companion.skipper.offer == .skip(SkipPart(kind: .opening, start: 60, end: 150, isSure: true, isAgreed: true)))
        companion.skip()
        #expect(player.seeks == [150])
    }

    @Test func resumesALittleEarlier() {
        #expect(Resume.earlier(300, by: 5) == 295)
        #expect(Resume.earlier(3, by: 5) == 0)
        #expect(Resume.earlier(300, by: 0) == 300)
    }
}
