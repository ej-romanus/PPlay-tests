import Foundation
import os
import Testing
@testable import PPlay

/// What PPlay keeps itself has the viewer's keys in it, in the links of sources. On an iPhone or iPad nobody can read those from the files,
/// and nothing that is kept may get lost over it.
@Suite(.serialized) @MainActor struct SealTests {
    private let folder = URL.temporaryDirectory.appending(path: "Sealed-\(UUID().uuidString)", directoryHint: .isDirectory)
    private let store = UserDefaults(suiteName: "SealTests-\(UUID().uuidString)")!
    private let mine: @Sendable () throws -> Seal = { Seal(Data(repeating: 1, count: 32)) }
    private let other: @Sendable () throws -> Seal = { Seal(Data(repeating: 2, count: 32)) }
    private let none: @Sendable () throws -> Seal = { Seal(nil) }
    private static let secrets = ["MYKEY", "cdn.example", "addon.example", "subs.example", "art.example"]

    private func download(_ name: String, _ state: Download.State) throws -> Download {
        let art = URL(string: "https://art.example/MYKEY/\(name).jpg")
        var item = Download(id: UUID(), title: TitleRef(type: "movie", id: name, name: "Film \(name)", poster: art, background: art),
                            about: FilmAbout(title: "Film \(name)", detail: "2020", art: art, poster: art, logo: art), state: state, bytes: 7, size: 9,
                            origin: .init(source: "https://cdn.example/MYKEY", saved: #"{"base":"https://addon.example/MYKEY/manifest.json"}"#,
                                          url: URL(string: "https://cdn.example/MYKEY/\(name).mkv"), headers: ["Authorization": "MYKEY"],
                                          asksSubtitles: [URL(string: "https://subs.example/MYKEY")!],
                                          offered: [.init(url: URL(string: "https://subs.example/MYKEY.srt")!, title: "English", language: "eng")], isPicked: true, addon: "Cloud"))
        item.place = 12.345678901234567
        guard state == .done else { return item }
        item.file = "\(item.id.uuidString).mkv"
        item.subtitles = [.init(file: "\(item.id.uuidString).srt", title: "English", language: "eng")]
        try Data("a film".utf8).write(to: folder.appending(path: item.file!))
        return item
    }

    private func downloads(_ seal: @escaping @Sendable () throws -> Seal) -> Downloads {
        Downloads(folder: folder, defaults: store, torrents: NoTorrents(), room: { _ in 100_000_000_000 }, seal: seal)
    }

