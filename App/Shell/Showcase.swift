#if DEBUG
import ImageIO
import SwiftUI

/// Opens one page at the start, to look at it without touching anything: `-show appearance`, `-show search/night`,
/// `-show title/movie/tt1254207`, `-show list/9100`. `-panel picture` opens that panel once a film plays, and `-pause YES` pauses it. `-turn landscape` lays an iPhone or iPad on its side first.
/// `-reads <file>` writes down what VoiceOver would read. `-down 4000` moves down the page by that much, a screen at a time.
struct Showcase: ViewModifier {
    private struct Choosing: Identifiable {
        var title: TitleRef
        var video: String?
        var id: String { title.id }
    }

    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(Stage.self) private var stage
    @Environment(Places.self) private var places
    @State private var choosing: Choosing?

    /// Goes to a page while the app runs, for a test that looks at many.
    static var open: ((String) async -> Void)?
    /// What a tap on a title's card does, by the title's id.
    static var cards: [String: () -> Void] = [:]
    /// What a pointer that rests on it does.
    static var rests: [String: () -> Void] = [:]
    /// Puts it into the library from its card.
    static var keeps: [String: (Core) -> Void] = [:]
    /// Taps a thumb on the page of a title.
    static var thumbs: ((Opinions.Thumb) -> Void)?
    /// Shows all of the artwork of the title's page on screen.
    static var artwork: (() -> Void)?
    /// Turns the large card on Home so many further.
    static var turn: ((Int) -> Void)?
    /// Picks a title from the library.
    static var reel: (() -> Void)?
    /// Sends the front card of the stack to a side, or brings the last one back.
    static var deck: ((Deck.Side?) -> Void)?
    #if os(iOS)
    /// Pulls down the page on top.
    static weak var puller: PullFinder?
    /// The poster that is held. Nothing can open its menu, so only what is above that is shown.
    @State private var held: Poster?
    #endif

    func body(content: Content) -> some View {
        content
            .task {
                Self.open = { page in
                    choosing = nil
                    stage.close()
                    await show(page)
                }
                turn()
                #if os(iOS)
                if let path = UserDefaults.standard.string(forKey: "reads") { Task { await ReadAloud.keepWriting(to: path) } }
                #endif
                await pretendProfile()
                pretendQueue()
                if let page = UserDefaults.standard.string(forKey: "show") { await show(page) }
                await goDown()
            }
            .sheet(item: $choosing) { choosing in
                SourceSheet(title: choosing.title, video: choosing.video, about: FilmAbout(title: core.title?.details?.name ?? ""),
                            openAddons: { places.open(.addons) })
                    .themed(tint: look.tint)
            }
            #if os(iOS)
            .overlay { if let held { ZStack { Color.black.opacity(0.6).ignoresSafeArea(); HeldCard(poster: held, core: core, measures: Measures()).clipShape(.rect(cornerRadius: 14)) } } }
            #endif
    }

