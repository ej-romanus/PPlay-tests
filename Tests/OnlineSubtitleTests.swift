import Foundation
import Testing
@testable import PPlay

@Suite struct OnlineSubtitleTests {
    private func film(_ id: String, type: String = "movie", video: String? = nil) throws -> VideoNumber {
        try #require(VideoNumber(title: TitleRef(type: type, id: id, name: "A"), video: video))
    }

    private func one(_ name: String, group: String? = nil) -> OnlineSubtitle {
        OnlineSubtitle(url: URL(string: "https://subs.example/\(name.count)")!, language: "eng", name: name, group: group)
    }

    @Test func asksByTheNumberOnIMDb() throws {
        #expect(OnlineSubtitle.address(for: try film("tt0816692"))?.absoluteString == "https://opensubtitles-v3.strem.io/subtitles/movie/tt0816692.json")
        #expect(OnlineSubtitle.address(for: try film("tt0903747", type: "series", video: "tt0903747:1:2"))?.absoluteString
            == "https://opensubtitles-v3.strem.io/subtitles/series/tt0903747%3A1%3A2.json")
        #expect(OnlineSubtitle.address(for: try film("tt0903747", type: "series")) == nil, "which episode isn't known")
        #expect(OnlineSubtitle.address(for: try film("kitsu:7442", type: "series", video: "kitsu:7442:5")) == nil)
    }

    @Test func readsWhatTheSiteSays() throws {
        let answer = """
        {"subtitles":[{"id":"1","url":"https://subs5.strem.io/en/download/file/1","lang":"eng","m":"i","g":"1","subtitleFileName":"A.2014.720p.BluRay.x264-DAA-HI.srt",
        "releaseGroup":"DAA","fpsMilli":23976,"season":0},{"id":"2","url":"https://subs5.strem.io/en/download/file/1","lang":"eng"},{"url":"file:///etc/hosts","lang":"eng"},
        {"url":7},"no",{"url":"https://subs5.strem.io/en/download/file/3","lang":"pob","movieReleaseName":"A 2014"},{"url":"https://subs5.strem.io/en/download/file/4"}]}
        """
        let list = try #require(OnlineSubtitle.read(Data(answer.utf8)))
        #expect(list.map(\.name) == ["A.2014.720p.BluRay.x264-DAA-HI", "A 2014", ""], "each file once, and nothing from this device")
        #expect(list.map(\.language) == ["eng", "pob", ""])
        #expect(list.first?.group == "DAA" && list.first?.isForDeaf == true)
        #expect(list.first?.forPlayer.label.kind == .deaf)
        #expect(OnlineSubtitle.read(Data("<html>".utf8)) == nil)
        #expect(OnlineSubtitle.read(Data(#"{"subtitles":[]}"#.utf8)) == [])
    }

    /// Or a player would take all of a film's lines for its signs, or for the director's words.
    @Test func aFilmsNameSaysNothingAboutItsSubtitles() {
        for name in ["Signs.2002.1080p.BluRay.x264-A", "Alien.Directors.Cut.1979.BluRay", "Hi.Mom.1970.DVDRip"] { #expect(one(name).forPlayer.label.kind == .dialogue) }
    }

    @Test(arguments: [
        ("Film.2014.1080p.BluRay.x264-DAA.mkv", "Film.2014.1080p.BluRay.x264-DAA", nil, SubtitleMatch.same),
        ("Film.2014.1080p.BluRay.x264-DAA.mkv", "film 2014 1080p bluray x264 daa", nil, .same),
        ("Film.2014.2160p.BluRay.REMUX-DAA.mkv", "Film.2014.720p.BluRay.x264-DAA-HI", "DAA", .same),
        ("Film.2014.2160p.UHD.BluRay.REMUX-FGT.mkv", "Film.2014.720p.BluRay.x264-DAA", nil, .alike),
        ("Film.2014.1080p.WEB-DL.H264-NTb.mkv", "Film.2014.1080p.WEBRip.x264-ION10", nil, .alike),
        ("Film.2014.1080p.WEB-DL.H264-NTb.mkv", "Film.2014.720p.BluRay.x264-DAA", nil, .other),
        ("Film.2014.Extended.1080p.BluRay.x264-DAA.mkv", "Film.2014.1080p.BluRay.x264-DAA", nil, .other),
        ("Film.2014.1080p.BluRay.x264-DAA.mkv", "Film.2014.Theatrical.Cut.1080p.BluRay.x264-AB", nil, .alike),
        ("film.mp4", "Film.2014.720p.BluRay.x264-DAA", nil, .unknown),
        ("", "Film.2014.720p.BluRay.x264-DAA", nil, .unknown),
        ("Film.2014.1080p.BluRay.x264-DAA.mkv", "", nil, .unknown),
    ] as [(String, String, String?, SubtitleMatch)])
    func knowsWhichCopyItWasMadeFor(_ file: String, _ name: String, _ group: String?, _ match: SubtitleMatch) {
        #expect(ReleaseName(file).match(one(name, group: group)) == match, "\(file) and \(name)")
    }

    @Test func guessesWhatAFileIs() {
        func guess(_ file: String) -> String {
            let guess = ReleaseName.guess(file)
            return [guess.name, guess.season.map(String.init), guess.episode.map(String.init)].compactMap { $0 }.joined(separator: "/")
        }
        #expect(guess("Big.Buck.Bunny.2008.1080p.mkv") == "Big Buck Bunny")
        #expect(guess("Breaking.Bad.S01E02.720p.BluRay.mkv") == "Breaking Bad/1/2")
        #expect(guess("1917.2019.2160p.mkv") == "1917")
        #expect(guess("Sintel (2010) [1080p].mp4") == "Sintel")
        #expect(guess("[Group] Some Show - s2 e10.mkv") == "Some Show/2/10")
        #expect(guess("holiday.mov") == "holiday")
        #expect(guess("") == "")
        #expect(ReleaseName.guess("1917.2019.2160p.mkv").year == 2019 && ReleaseName.guess("Dune.1080p.mkv").year == nil)
    }
}

