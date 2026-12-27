import SwiftUI

/// Everything over the film while the controls show.
struct PlayerControls<Routes: View, AtEnd: View>: View {
    let model: PlayerModel
    let companion: Companion
    let about: FilmAbout
    let layout: PlayerLayout
    /// Those in the row, in order.
    let buttons: [PlayerButton]
    @Binding var panel: PlayerPanel?
    @Binding var dragging: Bool
    /// When the viewer last did something.
    let touched: Date
    let touch: () -> Void
    let onClose: () -> Void
    /// For the buttons that open no panel.
    let act: (PlayerButton) -> Void
    /// In the top bar: buttons that the system draws, such as the one for AirPlay.
    @ViewBuilder let routes: Routes
    /// At the end of the dock, such as the Mac's volume.
    @ViewBuilder let atEnd: AtEnd
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        ZStack {
            // The sheet with the tracks brings its own shade, and the film shows through it. So nothing else is behind it.
            theme.scrim.gradient().mask { Rectangle().frame(height: shade) }
                .opacity(panel == .tracks ? 0 : 1).allowsHitTesting(false).accessibilityHidden(true)
            // They would show through a panel in the middle.
            if !dragging, panel != .tracks, panel?.showsFilm != false, !isAsking {
                MiddleButtons(model: model, layout: layout, touch: touch).position(x: layout.size.width / 2, y: isMiddleRaised ? layout.size.height * 0.28 : layout.middle)
                    // A part that repeats is played while its bar is open, so there these come before the tap that closes it.
                    .zIndex(panel == .moment ? 1 : 0)
            }
            FilmStrip(previews: companion.previews, chapters: model.chapters, layout: layout)
            // Below the bars, so that one tap on their buttons goes from one panel to the next.
            if let panel { BesidePanel(panel: panel) { self.panel = nil; touch() }.transition(.opacity) }
            Group {
                TopBar(model: model, sleep: companion.sleep, about: about, layout: layout, touched: touched, touch: touch, act: act,
                       onMore: { panel = panel == .more ? nil : .more; touch() }, onClose: onClose) { routes }
                    .opacity(isTopCovered || dragging ? 0 : 1)
                    .accessibilityHidden(isTopCovered || dragging)
                    .frame(maxHeight: .infinity, alignment: .top)
                Dock(model: model, previews: companion.previews, skipper: companion.skipper, sleep: companion.sleep, layout: layout, buttons: buttons,
                     panel: $panel, dragging: $dragging, touch: touch, act: act) { atEnd }
                    .opacity(isDockCovered ? 0 : 1)
                    .accessibilityHidden(isDockCovered)
                    .frame(maxHeight: .infinity, alignment: .bottom)
            }
        }
        .animation(Motion.quick(reduced: reducesMotion), value: panel)
        // Only the film, its pictures and the timeline are left while a finger looks for a place.
        .animation(Motion.quick(reduced: reducesMotion), value: dragging)
        // Larger letters would cover the film. A long press shows a button's name in large ones, and the panels grow freely.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private var shade: Double {
        SubtitleArea.shade(shape: model.turns % 2 == 0 ? model.shape : 1 / max(0.01, model.shape), in: layout.size, fills: model.choices.fills)
    }
    /// The question lies over them on an iPhone on its side, and has its own way on.
    private var isAsking: Bool { companion.isAsking && layout.panel == .wide }
    /// On an iPhone a panel covers most of the bars. On an iPad it is a card between them.
    private var isBehindPanel: Bool { panel.map { !$0.showsFilm } == true && layout.panel != .card }
    /// An iPhone has no room above the dock for the high bars, and its ends would stick out beside or below them. It would show through
    /// a panel.
    private var isDockCovered: Bool { panel == .tracks || isBehindPanel || layout.panel != .card && [.moment, .colours, .timing, .trial].contains(panel) }
    /// On an iPhone, the sheet with the tracks leaves so little that two ways to close would be too many.
    /// The same goes for every other panel there.
    private var isTopCovered: Bool { panel == .tracks && !layout.isBig || isBehindPanel }
    /// On an iPhone on its side these bars reach up to where the big buttons usually are.
    private var isMiddleRaised: Bool { [.moment, .colours].contains(panel) && layout.panel == .wide }
}

/// Everything that isn't in a panel or a bar. A tap closes the panel.
private struct BesidePanel: View {
    let panel: PlayerPanel
    let close: () -> Void

    var body: some View {
        Button(action: close) { Color.black.opacity(panel.showsFilm ? 0 : 0.4).contentShape(Rectangle()) }
            .buttonStyle(.plain)
            .ignoresSafeArea()
            .accessibilityLabel("Close")
    }
}
