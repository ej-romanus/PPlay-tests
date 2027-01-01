import Foundation
import Observation
import os
import Security
import Testing
#if os(iOS)
import UIKit
#endif
@testable import PPlay

/// An account with a library and one add-on, all made up. The rest of what the core does is tested in Libraries/Core.
private final class FakeWorld: @unchecked Sendable {
    private let lock = NSLock()
    private var kept: [[String: Any]] = []
    private var asked: [URLRequest] = []
    private var forgot = 0
    private var trakt = false

    var hasTrakt: Bool {
        get { trakt }
        set { lock.withLock { trakt = newValue } }
    }

    var network: CoreNetwork {
        CoreNetwork { [self] request, answer in
            let found = lock.withLock { reply(to: request) }
            DispatchQueue.global().async { answer(found) }
        } forget: { [self] in lock.withLock { forgot += 1 } }
    }

    var requests: [URLRequest] { lock.withLock { asked } }
    /// How often the kept answers were dropped.
    var timesForgotten: Int { lock.withLock { forgot } }

    /// Where the account says that the viewer is, in milliseconds.
    func place(in id: String) -> Int? {
        lock.withLock { (kept.last { $0["_id"] as? String == id }?["state"] as? [String: Any])?["timeOffset"] as? Int }
    }

    private func reply(to request: URLRequest) -> CoreNetwork.Answer {
        asked.append(request)
        let body = request.httpBody.flatMap { try? JSONSerialization.jsonObject(with: $0) } as? [String: Any] ?? [:]
        switch request.url!.absoluteString {
        case "https://api.strem.io/api/login":
            return body["password"] as? String == "right" ? json(#"{"result": {"authKey": "key", "user": \#(user)}}"#)
                : json(#"{"error": {"message": "Wrong password", "code": 3}}"#)
        case "https://api.strem.io/api/register": return json(#"{"result": {"authKey": "key", "user": \#(user)}}"#)
        case "https://api.strem.io/api/getUser":
            // By now the viewer has connected Trakt.
            let trakt = #"{"trakt": {"created_at": \#(Int(Date().timeIntervalSince1970)), "expires_in": 7776000, "access_token": "key"}, "#
            return json(#"{"result": \#(hasTrakt ? trakt + user.drop { $0 != "{" }.dropFirst() : user)}"#)
        case "https://api.strem.io/api/saveUser": return json(#"{"result": {"success": true}}"#)
        case "https://api.strem.io/api/addonCollectionGet":
            return json(#"""
                {"result": {"lastModified": "2025-01-01T00:00:00Z", "addons": [{"transportUrl": "https://films.example/manifest.json",
                "flags": {"official": false, "protected": false}, "manifest": \#(manifest)}]}}
                """#)
        case "https://api.strem.io/api/datastoreMeta": return json(#"{"result": [["f2", 1748736000000]]}"#)
        case "https://api.strem.io/api/datastoreGet":
            return json(#"""
                {"result": [{"_id": "f2", "name": "Film f2", "type": "movie", "poster": "not an address at all", "posterShape": "poster",
                "removed": false, "temp": false, "_ctime": "2025-01-01T00:00:00Z", "_mtime": "2025-06-01T00:00:00Z",
                "state": {"lastWatched": "2025-06-01T00:00:00Z", "timeWatched": 60000, "timeOffset": 60000, "overallTimeWatched": 60000,
                "timesWatched": 0, "flaggedWatched": 0, "duration": 120000, "video_id": "f2", "watched": null, "noNotif": false}}]}
                """#)
        case "https://api.strem.io/api/datastorePut":
            kept += body["changes"] as? [[String: Any]] ?? []
            return json(#"{"result": {"success": true}}"#)
        case "https://link.stremio.com/api/v2/create?type=Create":
            return json(#"{"result": {"code": "ABCD", "link": "https://link.example/?code=ABCD", "qrcode": ""}}"#)
        case "https://films.example/manifest.json": return json(manifest)
        case "https://films.example/addon_catalog/all/community.json":
            let another = manifest.replacingOccurrences(of: "Films", with: "Others")
            return json(#"""
                {"addons": [{"transportUrl": "https://films.example/manifest.json", "manifest": \#(manifest)},
                {"transportUrl": "https://others.example/manifest.json", "manifest": \#(another)}]}
                """#)
        case "https://films.example/catalog/movie/soon/calendarVideosIds=f2.json":
            return json(#"""
                {"metasDetailed": [{"id": "f2", "type": "movie", "name": "Film f2", "videos": [{"id": "f2:1:1", "title": "Pilot",
                "season": 1, "episode": 1, "released": "2020-01-01T00:00:00Z"}]}]}
                """#)
        case "https://films.example/catalog/movie/top.json", "https://films.example/catalog/movie/top/search=film.json",
             "https://films.example/catalog/movie/top/genre=Drama.json":
            return json(#"""
                {"metas": [{"id": "f1", "type": "movie", "name": "Film f1", "poster": "https://films.example/f1.jpg", "genres": ["Drama"]}]}
                """#)
        case "https://films.example/meta/movie/f1.json":
            return json(#"""
                {"meta": {"id": "f1", "type": "movie", "name": "Film f1", "imdbRating": "8.1", "runtime": "90 min",
                "background": "https://films.example/f1-wide.jpg", "trailers": [{"source": "trailer1", "type": "Trailer"}]}}
                """#)
        case "https://films.example/meta/movie/f3.json":
            return json(#"{"meta": {"id": "f3", "type": "movie", "name": "Film f3", "background": "https://films.example/f3-wide.jpg"}}"#)
        case "https://films.example/stream/movie/f3.json":
            return json(#"{"streams": [{"name": "Torrent", "infoHash": "0123456789abcdef0123456789abcdef01234567", "fileIdx": 3}]}"#)
        // Nobody has this one yet.
        case "https://films.example/stream/movie/f4.json": return json(#"{"streams": []}"#)
        case "https://films.example/meta/series/s1.json":
            return json(#"""
                {"meta": {"id": "s1", "type": "series", "name": "Series s1", "videos": [{"id": "s1:1:1", "title": "Pilot",
                "season": 1, "episode": 1, "released": "2020-01-01T00:00:00Z", "thumbnail": "https://films.example/s1-1.jpg"}]}}
                """#)
        case "https://films.example/meta/series/s2.json":
            return json(#"""
                {"meta": {"id": "s2", "type": "series", "name": "Series s2", "videos": [
                {"id": "s2:1:1", "title": "Pilot", "season": 1, "episode": 1, "released": "2020-01-01T00:00:00Z"},
                {"id": "s2:1:2", "title": "Night Shift", "season": 1, "episode": 2, "released": "2020-01-08T00:00:00Z"}]}}
                """#)
        case "https://films.example/stream/series/s2:1:1.json", "https://films.example/stream/series/s2%3A1%3A1.json":
            return json(#"{"streams": [{"name": "Torrent", "infoHash": "0123456789abcdef0123456789abcdef01234567", "fileIdx": 1}]}"#)
        case "https://films.example/stream/series/s2:1:2.json", "https://films.example/stream/series/s2%3A1%3A2.json":
            return json(#"{"streams": [{"name": "Torrent", "infoHash": "0123456789abcdef0123456789abcdef01234567", "fileIdx": 2}]}"#)
        case "https://films.example/stream/movie/f1.json":
            return json(#"""
                {"streams": [
                {"name": "Link", "url": "https://cdn.example/f1.mkv", "behaviorHints": {"filename": "f1.mkv", "videoSize": 5000000000,
                "proxyHeaders": {"request": {"Referer": "https://films.example"}}},
                "subtitles": [{"id": "1", "url": "https://cdn.example/f1.srt", "lang": "eng"}]},
                {"name": "Torrent", "infoHash": "0123456789abcdef0123456789abcdef01234567", "fileIdx": 2,
                "sources": ["tracker:udp://tracker.example:80"]},
                {"name": "Site", "externalUrl": "https://site.example/watch"}]}
                """#)
        case "https://api.strem.io/api/logout": return json(#"{"result": {"success": true}}"#)
        default: return .success((404, Data()))
        }
    }

    private func json(_ text: String) -> CoreNetwork.Answer { .success((200, Data(text.utf8))) }

    private let user = #"""
        {"_id": "user", "email": "viewer@example.com", "lastModified": "2025-01-01T00:00:00Z", "dateRegistered": "2025-01-01T00:00:00Z",
        "premium_expire": null, "gdpr_consent": {"tos": true, "privacy": true, "marketing": false, "from": null}}
        """#
    private let manifest = #"""
        {"id": "example.films", "version": "1.2.3", "name": "Films", "types": ["movie", "series"], "resources": ["catalog", "meta", "stream"],
        "addonCatalogs": [{"type": "all", "id": "community"}], "catalogs": [{"type": "movie", "id": "top", "name": "Popular",
        "extra": [{"name": "search"}, {"name": "genre", "options": ["Drama"]}, {"name": "skip"}]},
        {"type": "movie", "id": "soon", "extra": [{"name": "calendarVideosIds", "isRequired": true}]}]}
        """#
}

/// There is one core per process, so these take turns.
@Suite(.serialized) @MainActor struct CoreTests {
    private func withCore(_ test: (Core, FakeWorld) async throws -> Void) async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString)
        let world = FakeWorld()
        let core = Core(folder: folder, network: world.network)
        core.start()
        while core.phase == .starting { try await Task.sleep(for: .milliseconds(5)) }
        #expect(core.phase == .ready)
        await core.settle()
        do { try await test(core, world) } catch {
            await core.stop()
            throw error
        }
        await core.stop()
        try FileManager.default.removeItem(at: folder)
    }

    private func signIn(_ core: Core) async {
        core.send(.signIn(email: "viewer@example.com", password: "right"))
        await core.settle()
    }

    /// Opens the film and starts one of its sources. The core asks for the film's details once more then, and has nothing to
    /// keep a place in until they are here. An add-on answers sooner than a player starts, but not always sooner than a test.
    private func watch(_ name: String, in core: Core) async throws -> Watching {
        await signIn(core)
        core.send(.openTitle(type: "movie", id: "f1", video: nil))
        await core.settle()
        let watching = try #require(try await Watching.start(source(name, in: core), with: core))
        await core.settle()
        return watching
    }

    private func source(_ name: String, in core: Core) throws -> Source {
        try #require(core.sources?.groups.flatMap(\.items).first { $0.name == name })
    }

    @Test func aNewAccountIsMadeAndCanGoWithTrakt() async throws {
        try await withCore { core, world in
            #expect(core.account.traktPage == nil)
            core.send(.signUp(email: "viewer@example.com", password: "new"))
            await core.settle()
            #expect(core.account.state == .signedIn)
            #expect(core.account.traktPage == URL(string: "https://www.strem.io/trakt/auth/user"))
            #expect(!core.account.hasTrakt)

            world.hasTrakt = true
            core.send(.askAboutTrakt)
            await core.settle()
            #expect(core.account.hasTrakt)
            core.send(.leaveTrakt)
            await core.settle()
            #expect(!core.account.hasTrakt)
        }
    }

    @Test func aDownloadComesInAndKeepsItsPlace() async throws {
        try await withCore { core, _ in
            await signIn(core)
            core.send(.openTitle(type: "movie", id: "f1", video: nil))
            await core.settle()
            let source = try source("Link", in: core)
            let found = try await core.resolve(source)
            #expect(core.playback == nil)
            #expect(found.file == "f1.mkv")
            #expect(found.size == 5_000_000_000)
            #expect(found.playback.url == URL(string: "https://cdn.example/f1.mkv"))
            #expect(found.playback.subtitles.count == 1)
            await #expect(throws: (any Error).self) { try await core.run(.resolve(source: "gone")) }

            core.send(.closeTitle)
            await core.settle()
            try await core.run(.playSaved(source: source.id, saved: found.saved))
            #expect(core.playback?.url == found.playback.url)
            core.send(.closePlayer)
        }
    }

    @Test func aSourceThatWasPickedIsTheOneThatIsDownloaded() async throws {
        try await withCore { core, _ in
            await signIn(core)
            core.send(.openTitle(type: "movie", id: "f1", video: nil))
            await core.settle()
            let list = await SourceChooser.listedAway(try #require(core.sources), taste: SourceTaste(aim: .compatibility, keepsLast: false))
            let torrent = try #require(list.all.first { $0.source.kind == .torrent })
            #expect(list.all.first?.source.name == "Link")

            let folder = URL.temporaryDirectory.appending(path: "Downloads-\(UUID().uuidString)", directoryHint: .isDirectory)
            let store = Downloads(folder: folder, defaults: UserDefaults(suiteName: folder.lastPathComponent)!, torrents: NoTorrents(),
                                  room: { _ in 100_000_000_000 })
            let getter = DownloadGetter(store: store), title = TitleRef(type: "movie", id: "f1", name: "Film f1", video: "f1")
            getter.get(title, about: FilmAbout(title: "Film f1"), choice: torrent, with: core)
            #expect(getter.isBusy)
            while getter.isBusy { try await Task.sleep(for: .milliseconds(10)) }
            #expect(getter.problem == nil)
            #expect(store.items.map(\.origin.source) == [torrent.id])
            #expect(store.items.first?.origin.magnet != nil)
            store.removeAll()
            store.flush()
        }
    }

    @Test func aSeasonWaitsForItsTurnAndIsKept() async throws {
        try await withCore { core, _ in
            await signIn(core)
            let folder = URL.temporaryDirectory.appending(path: "Downloads-\(UUID().uuidString)", directoryHint: .isDirectory)
            let file = URL.temporaryDirectory.appending(path: "\(UUID().uuidString).json")
            let store = Downloads(folder: folder, defaults: UserDefaults(suiteName: folder.lastPathComponent)!, torrents: NoTorrents(),
                                  room: { _ in 100_000_000_000 })
            let episodes = [1, 2].map { number in
                (title: TitleRef(type: "series", id: "s2", name: "Series s2", video: "s2:1:\(number)"),
                 about: FilmAbout(title: "Series s2", detail: "S1 E\(number)"))
            }
            // Another title's page is on screen.
            let first = DownloadGetter(store: store, file: file)
            first.isFree = { _ in false }
            first.get(episodes, with: core)
            first.get(episodes, with: core)
            try await Task.sleep(for: .milliseconds(300))
            #expect(first.left(of: "s2") == 2)
            #expect(first.series.map(\.id) == ["s2"])
            #expect(first.current == nil)
            #expect(core.title == nil, "it leaves the core alone")

            // PPlay is opened again, and nothing is in the way.
            let second = DownloadGetter(store: store, file: file)
            #expect(second.left(of: "s2") == 2)
            second.goOn(with: core)
            while second.isBusy { try await Task.sleep(for: .milliseconds(10)) }
            #expect(second.problem == nil)
            #expect(Set(store.items.map(\.title.video)) == ["s2:1:1", "s2:1:2"])
            #expect(!FileManager.default.fileExists(atPath: file.path))

            first.stop("s2")
            #expect(!first.isBusy)
            store.removeAll()
            store.flush()
        }
    }

    @Test func whatNobodyHasIsSaidOnceForASeason() async throws {
        try await withCore { core, _ in
            await signIn(core)
            let folder = URL.temporaryDirectory.appending(path: "Downloads-\(UUID().uuidString)", directoryHint: .isDirectory)
            let store = Downloads(folder: folder, defaults: UserDefaults(suiteName: folder.lastPathComponent)!, torrents: NoTorrents(),
                                  room: { _ in 100_000_000_000 })
            let getter = DownloadGetter(store: store)
            getter.get([1, 2].map { number in
                (title: TitleRef(type: "series", id: "s1", name: "Series s1", video: "s1:1:\(number)"),
                 about: FilmAbout(title: "Series s1", detail: "S1 E\(number)"))
            }, with: core)
            while getter.isBusy { try await Task.sleep(for: .milliseconds(10)) }
            #expect(getter.problem == DownloadGetter.problem(missed: ["S1 E1", "S1 E2"], of: "Series s1"))
            #expect(store.items.isEmpty)
        }
    }

    @Test func whatIsStillOnItsWayTakesRoomToo() async throws {
        try await withCore { core, _ in
            await signIn(core)
            core.send(.openTitle(type: "movie", id: "f1", video: nil))
            await core.settle()
            let folder = URL.temporaryDirectory.appending(path: "Downloads-\(UUID().uuidString)", directoryHint: .isDirectory)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            var other = Download.example
            (other.title, other.state, other.size) = (TitleRef(type: "movie", id: "f9", name: "Film f9"), .waiting, 90_000_000_000)
            try JSONEncoder().encode([other]).write(to: folder.appending(path: "List.json"))
            let store = Downloads(folder: folder, defaults: UserDefaults(suiteName: folder.lastPathComponent)!, torrents: NoTorrents(),
                                  room: { _ in 100_000_000_000 })
            #expect(store.items.count == 1)
            let source = try source("Link", in: core)       // 5 GB, and 5 more stay free
            await #expect(throws: DownloadProblem.noRoom) {
                try await store.add(source, title: TitleRef(type: "movie", id: "f1", name: "Film f1"), about: FilmAbout(title: "Film f1"), with: core)
            }
            #expect(store.items.count == 1)
            store.flush()
        }
    }

    @Test func signingInBringsAddonsAndLibrary() async throws {
        try await withCore { core, world in
            #expect(core.account == Account())
            #expect(!core.addons.isEmpty)       // the standard ones
            await signIn(core)
            #expect(core.account == Account(state: .signedIn, email: "viewer@example.com", traktPage: URL(string: "https://www.strem.io/trakt/auth/user")))
            #expect(core.addons.map(\.name) == ["Films"])
            #expect(core.addons.first?.gives == [.rows, .details, .sources])
            let kept = try #require(core.continueWatching.first)
            #expect(core.seen == ["f2"])
            #expect(kept.name == "Film f2")
            #expect(kept.progress == 0.5)
            #expect(kept.left == 60)
            core.send(.openLibrary(type: "movie", sort: .name))
            await core.settle()
            #expect(core.library.items.map(\.id) == ["f2"])
            #expect(core.library.type == "movie")
            #expect(core.library.sort == .name)
            #expect(core.library.sorts.count == Library.Sort.allCases.count)
            #expect(world.timesForgotten == 0)
            core.send(.signOut)
            await core.settle()
            #expect(core.account.state == .guest)
            #expect(world.timesForgotten == 1)
            #expect(core.continueWatching.isEmpty)
        }
    }

    /// From a poster's menu, which knows no more than the list it is in.
    @Test func aPosterGoesIntoTheLibraryWithoutItsDetails() async throws {
        try await withCore { core, _ in
            await signIn(core)
            #expect(core.saved == ["f2"] && core.watched.isEmpty && core.givesSources)
            let poster = Poster(id: "tt7", type: "movie", name: "Seven", poster: URL(string: "https://films.example/7.jpg"), shape: .poster)
            try await core.run(.markFilms(titles: [Listed(TitleRef(poster))], watched: true))
            await core.settle()
            #expect(core.watched == ["tt7"] && core.saved == ["f2"] && core.seen == ["f2", "tt7"])
            try await core.run(.keepTitle(title: Listed(TitleRef(poster))))
            core.send(.openLibrary(type: nil, sort: .name))
            await core.settle()
            #expect(core.saved == ["f2", "tt7"])
            let kept = try #require(core.library.items.first { $0.id == "tt7" })
            #expect(kept.name == "Seven" && kept.poster == poster.poster && kept.isSeen && !kept.isBegun)
            // What is there and was never begun waits.
            try await core.run(.keepTitle(title: Listed(type: "movie", id: "tt8", name: "Eight", poster: nil, shape: .poster)))
            await core.settle()
            #expect(core.toWatch.first?.id == "tt8" && !core.toWatch.contains { $0.id == "tt7" })
            core.send(.removeFromLibrary(id: "tt8"))
            core.send(.removeFromLibrary(id: "tt7"))
            await core.settle()
            #expect(core.saved == ["f2"])
        }
    }

    /// Undo brings the place in a film back too.
    @Test func whatIsDoneWithTitlesCanBeTakenBack() async throws {
        try await withCore { core, _ in
            await signIn(core)
            let keeping = Keeping(), titles = core.continueWatching.map { Listed(TitleRef($0)) }
            keeping.remove(titles, with: core)
            await core.settle()
            #expect(titles.map(\.id) == ["f2"] && core.saved.isEmpty)
            keeping.undo(with: core)
            await core.settle()
            #expect(core.saved == ["f2"] && core.continueWatching.first?.progress == 0.5)
            // The core would forget the place, so it only hears of it once the note is gone.
            keeping.mark(titles, watched: true, with: core)
            await core.settle()
            #expect(keeping.marking == ["f2"] && core.watched.isEmpty)
            keeping.undo(with: core)
            #expect(keeping.marking.isEmpty && core.continueWatching.first?.progress == 0.5)
            keeping.mark(titles, watched: true, with: core)
            keeping.settle(with: core)
            await core.settle()
            #expect(core.watched == ["f2"] && keeping.note.now == nil)
        }
    }

    /// It isn't announced, so whoever wants it reads it.
    @Test func whatWasWatchedIsReadWhenItIsWanted() async throws {
        try await withCore { core, _ in
            #expect(await core.past()?.titles == [])
            await signIn(core)
            let film = Listed(type: "movie", id: "tt7", name: "Seven", poster: nil, shape: .poster)
            try await core.run(.markFilms(titles: [film], watched: true))
            let past = try #require(await core.past())
            #expect(past.films == 1 && past.series == 0 && past.titles.map(\.id) == ["tt7"])
            #expect(past.titles.first?.title.watched == true)
        }
    }

    @Test func aWrongPasswordIsExplained() async throws {
        try await withCore { core, _ in
            core.send(.signIn(email: "viewer@example.com", password: "wrong"))
            await core.settle()
            #expect(core.account.state == .guest)
            #expect(core.notice(of: .signInFailed) == CoreNotice(kind: .signInFailed, message: "Wrong password", reason: .wrongPassword))
            #expect(core.notice(of: .signInFailed)?.whyNotSignedIn(isOffline: false) == "That password isn’t right.")
        }
    }

    @Test func whatAGuestKeptIsOfferedToTheAccount() async throws {
        try await withCore { core, _ in
            let poster = Poster(id: "tt7", type: "movie", name: "Seven", poster: URL(string: "https://films.example/7.jpg"), shape: .poster)
            try await core.run(.keepTitle(title: Listed(TitleRef(poster))))
            await core.settle()
            await signIn(core)
            #expect(core.account.luggage?.titles == 1 && core.saved == ["f2"])
            core.send(.bringLuggage)
            await core.settle()
            #expect(core.account.luggage == nil && core.saved == ["f2", "tt7"])
        }
    }

    /// A film can lie over the page that would say it.
    @Test func whatMattersWaitsUntilItWasRead() {
        let core = Core(folder: URL.temporaryDirectory.appending(path: UUID().uuidString), network: FakeWorld().network)
        func say(_ kind: CoreNotice.Kind, _ message: String = "") { core.receive(CoreNotice(kind: kind, message: message)) }
        say(.addonsNotSent)
        say(.notStored, "Full")
        say(.progressNotSent)
        say(.libraryNotLoaded)
        say(.signInFailed, "Wrong password")
        #expect(core.notices.map(\.kind) == [.notStored, .addonsNotSent, .signInFailed])
        // The sign-in page only takes its own.
        core.drop(.signInFailed)
        #expect(core.notices.map(\.kind) == [.notStored, .addonsNotSent])
        // The last one of a kind says what holds now.
        say(.other, "One")
        say(.other, "Another")
        #expect(core.notices.map(\.message) == ["Full", "", "Another"])

        core.drop(.notStored)
        say(.notStored, "Still full")
        #expect(core.notice(of: .notStored) == nil, "It was said a moment ago")
        core.now = { Date().addingTimeInterval(2 * 60 * 60) }
        say(.notStored, "Still full")
        #expect(core.notices.first?.message == "Still full")
    }

    /// It goes into a log that people send on.
    @Test func whatCantBeReadIsNamedWithoutWhatStandsThere() {
        struct Row: Decodable { var items: [Item] }
        struct Item: Decodable { var length: Int }
        do {
            _ = try JSONDecoder().decode([Row].self, from: Data(#"[{"items": [{"length": 1}, {"length": "Kestrel Station"}]}]"#.utf8))
            Issue.record("It could be read")
        } catch { #expect(CoreLibrary.place(of: error) == "no Int at 0.items.1.length") }
    }

    @Test func aLongFilmIsFollowedByARefresh() async throws {
        try await withCore { core, world in
            await signIn(core)
            func asked() -> Int { world.requests.filter { $0.url?.lastPathComponent == "addonCollectionGet" }.count }
            core.refresh()
            await core.settle()
            let before = asked()
            core.now = { Date().addingTimeInterval(30) }
            core.returned()
            await core.settle()
            #expect(asked() == before)
            core.now = { Date().addingTimeInterval(2 * 60 * 60) }
            core.returned()
            await core.settle()
            #expect(asked() == before + 1)
        }
    }

    @Test func homeStaysAsItIsUnderAFilm() async throws {
        try await withCore { core, _ in
            let file = URL.temporaryDirectory.appending(path: "\(UUID().uuidString).json"), name = "CoreTests-\(UUID().uuidString)"
            defer {
                try? FileManager.default.removeItem(at: file)
                UserDefaults.standard.removePersistentDomain(forName: name)
            }
            let shelf = HomeShelf(file: file, defaults: try #require(UserDefaults(suiteName: name)))
            shelf.follow(core)
            shelf.isCovered = true
            await signIn(core)
            // It looks a moment after something changed.
            try await Task.sleep(for: .milliseconds(200))
            #expect(core.continueWatching.map(\.id) == ["f2"])
            #expect(shelf.part(nil).kept.isEmpty)
            shelf.isCovered = false
            #expect(shelf.part(nil).kept.map(\.title.id) == ["f2"])
        }
    }

    @Test func whatStaysTheSameIsNotDrawnAgain() async throws {
        try await withCore { core, world in
            await signIn(core)
            let changed = OSAllocatedUnfairLock(initialState: false)
            withObservationTracking {
                _ = (core.account, core.addons, core.library, core.continueWatching, core.board, core.playback)
            } onChange: { changed.withLock { $0 = true } }
            let before = world.requests.count
            core.refresh()
            await core.settle()
            #expect(world.requests.count > before)
            #expect(!changed.withLock { $0 })
        }
    }

    @Test func rowsLoadWhenTheyAreShown() async throws {
        try await withCore { core, _ in
            await signIn(core)
            core.send(.openBoard)
            await core.settle()
            #expect(core.board.map(\.state) == [.waiting])
            core.send(.showRows(from: 0, to: 0))
            await core.settle()
            let row = try #require(core.board.first)
            #expect(row.id == "example.films/movie/top")
            #expect(row.items.map(\.name) == ["Film f1"])
            #expect(row.items.first?.poster == URL(string: "https://films.example/f1.jpg"))
            #expect(row.items.first?.genres == ["Drama"])
        }
    }

    @Test func titlesAreDescribedWithoutOpeningThem() async throws {
        try await withCore { core, _ in
            await signIn(core)
            core.send(.describe(titles: [
                Described(type: "series", id: "s1", video: "s1:1:1"),
                Described(type: "movie", id: "f1"),
                Described(type: "movie", id: "gone"),
            ]))
            await core.settle()
            try #require(core.about.map(\.id) == ["s1", "f1", "gone"])
            #expect(core.about.map(\.state) == [.ready, .ready, .failed])
            #expect(core.title == nil)
            let series = try #require(core.about.first)
            #expect(series.seasons == 1)
            #expect(series.video == About.Video(id: "s1:1:1", title: "Pilot", season: 1, episode: 1,
                                                thumbnail: URL(string: "https://films.example/s1-1.jpg")))
            #expect(core.about[1].background == URL(string: "https://films.example/f1-wide.jpg"))
            #expect(core.about[1].video == nil)

            try await core.run(.addToLibrary(id: "f1"))
            await core.settle()
            #expect(core.about.map(\.inLibrary) == [false, true, false])
            await #expect(throws: Core.Refused.self) { try await core.run(.addToLibrary(id: "gone")) }
            await #expect(throws: Core.Refused.self) { try await core.run(.addToLibrary(id: nil)) }
        }
    }

    @Test func titlesAreFound() async throws {
        try await withCore { core, _ in
            await signIn(core)
            core.send(.search(text: "film"))
            await core.settle()
            let search = try #require(core.search)
            #expect(search.text == "film")
            #expect(search.state == .ready)
            #expect(search.rows.map(\.id) == ["example.films/movie/top"])
            #expect(search.rows.first?.items.map(\.id) == ["f1"])
            core.send(.closeSearch)

            core.send(.openDiscover(choice: nil))
            await core.settle()
            #expect(core.search == nil)
            let discover = try #require(core.discover)
            #expect(discover.types.map(\.name) == ["movie"])
            #expect(discover.catalogues.map(\.addon) == ["Films"])
            #expect(discover.items.map(\.id) == ["f1"])
            #expect(discover.hasMore)
            let genres = try #require(discover.filters.first)
            #expect(genres.options.map(\.name) == ["", "Drama"])
            core.send(.openDiscover(choice: genres.options[1].id))
            await core.settle()
            #expect(core.discover?.filters.first?.options.map(\.selected) == [false, true])
            core.send(.closeDiscover)

            core.send(.openCalendar(year: 2020, month: 1))
            await core.settle()
            #expect(core.discover == nil)
            let month = try #require(core.calendar)
            #expect(month.year == 2020)
            #expect(month.month == 1)
            let episode = try #require(month.episodes.first)
            #expect(episode.title == "f2")
            #expect(episode.episodeName == "Pilot")
            #expect(episode.released == Date(timeIntervalSince1970: 1_577_836_800))
            core.send(.closeCalendar)
            await core.settle()
            #expect(core.calendar == nil)
        }
    }

    @Test func aSeriesHasDatedEpisodes() async throws {
        try await withCore { core, _ in
            await signIn(core)
            core.send(.openTitle(type: "series", id: "s1", video: nil))
            await core.settle()
            let episode = try #require(core.title?.details?.videos.first)
            #expect(episode.number == "S1 E1")
            #expect(episode.released == Date(timeIntervalSince1970: 1_577_836_800))
            core.send(.setWatched(watched: true, video: episode.id, season: nil))
            await core.settle()
            #expect(core.title?.details?.videos.first?.watched == true)
        }
    }

    private func isAsking(_ showing: Showing) -> Bool { if case .asking = showing.step { true } else { false } }

    /// A film that was asked for before the account's add-ons are here.
    private func early(_ core: Core, _ stage: Stage) async throws -> Showing {
        stage.play(TitleRef(type: "movie", id: "f1", name: "Film f1", video: "f1"), with: core)
        await core.settle()
        return try #require(stage.showing)
    }

    @Test func aFilmWaitsForTheAddonsOfAnAccountThatSignsIn() async throws {
        try await withCore { core, _ in
            let stage = Stage()
            defer { stage.close() }
            let showing = try await early(core, stage)
            core.account.state = .signingIn
            showing.look()
            try await Task.sleep(for: .milliseconds(200))
            #expect(isAsking(showing))

            await signIn(core)
            #expect(core.account.state == .signedIn)
            showing.look()
            while isAsking(showing) { try await Task.sleep(for: .milliseconds(10)) }
            guard case .playing(let play) = showing.step else { return #expect(Bool(false), "It didn't start") }
            #expect(play.item.url == URL(string: "https://cdn.example/f1.mkv"))
        }
    }

    @Test func aGuestWithoutAddonsHearsThatThereIsNoSource() async throws {
        try await withCore { core, _ in
            let stage = Stage()
            defer { stage.close() }
            let showing = try await early(core, stage)
            showing.look()
            while isAsking(showing) { try await Task.sleep(for: .milliseconds(10)) }
            guard case .nothing(tried: 0) = showing.step else { return #expect(Bool(false), "It found something") }
        }
    }

    private func played(_ showing: Showing) async throws -> Showing.Play {
        for _ in 0..<500 {
            if case .playing(let play) = showing.step { return play }
            showing.look()
            try await Task.sleep(for: .milliseconds(10))
        }
        throw Core.Refused(errorDescription: "It didn't start")
    }

    /// While the viewer reads about a film, it is opened, and Play goes on with that.
    @Test func whatPlayWouldStartIsOpenAlready() async throws {
        try await withCore { core, _ in
            await signIn(core)
            var made: [StandIn] = [], isAllowed = true
            let ahead = FilmAhead(open: { item, wishes in
                PlayerModel(item: item, mpv: { made.append(StandIn()); return made[made.count - 1] }, wishes: wishes)
            }, isAllowed: { isAllowed })
            let stage = Stage(ahead: ahead), film = TitleRef(type: "movie", id: "f1", name: "Film f1", video: "f1")
            defer { stage.close() }
            @MainActor func opened() async throws { for _ in 0..<500 where ahead.ready == nil { try await Task.sleep(for: .milliseconds(10)) } }

            ahead.prepare(film, after: .zero, with: core)
            ahead.prepare(film, after: .zero, with: core)
            try await opened()
            let model = try #require(ahead.ready?.model)
            #expect(made.count == 1 && made[0].waits && made[0].link == URL(string: "https://cdn.example/f1.mkv"))
            stage.play(film, with: core)
            #expect(ahead.ready == nil)
            let play = try await played(try #require(stage.showing))
            #expect(play.model === model && !made[0].closed)
            #expect(stage.showing?.about.source != nil)
            model.close()
            stage.close()

            // Another title takes its place, and so does nothing at all.
            ahead.prepare(film, after: .zero, with: core)
            try await opened()
            #expect(made.count == 2)
            stage.play(TitleRef(type: "movie", id: "f2", name: "Film f2", video: "f2"), with: core)
            #expect(ahead.ready == nil && made[1].closed)
            stage.close()

            // Not where data or power are scarce, and not for a series without knowing its episode.
            isAllowed = false
            ahead.prepare(film, after: .zero, with: core)
            isAllowed = true
            ahead.prepare(TitleRef(type: "series", id: "s1", name: "Series s1"), after: .zero, with: core)
            try await Task.sleep(for: .milliseconds(300))
            #expect(ahead.ready == nil && made.count == 2)

            // The page that goes away can say so after the next one asked, and then it is no longer its.
            let home = UUID(), page = UUID()
            ahead.prepare(film, after: .zero, for: page, with: core)
            ahead.prepare(film, after: .zero, for: home, with: core)
            ahead.close(for: page)
            try await opened()
            #expect(ahead.ready != nil && made.count == 3)
            #if os(iOS)
            // Whoever comes back finds it opened again.
            NotificationCenter.default.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
            #expect(ahead.ready == nil && made[2].closed)
            NotificationCenter.default.post(name: UIApplication.didBecomeActiveNotification, object: nil)
            try await opened()
            #expect(ahead.ready != nil && made.count == 4)
            #endif
            ahead.close(for: home)
            #expect(ahead.ready == nil)
        }
    }

    @Test func theNextEpisodeIsReadyBeforeThisOneEnds() async throws {
        try await withCore { core, _ in
            await signIn(core)
            let stage = Stage()
            defer { stage.close() }
            stage.play(TitleRef(type: "series", id: "s2", name: "Series s2", video: "s2:1:1"), with: core)
            await core.settle()
            let showing = try #require(stage.showing), first = try await played(showing)
            #expect(first.item.magnet?.file == 1)
            #expect(first.number == nil)        // only this add-on knows the title
            showing.getToKnow()
            let next = try #require(showing.next)
            #expect(next.id == "s2:1:2")

            first.onReport?(.moved(to: 1400, of: 1500))
            showing.prepareNext()
            for _ in 0..<500 where showing.coming == nil { try await Task.sleep(for: .milliseconds(10)) }
            #expect(showing.coming?.video == "s2:1:2")
            #expect(showing.coming?.source?.resolved.playback.torrent?.file == 2)

            showing.keeps(PlayerItem.Subtitle(url: URL(filePath: "/tmp/a.srt"), title: "a", language: ""))
            showing.manner = Manner(speed: 1.5, repeats: true, loop: .between(10, 20))
            showing.goOn(to: next, byItself: true)
            // How someone watches goes along, and what was only for this episode stays behind.
            #expect(showing.added.isEmpty && showing.manner == Manner(speed: 1.5))
            #expect(showing.coming == nil)
            #expect(showing.about.detail == "S1 E2, Night Shift")
            var second = first
            for _ in 0..<500 where second.id == first.id {
                try await Task.sleep(for: .milliseconds(10))
                if case .playing(let play) = showing.step { second = play }
            }
            #expect(second.item.magnet?.file == 2)
            #expect(showing.alone == 1)
            #expect(showing.next == nil)
            await core.settle()
            // It jumped to the end, and nobody has watched it by that.
            #expect(core.title?.details?.videos.first?.watched == false)
        }
    }

    /// Someone closes the player while one episode fades into the next.
    @Test func nothingStartsOnceThePlayerHasClosed() async throws {
        try await withCore { core, _ in
            await signIn(core)
            let stage = Stage()
            stage.play(TitleRef(type: "series", id: "s2", name: "Series s2", video: "s2:1:1"), with: core)
            await core.settle()
            let showing = try #require(stage.showing)
            _ = try await played(showing)
            showing.getToKnow()
            let next = try #require(showing.next)
            stage.close()
            await core.settle()
            showing.goOn(to: next, byItself: true)
            await core.settle()
            #expect(showing.title?.video == "s2:1:1" && showing.alone == 0 && core.playback == nil)
        }
    }

    /// The next thing that plays after this one.
    private func played(_ showing: Showing, after last: Showing.Play) async throws -> Showing.Play {
        for _ in 0..<500 {
            if case .playing(let play) = showing.step, play.id != last.id { return play }
            showing.look()
            try await Task.sleep(for: .milliseconds(10))
        }
        throw CancellationError()
    }

    /// By then the core is at the next episode.
    @Test func aSourceIsLeftNearTheEndOfAnEpisode() async throws {
        try await withCore { core, _ in
            await signIn(core)
            let stage = Stage()
            defer { stage.close() }
            stage.play(TitleRef(type: "series", id: "s2", name: "Series s2", video: "s2:1:1"), with: core)
            await core.settle()
            let showing = try #require(stage.showing), first = try await played(showing)
            showing.getToKnow()
            first.onReport?(.moved(to: 1400, of: 1500))
            showing.prepareNext()
            for _ in 0..<500 where showing.coming == nil { try await Task.sleep(for: .milliseconds(10)) }
            #expect(core.sources?.video == "s2:1:2")

            showing.playAnother()
            for _ in 0..<500 where isAsking(showing) {
                showing.look()
                try await Task.sleep(for: .milliseconds(10))
            }
            // It had only this one.
            guard case .nothing(tried: 1) = showing.step else { return #expect(Bool(false), "It asks for good") }
            #expect(core.sources?.video == "s2:1:1")
            #expect(showing.coming?.video == "s2:1:2", "What was ready still is")
        }
    }

    @Test func anotherSourceGoesOnExactlyWhereThisOneWas() async throws {
        try await withCore { core, _ in
            await signIn(core)
            let film = TitleRef(type: "movie", id: "f1", name: "Film f1", video: "f1")
            // Near the end the core would start from the beginning again, and elsewhere a little earlier.
            for place in [4968.0, 2160] {
                let stage = Stage()
                stage.play(film, with: core)
                let showing = try #require(stage.showing), first = try await played(showing)
                first.onReport?(.moved(to: place, of: 5400))
                await core.settle()
                showing.playAnother()
                let second = try await played(showing, after: first)
                #expect(second.item.start == place && second.item.url != first.item.url)
                stage.close()
                await core.settle()
            }
        }
    }

    @Test func pickingASourceKeepsWhatWasSetForTheEvening() async throws {
        try await withCore { core, _ in
            await signIn(core)
            let film = TitleRef(type: "movie", id: "f1", name: "Film f1", video: "f1"), stage = Stage()
            defer { stage.close(); KeptSources.set("f1", false) }
            stage.play(film, with: core)
            let showing = try #require(stage.showing), first = try await played(showing)
            showing.sleep.set(.minutes(30))
            showing.staysHere = true
            showing.setQueue([])
            showing.alone = 2
            let file = PlayerItem.Subtitle(url: URL(filePath: "/tmp/a.srt"), title: "a", language: "")
            showing.keeps(file)
            showing.keeps(file)
            first.onReport?(.moved(to: 600, of: 5400))
            let sources = try #require(core.sources), other = try #require(await SourceChooser.rankedAway(sources, taste: .saved(for: film)).last)
            stage.play(other, of: film, about: showing.about, isPicked: true, with: core)
            #expect(stage.showing === showing)
            let second = try await played(showing, after: first)
            #expect(second.item.magnet != nil && second.item.start == 600)
            #expect(showing.sleep.choice == .minutes(30) && showing.staysHere && showing.queue == [] && showing.alone == 2)
            #expect(showing.offers == [file], "The viewer's own subtitles are for every source of this film")

            stage.play(TitleRef(type: "movie", id: "f3", name: "Film f3", video: "f3"), with: core)
            #expect(stage.showing !== showing && stage.showing?.sleep.choice == nil && stage.showing?.staysHere == false)
        }
    }

    @Test func whatNobodyHasLetsTheNextOneInTheQueueGoFirst() async throws {
        let name = "FilmQueue-\(UUID())", defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        try await withCore { core, _ in
            await signIn(core)
            let queue = FilmQueue(defaults: defaults), stage = Stage(waiting: queue)
            defer { stage.close() }
            queue.add(TitleRef(type: "movie", id: "f4", name: "Film f4", video: "f4"))
            stage.play(TitleRef(type: "movie", id: "f1", name: "Film f1", video: "f1"), with: core)
            let showing = try #require(stage.showing)
            _ = try await played(showing)
            showing.getToKnow()
            for _ in 0..<500 where showing.next == nil { showing.learn(); try await Task.sleep(for: .milliseconds(10)) }
            #expect(showing.next?.id == "f4" && !showing.lacksNext)
            showing.prepareNext()
            for _ in 0..<500 where !showing.lacksNext { try await Task.sleep(for: .milliseconds(10)) }
            // Alone it waits for the viewer, instead of ending in an error.
            #expect(showing.lacksNext && !showing.nextWishes.playsNext && showing.coming == nil)
            queue.add(TitleRef(type: "movie", id: "f3", name: "Film f3", video: "f3"))
            showing.findNext()
            #expect(showing.next?.id == "f3" && !showing.lacksNext && queue.holds("f4"))
            showing.setQueue(nil)
            #expect(showing.next?.id == "f4", "It may be there by now")
        }
    }

    @Test func theQueueGoesOnAfterAFilmAndAfterTheLastEpisode() async throws {
        let name = "FilmQueue-\(UUID())", defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        try await withCore { core, _ in
            await signIn(core)
            let queue = FilmQueue(defaults: defaults), stage = Stage(waiting: queue)
            defer { stage.close() }
            // As a list has it, without knowing which video it is.
            queue.add(TitleRef(type: "movie", id: "f3", name: "Film f3"))
            queue.add(TitleRef(type: "movie", id: "f1", name: "Film f1", video: "f1"))
            stage.play(TitleRef(type: "series", id: "s2", name: "Series s2", video: "s2:1:1"), with: core)
            await core.settle()
            let showing = try #require(stage.showing), first = try await played(showing)
            showing.getToKnow()
            // Its own episodes come first.
            #expect(showing.next?.id == "s2:1:2" && !showing.goesToFilm && showing.nextName == "Next episode")
            showing.goOn(to: try #require(showing.next), byItself: true)
            let second = try await played(showing, after: first)
            showing.getToKnow()
            showing.findNext()
            #expect(showing.next?.id == "f3" && showing.goesToFilm && showing.nextName == "Next film")
            #expect(showing.upcoming.isEmpty)

            showing.prepareNext()
            for _ in 0..<500 where showing.coming == nil { try await Task.sleep(for: .milliseconds(10)) }
            #expect(showing.coming?.source?.resolved.playback.torrent?.file == 3)
            #expect(queue.films.map(\.id) == ["f3", "f1"])
            showing.goOn(to: try #require(showing.next), byItself: true)
            let third = try await played(showing, after: second)
            #expect(third.item.magnet?.file == 3)
            #expect(showing.title?.id == "f3" && showing.title?.video == "f3" && showing.details?.name == "Film f3")
            #expect(showing.about.title == "Film f3" && showing.about.detail == nil && showing.about.art == URL(string: "https://films.example/f3-wide.jpg"))
            #expect(showing.alone == 2)
            // It left the queue, and the next one has moved up.
            #expect(queue.films.map(\.id) == ["f1"])
            showing.findNext()
            #expect(showing.next?.id == "f1")

            showing.goOn(to: try #require(showing.next))
            _ = try await played(showing, after: third)
            #expect(showing.title?.id == "f1" && showing.alone == 0)
            showing.findNext()
            #expect(queue.films.isEmpty && showing.next == nil)
        }
    }

    @Test func aFilmWithoutASourceStaysInTheQueue() async throws {
        let name = "FilmQueue-\(UUID())", defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        try await withCore { core, _ in
            await signIn(core)
            let queue = FilmQueue(defaults: defaults), stage = Stage(waiting: queue), lost = TitleRef(type: "movie", id: "f9", name: "Film f9", video: "f9")
            defer { stage.close() }
            queue.add(lost)
            stage.play(lost, with: core)
            await core.settle()
            let showing = try #require(stage.showing)
            for _ in 0..<500 where isAsking(showing) {
                showing.look()
                try await Task.sleep(for: .milliseconds(10))
            }
            guard case .nothing = showing.step else { return #expect(Bool(false), "It found something") }
            #expect(queue.holds("f9"))
        }
    }

    @Test func aSourcePlaysAndItsPlaceReachesTheAccount() async throws {
        try await withCore { core, world in
            await signIn(core)
            core.send(.openTitle(type: "movie", id: "f1", video: nil))
            await core.settle()
            #expect(core.title?.details?.rating == "8.1")
            #expect(core.title?.details?.left == nil)
            #expect(core.title?.details?.trailer == URL(string: "https://www.youtube.com/watch?v=trailer1"))
            let link = try source("Link", in: core)
            #expect(link.file == "f1.mkv")
            #expect(link.size == 5_000_000_000)
            let watching = try #require(try await Watching.start(link, with: core))
            await core.settle()
            #expect(watching.item.url == URL(string: "https://cdn.example/f1.mkv"))
            #expect(watching.item.title == "Film f1")
            #expect(watching.item.headers == ["Referer": "https://films.example"])
            #expect(watching.item.subtitles.map(\.language) == ["eng"])
            watching.report(.moved(to: 0, of: 5400))
            watching.report(.moved(to: 1800, of: 5400))
            watching.report(.paused(true))
            await core.settle()
            #expect(world.place(in: "f1") == 1_800_000)
            watching.report(.paused(false))
            watching.report(.moved(to: 1801, of: 5400))
            watching.close()
            await core.settle()
            #expect(world.place(in: "f1") == 1_801_000)
            #expect(core.playback == nil)
            #expect(core.continueWatching.map(\.id) == ["f1", "f2"])

            let again = try #require(try await Watching.start(link, with: core))
            #expect(again.item.start == 1801 - Double(PlaybackSettings.goesBack))
            again.close()
        }
    }

    @Test func aTorrentGoesToThePlayerByItsHash() async throws {
        try await withCore { core, _ in
            let watching = try await watch("Torrent", in: core)
            let magnet = try #require(watching.item.magnet)
            #expect(magnet.hash == "0123456789abcdef0123456789abcdef01234567")
            #expect(magnet.file == 2)
            #expect(magnet.trackers == ["udp://tracker.example:80"])
            #expect(watching.item.keepsTitle)
            let site = try source("Site", in: core)
            #expect(site.kind == .page)
            #expect(site.page == URL(string: "https://site.example/watch"))
            await #expect(throws: Core.Refused.self) { _ = try await Watching.start(site, with: core) }
        }
    }

    @Test func anotherVideoOfATorrentDoesNotCount() async throws {
        try await withCore { core, world in
            let watching = try await watch("Torrent", in: core)
            func video(_ index: Int) -> TorrentFile { TorrentFile(index: index, name: "\(index).mkv", path: "\(index).mkv", length: 1) }
            // Not the number that the add-on gave, but what the player found.
            watching.plays(video(4))
            watching.report(.moved(to: 600, of: 5400))
            watching.plays(video(3))
            watching.report(.moved(to: 100, of: 5400))
            await core.settle()
            #expect(core.playback == nil)
            #expect(world.place(in: "f1") == 600_000)
            watching.plays(video(4))
            watching.report(.moved(to: 604, of: 5400))
            await core.settle()
            #expect(core.playback != nil)
            // Players tell their place several times a second.
            watching.report(.moved(to: 605, of: 5400))
            watching.close()
            await core.settle()
            #expect(world.place(in: "f1") == 605_000)
        }
    }

    @Test func aFilmCanBePlayedAgainAfterItsEnd() async throws {
        try await withCore { core, world in
            let watching = try await watch("Link", in: core)
            watching.report(.moved(to: 0, of: 5400))
            // The core takes nothing for finished that hasn't played at all.
            watching.report(.moved(to: 1, of: 5400))
            watching.report(.moved(to: 5399, of: 5400))
            watching.report(.ended)
            await core.settle()
            #expect(core.playback == nil)
            #expect(world.place(in: "f1") == 0)
            watching.report(.moved(to: 10, of: 5400))
            watching.report(.paused(true))
            await core.settle()
            #expect(core.playback != nil)
            #expect(world.place(in: "f1") == 10_000)
            watching.close()
        }
    }

    /// On the Mac the film can be in the small window while another title is open.
    @Test func aSourceThatIsGoneLeavesTheFilmGoing() async throws {
        try await withCore { core, world in
            let watching = try await watch("Link", in: core)
            watching.report(.moved(to: 0, of: 5400))
            watching.report(.moved(to: 1, of: 5400))
            core.send(.closeTitle)
            let gone = Source(id: "gone", kind: .link)
            await #expect(throws: Core.Refused.self) { _ = try await Watching.start(gone, with: core) }
            watching.report(.moved(to: 1200, of: 5400))
            watching.report(.moved(to: 1201, of: 5400))
            watching.close()
            await core.settle()
            #expect(world.place(in: "f1") == 1_201_000)
        }
    }

    @Test func leavingDuringTheCreditsFinishesTheFilm() async throws {
        try await withCore { core, world in
            let watching = try await watch("Link", in: core)
            #expect(Watching.current === watching)
            watching.report(.moved(to: 3000, of: 5400))
            watching.report(.moved(to: 3001, of: 5400))
            watching.report(.paused(true))
            watching.left()
            await core.settle()
            #expect(core.playback != nil)
            watching.report(.moved(to: 5000, of: 5400))
            watching.left()
            watching.report(.moved(to: 5000, of: 5400))
            await core.settle()
            #expect(core.playback == nil)
            #expect(world.place(in: "f1") == 0)
            // Back in the app, the rest of the credits play.
            watching.report(.paused(false))
            watching.report(.moved(to: 5001, of: 5400))
            await core.settle()
            #expect(core.playback != nil)
            watching.close()
        }
    }

    @Test func onlyOneSourceStartsAtATime() async throws {
        try await withCore { core, _ in
            try await watch("Link", in: core).close()
            let link = try source("Link", in: core)
            let taps = (1...2).map { _ in Task { try await Watching.start(link, with: core) } }
            var started: [Watching] = []
            for tap in taps { if let watching = try await tap.value { started.append(watching) } }
            #expect(started.count == 1)
            started.first?.close()
        }
    }

    @Test func anAddonIsFoundBeforeItIsAdded() async throws {
        try await withCore { core, _ in
            core.send(.findAddon(url: "films.example"))
            await core.settle()
            let found = try #require(core.addonFound)
            #expect(found.state == .ready)
            #expect(found.addon?.name == "Films")
            #expect(!found.installed)
            core.send(.installAddon)
            await core.settle()
            #expect(core.addonFound?.installed == true)
            #expect(core.addons.last?.name == "Films")
            await #expect(throws: Core.Refused.self) { try await core.run(.findAddon(url: "hello")) }
        }
    }

    @Test func addonsComeFromAList() async throws {
        try await withCore { core, _ in
            core.send(.signIn(email: "viewer@example.com", password: "right"))
            await core.settle()
            try await core.run(.openShop(list: nil))
            await core.settle()
            let shop = try #require(core.shop)
            #expect(shop.state == .ready && shop.items.map(\.addon.name) == ["Films", "Others"])
            #expect(shop.items.map(\.installed) == [true, false])
            #expect(shop.lists.map(\.name) == ["community"] && shop.lists.allSatisfy(\.selected))
            try await core.run(.openShop(list: shop.lists.first(where: \.selected)?.id))
            await #expect(throws: Core.Refused.self) { try await core.run(.openShop(list: "gone")) }
            core.send(.closeShop)
            await core.settle()
            #expect(core.shop == nil)
        }
    }

    @Test func aCodeShowsWhereToApproveIt() async throws {
        try await withCore { core, _ in
            core.send(.requestCode)
            await core.settle()
            #expect(core.signInCode == SignInCode(state: .ready, code: "ABCD", link: URL(string: "https://link.example/?code=ABCD")))
            core.send(.cancelCode)
            await core.settle()
            #expect(core.signInCode == nil)
        }
    }

    @Test func requestsCarryWhatTheServiceNeeds() async throws {
        try await withCore { core, world in
            await signIn(core)
            let login = try #require(world.requests.first { $0.url?.lastPathComponent == "login" })
            #expect(login.httpMethod == "POST")
            #expect(login.value(forHTTPHeaderField: "Content-Type") == "application/json")
            core.send(.openBoard)
            core.send(.showRows(from: 0, to: 0))
            await core.settle()
            // iOS refuses to send a GET that has a body.
            let catalog = try #require(world.requests.first { $0.url?.host() == "films.example" })
            #expect(catalog.httpMethod == "GET")
            #expect(catalog.httpBody == nil)
        }
    }

    @Test func theAccountIsStillThereAfterARestart() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString)
        let world = FakeWorld()
        for launch in 1...2 {
            let core = Core(folder: folder, network: world.network)
            core.start()
            while core.phase == .starting { try await Task.sleep(for: .milliseconds(5)) }
            if launch == 1 { await signIn(core) }
            #expect(core.account.state == .signedIn)
            #expect(core.continueWatching.map(\.id) == ["f2"])
            await core.stop()
        }
        #expect(try folder.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup == true)
        try FileManager.default.removeItem(at: folder)
    }

    /// Every file of a core that somebody signed in to, put together.
    private func kept(key: @escaping @Sendable () throws -> Data?) async throws -> Data {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let core = Core(folder: folder, network: FakeWorld().network, key: key)
        core.start()
        while core.phase == .starting { try await Task.sleep(for: .milliseconds(5)) }
        await signIn(core)
        #expect(core.account.state == .signedIn)
        await core.stop()
        let files = try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
        return try files.reduce(Data()) { try $0 + Data(contentsOf: $1) }
    }

    @Test func theFilesSayNothingWithoutTheirKey() async throws {
        let secrets = [#""auth":{"key":"key""#, "films.example", "Film f2"].map { Data($0.utf8) }
        let open = try await kept { nil }, sealed = try await kept { Data(repeating: 1, count: 32) }
        #expect(secrets.allSatisfy { open.range(of: $0) != nil })
        #expect(secrets.allSatisfy { sealed.range(of: $0) == nil })
        #if os(iOS)
        let own = try await kept(key: CoreKey.current)
        #expect(secrets.allSatisfy { own.range(of: $0) == nil })
        #endif
    }

    /// Such as before the first unlock after a restart. Nothing may be taken for damaged then.
    @Test func withoutAnAnswerFromTheKeychainItWaits() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let isLocked = OSAllocatedUnfairLock(initialState: false), key = Data(repeating: 1, count: 32)
        func core() -> Core {
            Core(folder: folder, network: FakeWorld().network) {
                if isLocked.withLock({ $0 }) { throw Keychain.Problem(status: errSecInteractionNotAllowed) }
                return key
            }
        }
        func start(_ core: Core) async throws {
            core.start()
            while core.phase == .starting { try await Task.sleep(for: .milliseconds(5)) }
        }
        let first = core()
        try await start(first)
        await signIn(first)
        await first.stop()

        isLocked.withLock { $0 = true }
        let second = core()
        try await start(second)
        #expect(second.phase != .ready)
        isLocked.withLock { $0 = false }
        try await start(second)
        #expect(second.phase == .ready)
        #expect(second.account.state == .signedIn)
        await second.stop()
    }

    #if os(iOS)
    @Test func theKeyIsMadeOnceAndStays() throws {
        let keychain = Keychain(service: "tests", account: UUID().uuidString)
        defer { try? keychain.remove() }
        let key = try #require(try CoreKey.current(in: keychain))
        #expect(key.count == 32)
        #expect(try CoreKey.current(in: keychain) == key)
        try keychain.remove()
        #expect(try CoreKey.current(in: keychain) != key)
    }
    #endif

    @Test func aBadPictureAddressLosesOnlyThePicture() throws {
        struct Shown: Decodable { var picture: URL?; var name: String }
        for text in [#"{"picture": "", "name": "A"}"#, #"{"picture": null, "name": "A"}"#, #"{"name": "A"}"#] {
            let shown = try JSONDecoder().decode(Shown.self, from: Data(text.utf8))
            #expect(shown.picture == nil)
            #expect(shown.name == "A")
        }
    }
}
