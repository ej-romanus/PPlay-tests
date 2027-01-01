import Foundation
import Testing
@testable import PPlay

/// The answers are what an add-on really sent for Terrace House, where the next episode came from another series.
struct StrayFilesTests {
    private static let batch = "0123456789abcdef0123456789abcdef01234567"
    private let nextDoor = "Terrace House: Boys × Girls Next Door"

    private func file(_ name: String, _ megabytes: Double, hash: String? = batch, kind: Source.Kind = .torrent) -> Source {
        Source(id: name, kind: kind, name: "Home Cloud\n1080p",
               description: "Terrace House (2012-2020) [1080p][WEBRip][AV1][Multi-Subs][Batch]\nFolder/\(name)\n👤 5 💾 \(megabytes) MB",
               file: name, hashes: hash.map { [$0] } ?? [])
    }

    private func sources(_ items: [Source], last: String? = nil) -> Sources {
        Sources(video: "v", groups: [Sources.Group(id: "one", addon: "Home Cloud", state: .ready, items: items)], last: last)
    }

    private func first(hash: String? = batch, kind: Source.Kind = .torrent) -> [Source] {
        [file("Terrace House - Aloha State - S02E01.mkv", 434.77, hash: hash, kind: kind), file("Terrace House - Boys x Girls Next Door - S02E01.mkv", 303.48, hash: hash, kind: kind),
         file("Terrace House - Boys and Girls in the City - S01E14.mkv", 363.05, hash: hash, kind: kind), file("Terrace House - Tokyo 2019-2020 - S02E14.mkv", 472.75, hash: hash, kind: kind)]
    }

    private func strays(_ names: [String], of film: WantedFile, hash: String? = batch) -> Set<String> {
        StrayFiles.ids(in: sources(names.map { file($0, 400, hash: hash) }), for: film)
    }

    @Test(arguments: SourceAim.allCases, [batch, nil]) func playsTheSeriesThatWasAskedFor(_ aim: SourceAim, _ hash: String?) {
        let taste = SourceTaste(aim: aim, film: WantedFile(nextDoor, season: 2, episode: 1))
        for kind in [Source.Kind.torrent, .link] {
            let items = first(hash: hash, kind: kind)
            #expect(SourceChooser.ranked(sources(items), on: Screen(), taste: taste).map(\.id) == ["Terrace House - Boys x Girls Next Door - S02E01.mkv"])
            // The largest file is Tokyo's, and that is what played.
            #expect(SourceChooser.ranked(sources(items), on: Screen(), taste: SourceTaste(aim: .quality)).first?.id == "Terrace House - Tokyo 2019-2020 - S02E14.mkv")
            // The others can still be picked by hand.
            let list = SourceChooser.listed(sources(items), on: Screen(), taste: taste)
            #expect(list.all.map(\.isStray) == [false, true, true, true] && list.quality == nil)
        }
    }

    @Test func staysWithTheSeriesAndNotOnlyWithTheTorrent() {
        // The core takes the first file of the same torrent for the next episode.
        let all = first() + [Source(id: "other", kind: .torrent, name: "Home Cloud\n4K", file: "Terrace.House.Boys.x.Girls.Next.Door.S02E01.2160p.mkv", hashes: ["b"])]
        let taste = SourceTaste(aim: .quality, keepsLast: true, film: WantedFile(nextDoor, season: 2, episode: 1))
        #expect(SourceChooser.ranked(sources(all, last: all[0].id), on: Screen(), taste: taste).map(\.id) == [all[1].id, "other"])
        #expect(SourceChooser.ranked(sources(all), on: Screen(), taste: taste).first?.id == "other")
    }

    @Test func everySeriesOfTheBatchFindsItsOwn() {
        let names = first().map(\.id)
        for (series, season, episode, own) in [("Terrace House: Aloha State", 2, 1, 0), ("Terrace House: Boys & Girls in the City", 1, 14, 2), ("Terrace House: Tokyo 2019-2020", 2, 14, 3)] {
            #expect(strays(names, of: WantedFile(series, season: season, episode: episode)) == Set(names).subtracting([names[own]]))
        }
        // The same season, and only the number tells.
        #expect(strays(["Dust Choir - S01E14.mkv", "Dust Choir - S02E01.mkv"], of: WantedFile("Dust Choir", season: 2, episode: 1)) == ["Dust Choir - S01E14.mkv"])
        // The name of one series can be the beginning of another's.
        #expect(strays(["Star Trek Discovery S01E01.mkv", "Star Trek S01E01.mkv"], of: WantedFile("Star Trek", season: 1, episode: 1)) == ["Star Trek Discovery S01E01.mkv"])
    }

