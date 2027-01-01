import AppIntents
import CoreSpotlight

/// One of the viewer's films or series, as Siri, Spotlight and Shortcuts know it.
struct TitleEntity: AppEntity {
    static let typeDisplayRepresentation = TypeDisplayRepresentation(name: "Film or series")
    static let defaultQuery = TitleQuery()

    /// The address of its page.
    var id: String
    var name: String
    var isSeries = false
    /// Only for Spotlight.
    var poster: Data?

    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(name)", subtitle: "\(isSeries ? tr("Series") : tr("Film"))") }

    init(_ entry: Spotlight.Entry) { (id, name, isSeries, poster) = (entry.id, entry.name, entry.isSeries, entry.poster) }

    init(_ title: KeptTitle) { (id, name, isSeries) = (Spotlight.id(title), title.name, title.type == "series") }

    fileprivate var title: TitleRef? {
        guard let link = URL(string: id).flatMap(WidgetLink.init), case .title(let type, let id) = link else { return nil }
        return TitleRef(type: type, id: id, name: name)
    }
}

struct TitleQuery: EntityStringQuery {
    func entities(for ids: [String]) async throws -> [TitleEntity] { await titles().filter { ids.contains($0.id) } }

    func entities(matching text: String) async throws -> [TitleEntity] { Self.find(text, in: await titles()) }

    /// These can be said to Siri, so not too many.
    func suggestedEntities() async throws -> [TitleEntity] {
        UserDefaults.standard.object(forKey: Spotlight.key) as? Bool == false ? [] : Array(await titles().prefix(100))
    }

    /// Those that begin with it first.
    static func find(_ text: String, in titles: [TitleEntity]) -> [TitleEntity] {
        let text = text.trimmingCharacters(in: .whitespaces), options: String.CompareOptions = [.caseInsensitive, .diacriticInsensitive]
        let found = titles.filter { $0.name.range(of: text, options: options) != nil }
        let first = found.filter { $0.name.range(of: text, options: options.union(.anchored)) != nil }
        return first + found.filter { !first.contains($0) }
    }

    /// The system may have started PPlay for this alone, and then what was saved still has to be opened.
    @MainActor private func titles() async -> [TitleEntity] {
        let core = Core.shared
        for _ in 0..<50 where core.phase == .starting { try? await Task.sleep(for: .milliseconds(100)) }
        let known = await core.known() ?? [], kept = Set(core.continueWatching.map(\.id))
        return known.filter { core.saved.contains($0.id) || kept.contains($0.id) }.map(TitleEntity.init)
    }
}

extension TitleEntity: Equatable {}

/// So that Spotlight knows its entries and these are the same.
@available(iOS 18, macOS 15, *)
extension TitleEntity: IndexedEntity {
    var attributeSet: CSSearchableItemAttributeSet {
        SystemIndex.about(Spotlight.Entry(id: id, name: name, isSeries: isSeries, poster: poster), defaultAttributeSet)
    }
}

/// Opens the page of a title.
struct OpenTitleIntent: OpenIntent {
    static let title: LocalizedStringResource = "Open a film or series"
    static let description = IntentDescription("Opens its page in PPlay.")

    @Parameter(title: "Film or series") var target: TitleEntity

    @MainActor func perform() async throws -> some IntentResult {
        if let title = target.title { Errands.shared.next = .title(title) }
        return .result()
    }
}

struct WatchTitleIntent: AppIntent {
    static let title: LocalizedStringResource = "Watch a film or series"
    static let description = IntentDescription("Continues where you stopped in it, or opens its page if you haven’t begun.")
    static let openAppWhenRun = true

    @Parameter(title: "Film or series") var title: TitleEntity

    @MainActor func perform() async throws -> some IntentResult {
        if let title = title.title { Errands.shared.next = .goOnWith(title) }
        return .result()
    }
}
