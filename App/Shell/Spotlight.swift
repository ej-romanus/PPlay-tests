import AppIntents
import CoreSpotlight
import SwiftUI
import UniformTypeIdentifiers

/// Where the titles are put, so that the tests can look at it.
protocol TitleIndex: Sendable {
    func put(_ titles: [Spotlight.Entry]) async throws
    func remove(_ ids: [String]) async throws
    func clear() async throws
}

/// Puts the viewer's library and what they are in the middle of into the system's own search. It stays on the device, and a title goes
/// from there when it goes from the library. Main thread only.
@MainActor
final class Spotlight {
    static let shared = Spotlight(index: SystemIndex(), pictures: .shared)
    nonisolated static let key = "InSpotlight"

    /// What a search finds.
    struct Entry: Equatable, Sendable {
        /// The address of its page, which comes back when it is tapped.
        var id: String
        var name: String
        var isSeries: Bool
        /// A small JPEG.
        var poster: Data?
    }

    struct Wanted: Equatable {
        var titles: [KeptTitle]
        /// It is told in the app's language.
        var language: String
        /// The first so many have their poster there.
        var pictures = 150
    }

    private let index: any TitleIndex
    private let pictures: Pictures
    private let defaults: UserDefaults
    /// What is there, once this app put it there.
    private var there: [String: KeptTitle]?
    /// Those whose picture is there too, or can't be had.
    private var pictured: Set<String> = []
    private var language = ""
    nonisolated private static let markKey = "SpotlightHas"
    /// Something is there, but not known what, because it was interrupted.
    nonisolated private static let half = "-"
    private var last: Task<Void, Never>?

    init(index: any TitleIndex, pictures: Pictures, defaults: UserDefaults = .standard) { (self.index, self.pictures, self.defaults) = (index, pictures, defaults) }

    /// Brings the index to this state. What didn't change stays as it is.
    func bring(_ wanted: Wanted, now: Date = Date()) async {
        // One after the other, because the system can take a minute for an answer.
        let task = Task { [last] in
            await last?.value
            if !Task.isCancelled { await work(wanted, now) }
        }
        last = task
        await withTaskCancellationHandler { await task.value } onCancel: { task.cancel() }
    }

    private func work(_ wanted: Wanted, _ now: Date) async {
        var titles: [String: KeptTitle] = [:], order: [String] = []
        for title in wanted.titles where !title.name.isEmpty {
            let id = Self.id(title)
            if titles.updateValue(title, forKey: id) == nil { order.append(id) }
        }
        // The system forgets what it was given a month ago, so every three weeks all of it goes there again.
        let mark = Self.mark(titles, "\(wanted.language) \(Int(now.timeIntervalSince1970 / (21 * 24 * 60 * 60)))")
        if there == nil || language != wanted.language {
            // The same as when the app ran last.
            let before = defaults.string(forKey: Self.markKey)
            if before == mark { return (there, pictured, language) = (titles, Set(order), wanted.language) }
            // What is there isn't written down anywhere, because that would be a list of what the viewer watches. The first time nothing is.
            if before != nil {
                defaults.set(Self.half, forKey: Self.markKey)
                guard (try? await index.clear()) != nil else { return }
            }
            (there, pictured, language) = ([:], [], wanted.language)
        }
        let old = there ?? [:]
        let gone = old.keys.filter { titles[$0] == nil }, new = order.filter { id in old[id].map { Self.isSame($0, titles[id]) } != true }
        defaults.set(Self.half, forKey: Self.markKey)
        if !gone.isEmpty {
            guard (try? await index.remove(gone)) != nil else { return }
            gone.forEach { there?[$0] = nil }
            pictured.subtract(gone)
        }
        func entry(_ id: String, _ poster: Data? = nil) -> Entry? {
            titles[id].map { Entry(id: id, name: $0.name, isSeries: $0.type == "series", poster: poster) }
        }
        // First all of them, because the app may soon be left.
        if !new.isEmpty {
            guard (try? await index.put(new.compactMap { entry($0) })) != nil else { return }
            new.forEach { there?[$0] = titles[$0] }
            pictured.subtract(new)
        }
        // Then their pictures, a few at a time.
        let bare = order.prefix(wanted.pictures).filter { !pictured.contains($0) }
        for start in stride(from: 0, to: bare.count, by: 20) {
            let some = bare[start..<min(start + 20, bare.count)]
            var entries: [Entry] = []
            for id in some {
                if let address = titles[id]?.poster, let picture = await pictures.picture(address, WidgetFeed.poster),
                   let data = await Task.detached(priority: .utility, operation: { WidgetFeed.jpeg(picture) }).value, let whole = entry(id, data) { entries.append(whole) }
                if Task.isCancelled { return }
            }
            if !entries.isEmpty { guard (try? await index.put(entries)) != nil else { return } }
            pictured.formUnion(some)
        }
        defaults.set(mark, forKey: Self.markKey)
    }