    private func show(_ page: String) async {
        guard await wait(until: { core.phase == .ready && CoreNetwork.hasDemoViewer }) else { return }
        // Ids can have slashes in them.
        let parts = page.split(separator: "/", maxSplits: 2).map(String.init)
        switch parts.first {
        case "home": places.choose(only: nil)
        case "series": places.choose(only: .series)
        case "films": places.choose(only: .films)
        case "library": places.show(.library)
        case "past": places.openPast()
        // `year/2` shows the third page of it. The demo's titles were watched up to yesterday.
        case "year":
            YearPage.showcase = parts.count > 1 ? Int(parts[1]) : nil
            places.openYear(Calendar.viewers.component(.year, from: Date()))
        // With "-queue YES" there is something in it, also on Home and in the player.
        case "queue": places.openQueue()
        case "person":
            guard parts.count > 2 else { return }
            let name = parts[2].replacingOccurrences(of: "_", with: " ")
            let picture = Faces.small("http://commons.wikimedia.org/wiki/Special:FilePath/the-long-low-tide-poster.jpg")
            places.open(Person(id: parts[1], name: name, picture: picture, about: "Made-up actor and director (born 1984)"))
        case "search":
            if parts.count > 1 { places.search(for: parts.dropFirst().joined(separator: "/").replacingOccurrences(of: "_", with: " ")) } else { places.show(.search) }
        // A list of the demo server's, by its number there.
        case "list":
            guard parts.count > 1 else { return }
            places.show(.search)
            places.push(.list(TitleList(path: "lists/\(parts[1])", name: "")))
        // Home without a connection, with something on the device.
        case "offline":
            // The first word about the real connection is on its way.
            try? await Task.sleep(for: .seconds(1))
            core.pretendOffline()
            pretendDownloads()
        case "discover": places.openDiscover()
        case "calendar": places.show(.calendar)
        case "downloads": places.open(.downloads)
        // The same page with some there, some on their way, and a season that still needs its sources.
        case "loading":
            pretendDownloads(areAllThere: false)
            places.open(.downloads)
        case "settings":
            places.settings = []
            places.show(.settings)
        case "appearance": places.open(.appearance)
        case "playback": places.open(.playback)
        case "buttons": places.open(.buttons)
        case "languages": places.open(.languages)
        case "picture": places.open(.picture)
        case "sound": places.open(.sound)
        case "subtitles": places.open(.subtitles)
        case "anime":
            places.open(.subtitles)
            places.settings.append(.animeSubtitles)
        case "letters":
            places.open(.subtitles)
            places.settings.append(.letters)
        case "addons": places.open(.addons)
        case "shop":
            places.open(.addons)
            if places.hasTopBar { places.addons = [.shop] } else { places.settings.append(.shop) }
        case "account": places.open(.account)
        case "letterboxd": places.open(.letterboxd)
        case "letterboxdfilms": places.open(.letterboxdFilms)
        case "homerows": places.open(.homeRows)
        case "copy": places.open(.copy)
        case "tips": places.open(.tips)
        case "version": places.open(.version)
        case "share": places.open(.share)
        case "widgets": places.open(.widgets)
        case "notices": places.open(.notices)
        case "ratings": places.open(.ratings)
        case "acknowledgements": places.open(.acknowledgements)
        case "add": places.addAddon()
        case "link": places.open(.link)
        // Taps its card on Home, and goes back from its page. To be filmed.
        case "tap":
            guard parts.count > 1, await wait(until: { Self.cards[parts[1]] != nil }) else { return }
            do {
                try await Task.sleep(for: .seconds(6))
                Self.cards[parts[1]]?()
                try await Task.sleep(for: .seconds(3))
                places.goBack()
            } catch {}
        // Home as it is when a film went on on another device and friends can get a newer version.
        case "news":
            guard await wait(until: { !core.continueWatching.isEmpty && HomeShelf.shared.state == .showing }) else { return }
            try? await Task.sleep(for: .seconds(2))
            Elsewhere.shared.pretend(core.continueWatching[0])
            NewVersion.shared.pretend(NewVersion.first + 1)
            // Home only offers it to someone who comes to it.
            places.choose(only: .films)
            try? await Task.sleep(for: .seconds(1))
            places.choose(only: nil)
        // Shows all of the artwork on a title's page, with `artwork/movie/tt9000004`.
        case "artwork":
            guard parts.count == 3 else { return }
            await show("title/\(parts[1])/\(parts[2])")
            guard await wait(until: { core.title?.id == parts[2] && core.title?.details != nil && Self.artwork != nil }) else { return }
            try? await Task.sleep(for: .seconds(2))
            Self.artwork?()
        // Opens a title from its card, gives it two thumbs, and goes back to the new row on Home. To be filmed.
        case "love":
            guard parts.count > 1, await wait(until: { Self.cards[parts[1]] != nil }) else { return }
            do {
                try await Task.sleep(for: .seconds(6))
                Self.cards[parts[1]]?()
                guard await wait(until: { Self.thumbs != nil }) else { return }
                try await Task.sleep(for: .seconds(2))
                Self.thumbs?(.love)
                try await Task.sleep(for: .seconds(3))
                places.goBack()
            } catch {}
        #if os(iOS)
        // Pulls its page down a little and lets go, and then far enough to close it.
        case "pull":
            guard parts.count > 1, await wait(until: { Self.cards[parts[1]] != nil }) else { return }
            do {
                try await Task.sleep(for: .seconds(6))
                Self.cards[parts[1]]?()
                try await Task.sleep(for: .seconds(3))
                try await pull(by: 80)
                try await Task.sleep(for: .seconds(1.5))
                try await pull(by: 190)
            } catch {}
        case "held":
            func poster() -> Poster? { HomeShelf.shared.rows.lazy.flatMap(\.items).first { $0.id == parts[1] } }
            guard parts.count > 1, await wait(until: { poster() != nil }) else { return }
            held = poster()
        #endif
        // Puts it into the library from its card on Home. To be filmed.
        case "keep":
            guard parts.count > 1, await wait(until: { Self.keeps[parts[1]] != nil }) else { return }
            try? await Task.sleep(for: .seconds(6))
            Self.keeps[parts[1]]?(core)
        // Turns the large card on Home, twice on and once back. To be filmed.
        case "turn":
            guard await wait(until: { Self.turn != nil }) else { return }
            for step in [1, 1, -1] {
                try? await Task.sleep(for: .seconds(step == 1 ? 5 : 2))
                Self.turn?(step)
            }
        // The stack of titles, `deck/still` without touching it. To be filmed.
        case "deck":
            // Until Home has something to put into it.
            guard await wait(until: { HomeShelf.shared.rows.contains { !$0.items.isEmpty } }) else { return }
            try? await Task.sleep(for: .seconds(3))
            places.openDeck()
            guard parts.count < 2 else { return }
            for side in [Deck.Side.right, .left, .left, nil] {
                try? await Task.sleep(for: .seconds(2))
                Self.deck?(side)
            }
        // Lets the library pick a title. To be filmed.
        case "reel":
            places.show(.library)
            guard await wait(until: { Self.reel != nil && core.library.items.count >= 3 }) else { return }
            try? await Task.sleep(for: .seconds(4))
            Self.reel?()
        case "rest":
            guard parts.count > 1, await wait(until: { Self.rests[parts[1]] != nil }) else { return }
            try? await Task.sleep(for: .seconds(4))
            Self.rests[parts[1]]?()
        case "title", "sources", "play":
            guard parts.count == 3 else { return }
            let title = TitleRef(type: parts[1], id: parts[2], name: "")
            if parts[0] == "play" { return stage.play(await named(title), with: core) }
            places.pages[.home] = [.title(title)]
            places.show(.home)
            guard parts[0] == "sources", await wait(until: { core.title?.id == title.id && core.title?.details != nil }) else { return }
            choosing = Choosing(title: title, video: core.title?.details.flatMap(NextUp.of)?.id)
        default: break
        }
    }