    @Test func theSameSeriesIsKnownElsewhereToo() {
        let other = file("Terrace.House.Aloha.State.S02E01.1080p.NF.WEB-DL.mkv", 900, hash: "c"), stranger = file("the.house.next.door.s02e102.1080p.web.h264.mkv", 1800, hash: "d")
        let found = StrayFiles.ids(in: sources(first() + [other, stranger]), for: WantedFile(nextDoor, season: 2, episode: 1))
        #expect(found.count == 5 && found.isSuperset(of: [other.id, stranger.id]))
    }

    @Test func whatFitsAsWellAsAnythingIsLeftAlone() {
        let film = WantedFile("My Hero Academia", season: 2, episode: 1)
        // Another language, another way of counting, and names that say nothing.
        #expect(strays(["Boku no Hero Academia S02E01.mkv"], of: film).isEmpty)
        #expect(strays(["Boku no Hero Academia - S01E14.mkv"], of: film, hash: nil).isEmpty)
        #expect(StrayFiles.ids(in: sources([file("Boku no Hero Academia S02E01 1080p.mkv", 900, hash: "a"), file("My.Hero.Academia.S02E01.720p.mkv", 300, hash: "b")]), for: film).isEmpty)
        #expect(strays(["Shingeki no Kyojin - S01E01.mkv", "Attack on Titan - S01E01.mkv"], of: WantedFile("Attack on Titan", season: 1, episode: 1)).isEmpty)
        #expect(strays(["[Group] Dust Choir - 05.mkv", "05.mkv", "Dust Choir S01E05v2.mkv"], of: WantedFile("Dust Choir", season: 1, episode: 5)).isEmpty)
        // Two copies of one episode, and one file for two.
        #expect(strays(["[A] Dust Choir (Dub) - S01E02.mkv", "Dust Choir - S01E01-E02.mkv", "dust.choir.1x02.avi"], of: WantedFile("Dust Choir", season: 1, episode: 2)).isEmpty)
        // A film has no episodes.
        #expect(strays(first().map(\.id), of: WantedFile(nextDoor)).isEmpty)
    }

    @Test func anotherFilmWithTheSameName() {
        func strays(_ names: [String], of name: String, _ year: Int?) -> Set<String> { self.strays(names, of: WantedFile(name, year: year)) }
        let dune = ["Dune.Part.One.2021.2160p.REMUX.mkv", "Dune.2021.1080p.WEB-DL.mkv", "Dune.1984.2160p.REMUX.mkv", "Dune.Part.Two.2024.2160p.REMUX.mkv", "Dune.2160p.mkv"]
        #expect(strays(dune, of: "Dune", 2021) == [dune[2], dune[3]] && strays(dune, of: "Dune", 1984) == Set(dune[...3]).subtracting([dune[2]]))
        #expect(strays(dune, of: "Dune: Part Two", 2024) == Set(dune[...2]) && strays(dune, of: "Dune", nil).isEmpty)
        #expect(strays(["Kill.Bill.Vol.1.2003.mkv", "Kill.Bill.Vol.2.2004.mkv"], of: "Kill Bill: Vol. 1", 2003) == ["Kill.Bill.Vol.2.2004.mkv"])
        let hallows = ["Harry.Potter.and.the.Deathly.Hallows.Part.1.2010.mkv", "Harry.Potter.and.the.Deathly.Hallows.Part.2.2011.mkv"]
        #expect(strays(hallows, of: "Harry Potter and the Deathly Hallows: Part 2", 2011) == [hallows[0]])
        // A number in the title, a collection, a festival's year, and a name in other letters.
        #expect(strays(["Blade.Runner.2049.2017.2160p.mkv", "Blade.Runner.2049.2160p.mkv", "Blade.Runner.1982.2160p.mkv"], of: "Blade Runner 2049", 2017) == ["Blade.Runner.1982.2160p.mkv"])
        #expect(strays(["2012.2009.1080p.mkv", "2012.1080p.mkv"], of: "2012", 2009).isEmpty)
        #expect(strays(["Dust.Choir.2001.mkv", "Dust.Choir.Trilogy.2001-2003.mkv", "Оппенгеймер.1999.mkv"], of: "Dust Choir", 2001).isEmpty)
        #expect(strays(["Dust.Choir.2023.mkv", "Dust.Choir.2024.mkv"], of: "Dust Choir", 2024).isEmpty)
        // Rather another year than nothing.
        #expect(strays(["Dust.Choir.1978.mkv", "Dust.Choir.1999.mkv"], of: "Dust Choir", 2022).isEmpty)
        let list = SourceChooser.listed(sources(dune.map { file($0, 9000) }), on: Screen(), taste: SourceTaste(aim: .quality, film: WantedFile("Dune", year: 2021)))
        #expect(list.all.filter(\.isStray).map(\.strayYear).sorted { $0 ?? 0 < $1 ?? 0 } == [1984, 2024])
    }