@MainActor @Suite struct SubtitleSearchTests {
    /// Answers without a network, and keeps what it was asked.
    private actor Site {
        private(set) var asked: [String] = []
        private var answers: [String: (Int, String)]
        init(_ answers: [String: (Int, String)]) { self.answers = answers }
        func answer(_ url: URL) throws -> (status: Int, answer: Data) {
            asked.append(url.absoluteString)
            guard let found = answers.first(where: { url.absoluteString.contains($0.key) })?.value else { throw URLError(.notConnectedToInternet) }
            return (found.0, Data(found.1.utf8))
        }
        func now(_ answers: [String: (Int, String)]) { self.answers = answers }
    }

    private func list(_ names: String...) -> String {
        let lines = names.enumerated().map { #"{"url":"https://subs.example/\#($0.offset)","lang":"eng","subtitleFileName":"\#($0.element).srt"}"# }
        return #"{"subtitles":[\#(lines.joined(separator: ","))]}"#
    }

    private func search(_ site: Site, _ id: String?, type: String = "movie") -> SubtitleSearch {
        SubtitleSearch(film: id.flatMap { VideoNumber(title: TitleRef(type: type, id: $0, name: "A"), video: $0) }) { try await site.answer($0) }
    }

    private func settle(_ search: SubtitleSearch) async {
        for _ in 0..<500 where search.state == .seeking { try? await Task.sleep(for: .milliseconds(10)) }
    }

    @Test func theBestForThisCopyComesFirst() async {
        let site = Site(["movie/tt1.json": (200, list("A.2014.HDTV.x264-LOL", "A.2014.WEBRip.x264-ONE", "A", "A.2014.1080p.WEB-DL.x264-TWO", "A.2014.720p.WEB-DL-THREE"))])
        let search = search(site, "tt1")
        search.look(for: "A.2014.2160p.WEB-DL.H265-TWO.mkv")
        #expect(search.state == .seeking)
        await settle(search)
        #expect(search.state == .done)
        #expect(search.found.map(\.subtitle.name) == ["A.2014.1080p.WEB-DL.x264-TWO", "A.2014.WEBRip.x264-ONE", "A.2014.720p.WEB-DL-THREE", "A", "A.2014.HDTV.x264-LOL"])
        search.look(for: "A.2014.2160p.WEB-DL.H265-TWO.mkv")
        await settle(search)
        #expect(await site.asked.count == 1, "it only asks once")
        #expect(await site.asked.allSatisfy { !$0.contains("TWO") }, "nobody hears what the file is called")
    }

    @Test func triesAgainWithoutAnAnswer() async {
        let site = Site([:]), search = search(site, "tt1")
        search.look(for: "")
        await settle(search)
        #expect(search.state == .failed)
        await site.now(["tt1": (404, "")])
        search.look(for: "")
        await settle(search)
        #expect(search.state == .done && search.found.isEmpty)
    }

    /// OpenSubtitles doesn't know the numbers of the sites for anime.
    @Test func animeIsLookedUpOnIMDb() async {
        let site = Site(["source=kitsu&id=7": (200, #"{"myanimelist":70,"imdb":"tt5","thetvdb-season":2}"#),
                         "imdb?id=tt5": (200, #"[{"myanimelist":70,"kitsu":7,"imdb":"tt5","media":"TV","thetvdb-season":2}]"#),
                         "series/tt5%3A2%3A3.json": (200, list("A.S02E03"))])
        let search = search(site, "kitsu:7:3", type: "series")
        search.look(for: "")
        await settle(search)
        #expect(search.found.map(\.subtitle.name) == ["A.S02E03"])
    }

    @Test func anotherTitleCanBeNamed() async {
        let site = Site(["series/tt2%3A1%3A4.json": (200, list("B.S01E04")), "series/tt2%3A1%3A6.json": (200, list("B.S01E06")), "movie/tt1.json": (200, list("A"))])
        let search = search(site, "tt1")
        search.look(for: "")
        await settle(search)
        search.pick(TitleRef(type: "series", id: "tt2", name: "B"), season: 1, episode: 4, for: "")
        await settle(search)
        #expect(search.other?.name == "B" && search.found.map(\.subtitle.name) == ["B.S01E04"])
        search.step(episode: 1, for: "", after: .milliseconds(100))
        search.step(episode: 1, for: "", after: .milliseconds(100))
        #expect(search.found.isEmpty && search.state == .seeking)
        await settle(search)
        #expect(search.other?.number.episode == 6 && search.found.map(\.subtitle.name) == ["B.S01E06"])
        #expect(await site.asked.allSatisfy { !$0.contains("%3A5") }, "nobody asked for the episode in between")
        search.step(season: 1, for: "", after: .milliseconds(1))
        #expect(search.other?.number.season == 2 && search.other?.number.episode == 1)
        search.forgetOther(for: "")
        await settle(search)
        #expect(search.other == nil && search.found.map(\.subtitle.name) == ["A"])
    }

    @Test func aFileThatNobodyKnowsAsksNothing() async {
        let site = Site([:]), search = search(site, nil)
        search.look(for: "Holiday.mp4")
        #expect(!search.knowsFilm && search.state == .waiting)
        #expect(await site.asked.isEmpty)
    }

    /// An add-on often has the same files, but only says their language.
    @Test func filesAreListedOnceWithTheirNames() throws {
        let found = ["A.2014-X", "A.2014-Y"].enumerated().map { place, name in
            SubtitleSearch.Found(subtitle: OnlineSubtitle(url: URL(string: "https://subs.example/\(place)")!, language: "eng", name: name), match: place == 0 ? .same : .unknown)
        }
        func track(_ id: Int, _ addon: String?) -> PlayerTrack { PlayerTrack(id: id, name: "English", selected: id == 2, label: TrackLabel(language: "en", isAdded: true, addon: addon)) }
        let places = [2: found[1].id, 3: URL(string: "https://other.example/1")!]
        let tracks = [track(1, nil), track(2, "Subs"), track(3, "More")]
        let list = FoundList(tracks, online: found, at: { places[$0.id] }, mine: "en")
        #expect(list.count == 3)
        let groups = list.groups(in: "en")
        #expect(groups.map(\.addon) == ["OpenSubtitles", "Subs", "More"])
        #expect(groups.flatMap(\.lines).map(\.id) == [.online(found[0].id), .track(2), .track(3)])
        #expect(groups.flatMap(\.lines).map(\.name) == ["A 2014-X", "A 2014-Y", "English"])
        #expect(groups.flatMap(\.lines).map(\.isOn) == [false, true, false])
        #expect(FoundList(tracks, online: found, at: { places[$0.id] }, isOther: true, mine: "en").count == 2)
    }

    @Test func thePickedFileIsAddedOnceAndShown() throws {
        let player = StandIn(), model = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A"), mpv: { player })
        model.start()
        defer { model.close() }
        player.say(.ready)
        let own = PlayerTrack(id: 1, name: "French", selected: true)
        player.say(.tracks(audio: [], subtitles: [own]))
        let file = OnlineSubtitle(url: URL(string: "https://subs.example/1")!, language: "eng", name: "A.2014-X").forPlayer
        model.add(file)
        #expect(player.chosenSubtitles == [2])
        player.say(.tracks(audio: [], subtitles: [own, PlayerTrack(id: 2, name: "English", selected: true, label: file.label)]))
        model.selectSubtitles(1)
        model.add(file)
        #expect(player.chosenSubtitles == [2, 1, 2] && model.choices.addedSubtitles.count == 1)
    }
}