    #if os(iOS)
    /// As a finger would, in about half a second.
    private func pull(by distance: Double) async throws {
        guard let puller = Self.puller, puller.begin(at: CGPoint(x: 200, y: 260)) else { return }
        for step in 1...40 {
            puller.move(to: distance * Double(step) / 40)
            try await Task.sleep(for: .milliseconds(14))
        }
        try await Task.sleep(for: .milliseconds(300))
        puller.end(at: distance, speed: 0)
    }
    #endif

    /// `-letterboxd <address of a picture>` puts a made-up profile with it into the corner. Without a picture there, its first letter.
    private func pretendProfile() async {
        guard let address = UserDefaults.standard.string(forKey: "letterboxd") else { return }
        var picture: CGImage?
        if let place = URL(string: address), let data = try? await URLSession.shared.data(from: place).0,
           let source = CGImageSourceCreateWithData(data as CFData, nil) { picture = CGImageSourceCreateImageAtIndex(source, 0, nil) }
        Letterboxd.shared.pretend(LetterboxdProfile(username: "marlow_films", name: "Marlow"), portrait: picture, films: [
            LetterboxdFilm(name: "The Long Low Tide", year: 2025, rating: 4.5, watchedOn: "2026-12-23", isLiked: true, isReviewed: true),
            LetterboxdFilm(name: "The Glass Regent", year: 2023, rating: 4, watchedOn: "2026-12-19"),
            LetterboxdFilm(name: "Dust Choir", year: 2026, rating: 2.5, watchedOn: "2026-12-12"),
            LetterboxdFilm(name: "Half Past Never", year: 2025, watchedOn: "2026-11-30"),
            LetterboxdFilm(name: "Under Glass", year: 2024, rating: 5, ratedOn: "2025-06-02"),
        ])
    }