    @Test func theSeasonBeforeIsNotCountedFromTheFirst() {
        let names = ["Severance.S01E01.1080p.REMUX.mkv", "Severance.S02E01.1080p.WEB-DL.mkv"], film = WantedFile("Severance", season: 2, episode: 1)
        #expect(StrayFiles.ids(in: sources(names.map { file($0, 900, hash: $0) }), for: film) == [names[0]])
        #expect(StrayFiles.ids(in: sources([file(names[0], 900)]), for: film).isEmpty)
        // This can be the fifteenth of them all.
        let later = ["Severance.S01E15.mkv", "Severance.S02E01.mkv"]
        #expect(StrayFiles.ids(in: sources(later.map { file($0, 900, hash: $0) }), for: film).isEmpty)
    }

    @Test func readsTheNumberFromTheEpisodesId() {
        let film = TitleRef(type: "movie", id: "tt9", name: "Dust Choir")
        #expect(WantedFile(film, video: nil, release: "2021").year == 2021 && WantedFile(film, video: nil).year == nil && WantedFile(film, video: nil).isFilm)
        let title = TitleRef(type: "series", id: "tt2562280", name: nextDoor)
        #expect(WantedFile(title, video: "tt2562280:2:1") == WantedFile(nextDoor, season: 2, episode: 1))
        #expect(WantedFile(title, video: "kitsu:7442:5") == WantedFile(nextDoor, episode: 5))
        #expect(WantedFile(title, video: "tvdb:264450:2:1") == WantedFile(nextDoor, season: 2, episode: 1))
        #expect(WantedFile(title, video: nil).episode == nil && WantedFile(title, video: "own-id").episode == nil)
        #expect(WantedFile(TitleRef(type: "movie", id: "tt9", name: "Dust Choir"), video: "tt9").episode == nil)
    }

    @Test func hundredsOfSourcesTakeNoTime() {
        let many = sources((0..<600).map { file("Dust.Choir.S01E02.1080p.WEB-DL.DDP5.1.H.264-GROUP\($0).mkv", 900, hash: "\($0)") })
        let time = ContinuousClock().measure { #expect(StrayFiles.ids(in: many, for: WantedFile("Dust Choir", season: 1, episode: 2)).isEmpty) }
        #expect(time < .milliseconds(250), "\(time)")
    }

    @Test func aDownloadIsReplacedByTheSameSeries() throws {
        let saved = #"{"stream": {"url": "https://a.example/gone.mkv", "name": "Old"}, "streamRequest": {"base": "https://addon.example/manifest.json", "path": {"type": "series", "id": "tt2562280:2:1"}}}"#
        let streams = first().map { ["url": "https://a.example/\(Self.batch)/\($0.id.replacing(" ", with: "."))", "name": "Home Cloud 1080p", "behaviorHints": ["filename": $0.id]] as [String: Any] }
        let answer = try JSONSerialization.data(withJSONObject: ["streams": streams]), source = try #require(FreshSource(saved: saved))
        let title = TitleRef(type: "series", id: "tt2562280", name: nextDoor, video: "tt2562280:2:1")
        let found = try #require(source.choose(from: answer, without: [], mayChange: true, of: title, on: Screen()))
        #expect(found.file == "Terrace House - Boys x Girls Next Door - S02E01.mkv")
        // Rather nothing than another series.
        #expect(source.choose(from: answer, without: [found.url], mayChange: true, of: title, on: Screen()) == nil)
    }
}
