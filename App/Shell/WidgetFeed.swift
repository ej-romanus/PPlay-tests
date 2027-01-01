import ImageIO
import Observation
import SwiftUI
import UniformTypeIdentifiers
import WidgetKit

/// Keeps the widgets up to date with what the viewer is watching, what comes out and how PPlay looks.
struct FeedsWidgets: ViewModifier {
    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(Stage.self) private var stage
    @Environment(\.scenePhase) private var scene

    private struct Turn: Equatable {
        var wanted: WidgetFeed.Wanted?
        var isAway: Bool
    }

    func body(content: Content) -> some View {
        // While a film plays its place changes all the time, and nobody sees a widget.
        let isAway = scene == .background, waits = Device.isTesting || core.phase != .ready || stage.covers && !isAway
        let turn = Turn(wanted: waits ? nil : WidgetFeed.Wanted(kept: HomeShelf.shared.part(nil).kept, episodes: ComingSoon.shared.episodes, library: core.saved,
                                                               theme: look.theme()), isAway: isAway)
        content.task(id: turn) {
            guard let wanted = turn.wanted else { return }
            // Changes come in bursts. Once the app is left there is little time.
            do { try await Task.sleep(for: turn.isAway ? .milliseconds(300) : .seconds(3)) } catch { return }
            await WidgetFeed.shared.bring(wanted)
        }
    }
}

/// Main thread only.
@MainActor @Observable
final class WidgetFeed {
    static let shared = WidgetFeed(drawer: WidgetDrawer(), pictures: .shared) {
        WidgetCenter.shared.reloadAllTimelines()
        #if os(iOS)
        // The button in Control Centre says which film it goes on with.
        if #available(iOS 18.0, *) { ControlCenter.shared.reloadControls(ofKind: "goOnControl") }
        #endif
    }

    struct Wanted: Equatable {
        var kept: [HomeKept]
        var episodes: [CalendarMonth.Coming]
        var library: Set<String>
        var theme: Theme
    }

    /// How often there was something new since the app started.
    private(set) var brought = 0
    @ObservationIgnored private let drawer: WidgetDrawer
    @ObservationIgnored private let pictures: Pictures
    @ObservationIgnored private let tell: () -> Void
    @ObservationIgnored private var last: WidgetStock?

    init(drawer: WidgetDrawer, pictures: Pictures, tell: @escaping () -> Void) {
        (self.drawer, self.pictures, self.tell) = (drawer, pictures, tell)
    }

    /// Fetches the pictures that aren't there yet, and tells the widgets if there is something new to see.
    func bring(_ wanted: Wanted) async {
        let (stock, addresses) = Self.stock(wanted)
        if last == nil { last = await away { $0.readStock() } }
        guard stock != last else { return }
        let there = await away { $0.names() }
        var made: [String: Data] = [:]
        for (name, picture) in addresses where !there.contains(name) {
            // One that can't be fetched is only missing.
            if let picture = await pictures.picture(picture.address, picture.cut) { made[name] = await away { _ in Self.jpeg(picture) } }
            if Task.isCancelled { return }
        }
        let new = made
        if await away({ $0.write(stock, pictures: new) }) { last = stock }
        brought += 1
        tell()
    }

    /// The keychain and the disk can take a moment.
    private func away<Answer: Sendable>(_ work: @escaping @Sendable (WidgetDrawer) -> Answer) async -> Answer {
        let drawer = drawer
        return await Task.detached(priority: .utility) { work(drawer) }.value
    }

    // MARK: What is in it

    struct Picture {
        var address: URL
        var cut: Cut
    }

    /// In pixels. They are few and small, because a widget gets little memory, and the keychain isn't made for more.
    nonisolated static let poster = Cut(size: CGSize(width: 200, height: 300), scale: 1), wide = Cut(size: CGSize(width: 720, height: 405), scale: 1),
                            large = Cut(size: CGSize(width: 400, height: 600), scale: 1)

    static func stock(_ wanted: Wanted, _ calendar: Calendar = .viewers) -> (stock: WidgetStock, pictures: [String: Picture]) {
        var pictures: [String: Picture] = [:]
        func picture(_ address: URL?, _ cut: Cut) -> String? {
            guard let address else { return nil }
            let name = name(address, cut)
            pictures[name] = Picture(address: address, cut: cut)
            return name
        }
        let theme = wanted.theme
        var stock = WidgetStock(colours: .init(background: theme.background.hex, surface: theme.surface.hex, text: theme.text.hex, muted: theme.muted.hex,
                                               progress: theme.progress.hex))
        stock.kept = wanted.kept.prefix(5).enumerated().map { place, kept in
            // The first is shown large.
            let wide = place == 0 ? picture(kept.about?.background, Self.wide) : nil
            return .init(id: kept.title.id, type: kept.title.type, name: kept.title.name, detail: kept.detail,
                         // In hundredths, so that a few seconds more are nothing new.
                         progress: kept.hasStarted ? (min(1, kept.title.progress) * 100).rounded() / 100 : nil,
                         poster: wide == nil ? picture(kept.title.poster, poster) : nil, wide: wide)
        }
        var days: [String: [CalendarMonth.Coming]] = [:], order: [String] = []
        for episode in wanted.episodes where wanted.library.contains(episode.title) {
            let key = "\(episode.title) \(calendar.startOfDay(for: episode.released).timeIntervalSince1970)"
            if days[key] == nil { order.append(key) }
            days[key, default: []].append(episode)
        }
        stock.coming = order.prefix(12).compactMap { key in
            guard let all = days[key], let first = all.first else { return nil }
            let day = calendar.startOfDay(for: first.released)
            return .init(title: first.title, type: first.type, name: first.name, what: ComingUp(episode: first, day: day, count: all.count).what, day: day,
                         poster: picture(first.poster, poster))
        }
        // The widget shows the first one by day and name, which is the first here on its day, too.
        if let first = stock.next(now: .distantPast, calendar).first, let place = stock.coming.firstIndex(where: { $0.id == first.id }),
           let poster = days["\(first.title) \(first.day.timeIntervalSince1970)"]?.first?.poster {
            stock.coming[place].large = picture(poster, large)
        }
        return (stock, pictures)
    }

    /// Letters that a file can have in its name.
    private static func name(_ address: URL, _ cut: Cut) -> String {
        // Not Swift's own hash, which is another one at each start.
        let hash = "\(address.absoluteString) \(cut.key)".utf8.reduce(UInt64(14_695_981_039_346_656_037)) { ($0 ^ UInt64($1)) &* 1_099_511_628_211 }
        return "picture-\(String(hash, radix: 36))"
    }

    nonisolated static func jpeg(_ picture: CGImage) -> Data? {
        let data = NSMutableData()
        guard let file = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(file, picture, [kCGImageDestinationLossyCompressionQuality: 0.7] as CFDictionary)
        return CGImageDestinationFinalize(file) ? data as Data : nil
    }
}