    /// Every file but the films, put together.
    private func files() throws -> String {
        try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil).filter { ["json", "resume"].contains($0.pathExtension) }
            .map { String(decoding: try Data(contentsOf: $0), as: UTF8.self).replacing("\\/", with: "/") }.joined()
    }

    private func two() throws -> [Download] {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return [try download("a", .done), try download("b", .paused)]
    }

    @Test func aSealOnlyOpensWithItsKeyUnderItsName() throws {
        let seal = try mine(), words = Data("the link".utf8), closed = try seal.close(words, as: "a")
        #expect(Seal.isSealed(closed) && closed.range(of: words) == nil)
        #expect(try closed != seal.close(words, as: "a"), "nobody sees that two are the same")
        #expect(seal.open(closed, as: "a") == words)
        #expect(seal.open(closed, as: "b") == nil)
        #expect(try other().open(closed, as: "a") == nil && none().open(closed, as: "a") == nil)
        for length in [7, 10, closed.count - 1] { #expect(seal.open(closed.prefix(length), as: "a") == nil) }
        #expect(seal.open(words, as: "a") == words, "from before it was sealed")
        #expect(try none().close(words, as: "a") == words)
    }

    @Test func theListShowsNoLinksAndComesBackWhole() throws {
        let items = try two(), list = DownloadFolder(folder, seal: mine)
        list.save(items)
        list.flush()
        let text = try files()
        for secret in Self.secrets { #expect(!text.contains(secret), "\(secret)") }
        #expect(downloads(mine).items == items)
    }

    /// EJ's list, as every version before this one wrote it.
    @Test func whatLayOpenIsSealedAtTheNextStart() throws {
        let items = try two(), resume = folder.appending(path: "\(items[1].id.uuidString).resume")
        try JSONEncoder().encode(items).write(to: folder.appending(path: "List.json"))
        try Data("https://cdn.example/MYKEY".utf8).write(to: resume)
        try Data("https://cdn.example/MYKEY".utf8).write(to: folder.appending(path: "List-unread.json"))
        let first = downloads(mine)
        #expect(first.items == items)
        first.flush()
        let text = try files()
        for secret in Self.secrets { #expect(!text.contains(secret), "\(secret)") }
        #expect(downloads(mine).items == items)
        let kept = DownloadFolder(folder, seal: mine)
        #expect(kept.takeResume(items[1].id) == Data("https://cdn.example/MYKEY".utf8))
        #expect(kept.takeResume(items[1].id) == nil, "good for one try only")
    }

    @Test func aLostKeyCostsNoFilm() throws {
        let items = try two(), list = DownloadFolder(folder, seal: mine)
        list.save(items)
        list.flush()
        for seal in [other, none] {
            let found = downloads(seal)
            #expect(found.items.map(\.id) == items.map(\.id))
            let film = try #require(found.items.first)
            #expect(film.state == .done && film.about.title == "Film a" && film.place == items[0].place)
            let playing = try #require(found.item(for: film))
            #expect(playing.subtitles.count == 1)
            #expect(found.items[1].origin.url == nil)
        }
    }

    /// Going back to a version from before this, which reads the list like so.
    @Test func anOlderVersionStillHasTheFilms() throws {
        let items = try two(), list = DownloadFolder(folder, seal: mine)
        list.save(items)
        list.flush()
        let found = Saved.list(try Data(contentsOf: folder.appending(path: "List.json")), like: Download.example, needed: Download.needed)
        #expect(found.lost == 0 && found.values == items.map(\.withoutLinks))
    }

    @Test func nothingHappensToTheListWhileTheKeychainIsClosed() throws {
        let items = try two(), file = folder.appending(path: "List.json"), isLocked = OSAllocatedUnfairLock(initialState: true), mine = mine
        let list = DownloadFolder(folder, seal: mine)
        list.save(items)
        list.flush()
        let before = try Data(contentsOf: file)
        let downloads = downloads {
            if isLocked.withLock({ $0 }) { throw Keychain.Problem(status: errSecInteractionNotAllowed) }
            return try mine()
        }
        #expect(downloads.items.isEmpty)
        downloads.pauseAll()
        downloads.flush()
        #expect(try Data(contentsOf: file) == before)
        isLocked.withLock { $0 = false }
        downloads.wake()
        #expect(downloads.items == items)
    }

    @Test func onAMacTheListStaysAsItWas() throws {
        let items = try two(), list = DownloadFolder(folder, seal: none)
        list.save(items)
        list.flush()
        #expect(try JSONDecoder().decode([Download].self, from: Data(contentsOf: folder.appending(path: "List.json"))) == items)
    }

    // MARK: Links opened lately

    private func link(_ name: String) -> URL { URL(string: "https://cdn.example/MYKEY/\(name).mkv")! }

    @Test func linksOpenedLatelyAreSealedAndThoseFromBeforeStay() throws {
        let before = RecentLinks(defaults: store, seal: none)
        for name in ["a", "b"] { _ = before.open(link(name)) }
        before.progress(link("b"), position: 300, duration: 1000)
        #expect(store.data(forKey: "RecentLinks") != nil)

        let now = RecentLinks(defaults: store, seal: mine)
        #expect(now.links == before.links)
        #expect(store.data(forKey: "RecentLinks") == nil)
        #expect(now.open(link("b")).start == 300)
        let closed = try #require(store.data(forKey: "RecentLinksSealed"))
        #expect(closed.range(of: Data("MYKEY".utf8)) == nil)
        #expect(RecentLinks(defaults: store, seal: mine).links == now.links)

        // An older version was back for a while.
        _ = RecentLinks(defaults: store, seal: none).open(link("c"))
        #expect(RecentLinks(defaults: store, seal: mine).links.map(\.url.lastPathComponent) == ["c.mkv", "b.mkv", "a.mkv"])
        #expect(RecentLinks(defaults: store, seal: other).links.isEmpty)
    }

    @Test func linksOpenedWhileTheKeychainIsClosedReplaceNothing() throws {
        _ = RecentLinks(defaults: store, seal: mine).open(link("a"))
        let isLocked = OSAllocatedUnfairLock(initialState: true), mine = mine
        let links = RecentLinks(defaults: store) {
            if isLocked.withLock({ $0 }) { throw Keychain.Problem(status: errSecInteractionNotAllowed) }
            return try mine()
        }
        _ = links.open(link("b"))
        #expect(RecentLinks(defaults: store, seal: mine).links.map(\.url) == [link("a")])
        isLocked.withLock { $0 = false }
        _ = links.open(link("b"))
        #expect(RecentLinks(defaults: store, seal: mine).links.map(\.url) == [link("b"), link("a")])
    }

    // MARK: The key and what add-ons answer

    @Test func everybodyGetsTheSameKeyAtTheSameTime() async throws {
        let keys = try await withThrowingTaskGroup(of: Data?.self) { group in
            for _ in 0..<16 { group.addTask { try CoreKey.current() } }
            return try await group.reduce(into: Set<Data?>()) { $0.insert($1) }
        }
        #expect(keys.count == 1)
        #expect(Device.isMac == (keys.first == Data?.none))
    }

    @Test(arguments: [
        ("https://v3-cinemeta.strem.io/catalog/movie/top.json", false),
        ("https://v3-cinemeta.strem.io/manifest.json", false),
        ("https://cinemeta-catalogs.strem.io/top/catalog/series/top/skip=100.json", false),
        ("https://addon.example/realdebrid=MYKEY/stream/movie/tt1.json", true),
        ("https://addon.example/eyJrZXkiOiJNWUtFWSJ9/manifest.json", true),
        ("https://addon.example/manifest.json?token=MYKEY", true),
        ("https://user:MYKEY@addon.example/manifest.json", true),
        ("https://addon.example/something/else", true),
    ])
    func answersWithAKeyInTheirAddressAreNotKept(address: String, hasKey: Bool) throws {
        #expect(CoreNetwork.hasKey(try #require(URL(string: address))) == hasKey)
    }
}
