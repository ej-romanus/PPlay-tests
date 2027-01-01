import SwiftUI
import WidgetKit

@main
struct PPlayWidgets: WidgetBundle {
    var body: some Widget {
        ContinueWidget()
        ComingWidget()
        #if os(iOS)
        if #available(iOS 18.0, *) {
            GoOnControl()
            SearchControl()
            DownloadsControl()
        }
        #endif
    }
}

struct Moment: TimelineEntry {
    let date: Date
    let shown: WidgetShown
}

// MARK: Continue watching

/// The app says when there is something new, so nothing is looked up here by itself.
struct ContinueProvider: TimelineProvider {
    func placeholder(in context: Context) -> Moment { Moment(date: Date(), shown: .example) }

    func getSnapshot(in context: Context, completion: @escaping (Moment) -> Void) {
        let now = look()
        completion(context.isPreview && now.shown.stock?.kept.isEmpty != false ? placeholder(in: context) : now)
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<Moment>) -> Void) { completion(Timeline(entries: [look()], policy: .never)) }

    private func look() -> Moment {
        Moment(date: Date(), shown: WidgetShown(from: WidgetDrawer()) { [$0.kept.first?.wide ?? $0.kept.first?.poster] + $0.kept.dropFirst().prefix(4).map(\.poster) })
    }
}

struct ContinueWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "continue", provider: ContinueProvider()) { moment in
            Sized { ContinueWidgetBackground(shown: moment.shown, family: $0) } content: { family, isBare in
                ContinueWidgetView(shown: moment.shown.bare(isBare), family: family)
                    .containerBackground(for: .widget) { ContinueWidgetBackground(shown: moment.shown, family: family) }
            }
        }
        .configurationDisplayName("Continue watching")
        .description("Continues a film or series where you stopped.")
        .supportedFamilies(families)
    }

    private var families: [WidgetFamily] {
        #if os(iOS)
        [.systemSmall, .systemMedium, .systemLarge, .accessoryCircular, .accessoryRectangular, .accessoryInline]
        #else
        [.systemSmall, .systemMedium, .systemLarge]
        #endif
    }
}

// MARK: New episodes

/// "Tomorrow" becomes "Today" at midnight, without the app.
struct ComingProvider: TimelineProvider {
    func placeholder(in context: Context) -> Moment { Moment(date: Date(), shown: .example) }

    func getSnapshot(in context: Context, completion: @escaping (Moment) -> Void) {
        let now = look()
        completion(context.isPreview && now.stock?.coming.isEmpty != false ? placeholder(in: context) : Moment(date: Date(), shown: now))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<Moment>) -> Void) {
        let calendar = Calendar.current, now = Date(), today = calendar.startOfDay(for: now), shown = look()
        let days = [now] + (1...6).compactMap { calendar.date(byAdding: .day, value: $0, to: today) }
        completion(Timeline(entries: days.map { day in
            var then = shown
            then.now = day
            return Moment(date: day, shown: then)
        }, policy: .atEnd))
    }

    private func look() -> WidgetShown { WidgetShown(from: WidgetDrawer()) { stock in stock.coming.map(\.poster) + stock.coming.map(\.large) } }
}

struct ComingWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "coming", provider: ComingProvider()) { moment in
            Sized { ComingWidgetBackground(shown: moment.shown, family: $0) } content: { family, isBare in
                ComingWidgetView(shown: moment.shown.bare(isBare), family: family)
                    .containerBackground(for: .widget) { ComingWidgetBackground(shown: moment.shown, family: family) }
            }
        }
        .configurationDisplayName("New episodes")
        .description("The next episodes of the series in your library.")
        .supportedFamilies(families)
    }

    private var families: [WidgetFamily] {
        #if os(iOS)
        [.systemSmall, .systemMedium, .systemLarge, .accessoryRectangular, .accessoryInline]
        #else
        [.systemSmall, .systemMedium, .systemLarge]
        #endif
    }
}

private struct Sized<Art: View, Content: View>: View {
    /// The widget's own background, which the system takes away on a clear or one-coloured Home Screen, in StandBy and on a Lock Screen.
    @ViewBuilder let art: (WidgetFamily) -> Art
    @ViewBuilder let content: (WidgetFamily, Bool) -> Content
    @Environment(\.widgetFamily) private var family
    @Environment(\.showsWidgetContainerBackground) private var hasGround
    @Environment(\.widgetRenderingMode) private var mode
    @Environment(\.widgetContentMargins) private var margins

    var body: some View {
        let isBare = !hasGround || mode != .fullColor
        content(family, isBare).background {
            // A small widget has its picture only there.
            if isBare, family == .systemSmall {
                art(family).clipShape(ContainerRelativeShape())
                    .padding(EdgeInsets(top: -margins.top, leading: -margins.leading, bottom: -margins.bottom, trailing: -margins.trailing))
            }
        }
    }
}

private extension WidgetShown {
    /// For the gallery, before anything was watched.
    static var example: WidgetShown {
        let calendar = Calendar.current, today = calendar.startOfDay(for: Date())
        func day(_ number: Int) -> Date { calendar.date(byAdding: .day, value: number, to: today) ?? today }
        let names = [String(localized: "A series you like"), String(localized: "Tonight’s film"), String(localized: "Another series")]
        return WidgetShown(stock: WidgetStock(
            kept: names.enumerated().map { .init(id: "\($0)", type: "movie", name: $1, detail: nil, progress: [0.6, 0.3, 0.8][$0]) },
            coming: names.enumerated().map { .init(title: "\($0)", type: "series", name: $1, what: "E\($0 + 3)", day: day($0)) }))
    }
}

// MARK: Buttons in Control Center, on the Lock Screen and on the Action button

#if os(iOS)
@available(iOS 18.0, *)
struct GoOnControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "goOnControl", provider: GoOnName()) { name in
            ControlWidgetButton(action: GoOnIntent()) {
                Label { if let name { Text(name) } else { Text("Continue watching") } } icon: { Image(systemName: "play.fill") }
            }
        }
        .displayName("Continue watching")
        .description("Plays what you were last watching.")
    }
}

/// Of the film that it goes on with. `nil` where there is none, or where nobody can tell.
@available(iOS 18.0, *)
struct GoOnName: ControlValueProvider {
    var previewValue: String? { nil }

    func currentValue() async throws -> String? { WidgetDrawer().readStock()?.kept.first?.name }
}

@available(iOS 18.0, *)
struct SearchControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "searchControl") {
            ControlWidgetButton(action: SearchIntent()) { Label("Search PPlay", systemImage: "magnifyingglass") }
        }
        .displayName("Search PPlay")
    }
}

@available(iOS 18.0, *)
struct DownloadsControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "downloadsControl") {
            ControlWidgetButton(action: DownloadsIntent()) { Label("Downloads", systemImage: "arrow.down.circle") }
        }
        .displayName("PPlay’s downloads")
    }
}
#endif