    private func pretendQueue() {
        guard UserDefaults.standard.bool(forKey: "queue"), let server = CoreNetwork.demoServer else { return }
        for (id, name, slug) in [("tt9000002", "The Long Low Tide", "the-long-low-tide"), ("tt9000010", "Under Glass", "under-glass"),
                                 ("tt9000003", "North of Nothing", "north-of-nothing")] {
            FilmQueue.shared.add(TitleRef(type: "movie", id: id, name: name, poster: server.appending(path: "pictures/\(slug)-poster.jpg"),
                                          background: server.appending(path: "pictures/\(slug)-wide.jpg")))
        }
    }

    private func pretendDownloads(areAllThere: Bool = true) {
        guard let server = CoreNetwork.demoServer else { return }
        func made(_ type: String, _ id: String, _ name: String, _ slug: String, _ detail: String?, _ gigabytes: Int64) -> Download {
            let art = server.appending(path: "pictures/\(slug)-wide.jpg")
            return Download(id: UUID(), title: TitleRef(type: type, id: id, name: name), about: FilmAbout(title: name, detail: detail, art: art), state: .done,
                            bytes: gigabytes << 30, origin: Download.Origin(source: "", saved: ""), file: "none")
        }
        var moving: [Download] = []
        if !areAllThere {
            moving = [made("movie", "tt9000004", "Nine Floors Down", "nine-floors-down", "2026", 6), made("movie", "tt9000005", "Under Glass", "under-glass", "2024", 2)]
            (moving[0].state, moving[0].size, moving[0].speed) = (.running, 14 << 30, 24_000_000)
            (moving[1].state, moving[1].size) = (.waiting, 8 << 30)
            let getter = DownloadGetter.shared, art = server.appending(path: "pictures/dust-choir-wide.jpg")
            getter.isFree = { _ in false }
            getter.get((3...7).map { number in
                (title: TitleRef(type: "series", id: "tt9000009", name: "Dust Choir", background: art, video: "tt9000009:1:\(number)"),
                 about: FilmAbout(title: "Dust Choir", detail: "S1 E\(number)"))
            }, with: core)
        }
        Downloads.shared.pretend(moving + [
            made("series", "tt9000001", "Kestrel Station", "kestrel-station", "S1 E2, Night Shift", 3), made("movie", "tt9000003", "North of Nothing", "north-of-nothing", "2024", 9),
            made("movie", "tt9000002", "The Long Low Tide", "the-long-low-tide", "2025", 12),
        ])
    }

    /// The name is in the player too, and a page would have given it.
    private func named(_ title: TitleRef) async -> TitleRef {
        core.send(.openTitle(type: title.type, id: title.id, video: nil))
        guard await wait(until: { core.title?.id == title.id && core.title?.details != nil }) else { return title }
        var title = title
        title.name = core.title?.details?.name ?? ""
        return title
    }

    /// Nothing outside the app can turn a simulator that shows no window of its own.
    private func turn() {
        #if os(iOS)
        guard UserDefaults.standard.string(forKey: "turn") == "landscape" else { return }
        let window = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        window?.requestGeometryUpdate(.iOS(interfaceOrientations: .landscapeRight)) { print("Couldn't turn: \($0)") }
        #endif
    }

    /// In steps, so that a list that makes its rows as they come into sight has them by then.
    private func goDown() async {
        #if os(iOS)
        var left = UserDefaults.standard.double(forKey: "down")
        guard left > 0 else { return }
        do {
            try await Task.sleep(for: .seconds(3))
            while left > 0 {
                guard let list = Self.tallest else { return }
                let step = min(left, list.bounds.height / 2)
                list.contentOffset.y = min(list.contentOffset.y + step, max(0, list.contentSize.height - list.bounds.height))
                left -= step
                try await Task.sleep(for: .milliseconds(300))
            }
        } catch {}
        #endif
    }

    #if os(iOS)
    /// The list with the most to scroll up and down.
    private static var tallest: UIScrollView? {
        func lists(in view: UIView) -> [UIScrollView] { [view as? UIScrollView].compactMap { $0 } + view.subviews.flatMap(lists) }
        return UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows).flatMap(lists)
            .filter { $0.contentSize.width <= $0.bounds.width + 1 }.max { $0.contentSize.height < $1.contentSize.height }
    }
    #endif

    /// False once the window is gone.
    private func wait(until isThere: () -> Bool) async -> Bool {
        while !isThere() {
            do { try await Task.sleep(for: .milliseconds(50)) } catch { return false }
        }
        return true
    }
}
#endif
