import Foundation

/// What PPlay's widgets show. The app writes it and the widgets, which are a program of their own, read it.
struct WidgetStock: Codable, Equatable {
    /// "#RRGGBB", from the look that the viewer chose.
    struct Colours: Codable, Equatable {
        var background = "#0B0B0F", surface = "#1C1C22", text = "#FFFFFF", muted = "#A9A9B2", progress = "#FF6A4D"
    }

    /// A title that the viewer is in the middle of.
    struct Kept: Codable, Equatable, Identifiable {
        var id: String
        var type: String
        var name: String
        /// Such as "E2, 29 min left".
        var detail: String?
        /// From 0 to 1, or `nil` when it hasn't begun.
        var progress: Double?
        /// The names of its pictures in the drawer.
        var poster: String?
        var wide: String?
    }

    /// An episode that comes out, or all of those of a series on one day.
    struct Coming: Codable, Equatable, Identifiable {
        var title: String
        var type: String
        var name: String
        /// Such as "S2 E5".
        var what: String
        /// At its start.
        var day: Date
        var poster: String?
        /// The same larger. Only the first one has it, and stocks of older versions have none.
        var large: String?

        var id: String { "\(title) \(day.timeIntervalSince1970)" }
    }

    var colours = Colours()
    var kept: [Kept] = []
    var coming: [Coming] = []

    /// The pictures that it needs.
    var pictures: Set<String> { Set(kept.flatMap { [$0.poster, $0.wide] }.compactMap { $0 } + coming.flatMap { [$0.poster, $0.large] }.compactMap { $0 }) }

    /// Each series once, from today on.
    func next(now: Date, _ calendar: Calendar = .current) -> [Coming] {
        var seen: Set<String> = []
        let today = calendar.startOfDay(for: now)
        return coming.filter { !($0.day < today) }.sorted { ($0.day, $0.name) < ($1.day, $1.name) }.filter { seen.insert($0.title).inserted }
    }
}

extension WidgetStock.Coming {
    /// "Today", "Tomorrow", "Wednesday", or "12 Jan" once a weekday could be two of them.
    func when(now: Date, _ calendar: Calendar = .current) -> String {
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: now), to: calendar.startOfDay(for: day)).day ?? 0
        switch days {
        case 0: return String(localized: "Today")
        case 1: return String(localized: "Tomorrow")
        case 2...6: return day.formatted(.dateTime.weekday(.wide))
        default: return day.formatted(.dateTime.day().month(.abbreviated))
        }
    }
}

/// What a widget asks of the app when it is tapped, as an address.
enum WidgetLink: Equatable {
    /// Goes on with this title.
    case goOn(type: String, id: String)
    /// Its page.
    case title(type: String, id: String)
    case calendar

    static let scheme = "pplay"

    var url: URL {
        var parts = URLComponents()
        parts.scheme = Self.scheme
        switch self {
        case .goOn(let type, let id): (parts.host, parts.queryItems) = ("goon", Self.items(type, id))
        case .title(let type, let id): (parts.host, parts.queryItems) = ("title", Self.items(type, id))
        case .calendar: parts.host = "calendar"
        }
        return parts.url ?? URL(string: "\(Self.scheme)://home")!
    }

    /// `nil` for an address of something else.
    init?(_ url: URL) {
        guard url.scheme?.lowercased() == Self.scheme, let parts = URLComponents(url: url, resolvingAgainstBaseURL: false) else { return nil }
        func item(_ name: String) -> String? { parts.queryItems?.first { $0.name == name }?.value.flatMap { $0.isEmpty ? nil : $0 } }
        switch parts.host {
        case "calendar": self = .calendar
        case "goon", "title":
            guard let type = item("type"), let id = item("id") else { return nil }
            self = parts.host == "goon" ? .goOn(type: type, id: id) : .title(type: type, id: id)
        default: return nil
        }
    }

    private static func items(_ type: String, _ id: String) -> [URLQueryItem] { [URLQueryItem(name: "type", value: type), URLQueryItem(name: "id", value: id)] }
}