    /// Something may still be there that shouldn't, so the next time the app starts all of it is put there anew.
    nonisolated static func failed(_ error: (any Error)?) {
        if error != nil { UserDefaults.standard.set(half, forKey: markKey) }
    }

    nonisolated static func id(_ title: KeptTitle) -> String { WidgetLink.title(type: title.type, id: title.id).url.absoluteString }

    /// How far they are in it isn't there.
    private static func isSame(_ one: KeptTitle, _ other: KeptTitle?) -> Bool { one.name == other?.name && one.poster == other?.poster }

    /// Says whether anything changed, and not what it is.
    private static func mark(_ titles: [String: KeptTitle], _ language: String) -> String {
        let all = titles.map { "\($0.key) \($0.value.name) \($0.value.poster?.absoluteString ?? "")" }.sorted().joined(separator: "\n") + language
        return String(all.utf8.reduce(UInt64(14_695_981_039_346_656_037)) { ($0 ^ UInt64($1)) &* 1_099_511_628_211 }, radix: 36)
    }

    // MARK: Coming back

    /// Opens the title that was picked there. False for something else.
    @discardableResult static func opens(_ activity: NSUserActivity) -> Bool {
        guard activity.activityType == CSSearchableItemActionType, let id = activity.userInfo?[CSSearchableItemActivityIdentifier] as? String,
              let link = URL(string: id).flatMap(WidgetLink.init) else { return false }
        Errands.shared.next = Errand(link)
        return true
    }
}

/// The system's.
struct SystemIndex: TitleIndex {
    private var index: CSSearchableIndex { CSSearchableIndex(name: "Titles") }

    /// As titles that Siri knows too, wherever the system can. macOS 27 keeps what comes in the older way, but never shows it.
    func put(_ titles: [Spotlight.Entry]) async throws {
        if #available(iOS 18, macOS 15, *) { try await index.indexAppEntities(titles.map { TitleEntity($0) }) } else {
            try await index.indexSearchableItems(titles.map(Self.item))
        }
    }

    // Nothing waits until something is gone. The system does what it is asked in turn, and at once, but on an iPad that has just
    // started its answer can stay away for good. What is asked for after that would then never come there.

    func remove(_ ids: [String]) {
        if #available(iOS 18, macOS 15, *) {
            Task { do { try await index.deleteAppEntities(identifiedBy: ids, ofType: TitleEntity.self) } catch { Spotlight.failed(error) } }
        } else {
            index.deleteSearchableItems(withIdentifiers: ids, completionHandler: Spotlight.failed)
        }
    }

    func clear() { index.deleteAllSearchableItems(completionHandler: Spotlight.failed) }

    static func item(_ title: Spotlight.Entry) -> CSSearchableItem {
        let item = CSSearchableItem(uniqueIdentifier: title.id, domainIdentifier: nil,
                                    attributeSet: about(title, CSSearchableItemAttributeSet(contentType: title.isSeries ? .content : .movie)))
        // It would go after a month otherwise.
        item.expirationDate = .distantFuture
        return item
    }

    static func about(_ title: Spotlight.Entry, _ about: CSSearchableItemAttributeSet) -> CSSearchableItemAttributeSet {
        about.title = title.name
        // The system only looks for this one.
        about.displayName = title.name
        about.contentDescription = title.isSeries ? tr("Series") : tr("Film")
        about.thumbnailData = title.poster
        return about
    }
}

struct FeedsSpotlight: ViewModifier {
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @AppStorage(Spotlight.key) private var isOn = true

    private struct Turn: Equatable {
        var isOn: Bool
        var library: Set<String>
        var kept: [String]
    }

    func body(content: Content) -> some View {
        // While a film plays nothing else should take the device's time.
        let waits = Device.isTesting || core.phase != .ready || core.account.state == .signingIn || stage.showing != nil
        let turn = waits ? nil : Turn(isOn: isOn, library: core.saved, kept: core.continueWatching.map(\.id).sorted())
        content.task(id: turn) {
            guard let turn else { return }
            do { try await Task.sleep(for: .seconds(turn.isOn ? 8 : 0)) } catch { return }
            guard let known = turn.isOn ? await core.known() : [] else { return }
            let titles = known.filter { turn.library.contains($0.id) || turn.kept.contains($0.id) }
            // It goes on for a moment when the app is left.
            #if os(iOS)
            var task = UIBackgroundTaskIdentifier.invalid
            func end() {
                UIApplication.shared.endBackgroundTask(task)
                task = .invalid
            }
            task = UIApplication.shared.beginBackgroundTask(withName: "Spotlight") { end() }
            defer { end() }
            #endif
            await Spotlight.shared.bring(Spotlight.Wanted(titles: titles, language: AppLanguage.code))
            PPlayShortcuts.updateAppShortcutParameters()
        }
        #if os(iOS)
        // The Mac tells MacLife.
        .onContinueUserActivity(CSSearchableItemActionType) { Spotlight.opens($0) }
        #endif
    }
}
