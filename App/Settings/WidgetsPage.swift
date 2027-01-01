import SwiftUI
import WidgetKit

/// The widgets as they look now, and how to put them on the Home Screen. No app can do that by itself.
struct WidgetsPage: View {
    let goBack: () -> Void
    @State private var shown = WidgetShown()
    @AppStorage(Spotlight.key) private var isInSpotlight = true
    @Environment(\.measures) private var measures
    private let feed = WidgetFeed.shared

    var body: some View {
        NamedPage(name: tr("Widgets and Spotlight"), goBack: goBack) {
            Card { ForEach(Array(steps.enumerated()), id: \.offset) { place, step in
                if place > 0 { Rule() }
                LineWords(name: step.0, note: step.1)
                    .lettering(16, .medium)
                    .padding(.horizontal, 14).padding(.vertical, 11)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } }
            Remark(tr("They show what you are watching and what comes out next. A tap continues the film or opens the series."))
            VStack(spacing: 16) {
                HStack(spacing: 16) {
                    preview(.systemSmall) { ContinueWidgetView(shown: shown, family: .systemSmall) } background: { ContinueWidgetBackground(shown: shown, family: .systemSmall) }
                    preview(.systemSmall) { ComingWidgetView(shown: shown, family: .systemSmall) } background: { ComingWidgetBackground(shown: shown, family: .systemSmall) }
                }
                preview(.systemMedium) { ContinueWidgetView(shown: shown, family: .systemMedium) }
                preview(.systemMedium) { ComingWidgetView(shown: shown, family: .systemMedium) }
                preview(.systemLarge) { ContinueWidgetView(shown: shown, family: .systemLarge) }
            }
            .frame(maxWidth: .infinity)
            .padding(.horizontal, measures.margin)
            HomeSection(name: "Spotlight") {
                Card {
                    Toggle(isOn: $isInSpotlight) {
                        LineWords(name: tr("Your titles in Spotlight"), note: tr("Your library and what you’re watching, in the search of this device"))
                    }
                    .toggleStyle(SwitchLook())
                }
            }
        }
        .task(id: feed.brought) {
            // Not before there is something, or they would jump.
            shown = await Task.detached(priority: .userInitiated) { WidgetShown(from: WidgetDrawer()) { $0.kept.flatMap { [$0.wide, $0.poster] } + $0.coming.flatMap { [$0.poster, $0.large] } } }.value
        }
    }

    private var steps: [(String, String)] {
        #if os(macOS)
        [(tr("On the desktop"), tr("Right-click the desktop, choose Edit Widgets, and look for PPlay.")),
         (tr("In Notification Centre"), tr("Click the clock, then Edit Widgets at the bottom."))]
        #else
        [(tr("On the Home Screen"), tr("Touch and hold an empty place, tap Edit, Add Widget, and look for PPlay.")),
         (tr("On the Lock Screen"), tr("Touch and hold it, tap Customise, and then the room below the clock.")),
         (tr("In Control Centre"), tr("Open it, tap the plus at the top, Add a Control, and look for PPlay. Needs iOS 18 or later."))]
        #endif
    }

    private func preview(_ family: WidgetFamily, @ViewBuilder content: () -> some View, @ViewBuilder background: () -> some View) -> some View {
        let size = switch family {
        case .systemSmall: CGSize(width: 155, height: 155)
        case .systemMedium: CGSize(width: 326, height: 155)
        default: CGSize(width: 326, height: 342)
        }
        return content()
            .padding(16)
            .frame(width: size.width, height: size.height)
            .background { background() }
            .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
            .allowsHitTesting(false)
            // Widgets don't grow without end either.
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private func preview(_ family: WidgetFamily, @ViewBuilder content: () -> some View) -> some View {
        preview(family, content: content) { Color(widget: shown.colours.background).overlay { RoundedRectangle(cornerRadius: 22, style: .continuous).strokeBorder(.gray.opacity(0.25)) } }
    }
}
