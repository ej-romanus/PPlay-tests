import SwiftUI

/// Everything over the film while the controls show. The shade behind it is the picture's own, see `FilmShade`.
struct PlayerControls<Routes: View, AtEnd: View>: View {
    let model: PlayerModel
    let companion: Companion
    let fingers: Fingers
    let about: FilmAbout
    let layout: PlayerLayout
    let showsMiddle: Bool
    /// Those in the row, in order.
    let buttons: [PlayerButton]
    @Binding var panel: PlayerPanel?
    @Binding var dragging: Bool
    /// When the viewer last did something.
    let touched: Date
    let touch: () -> Void
    /// For a tap on what the film is, such as "4K".
    let onLabels: () -> Void
    let onClose: () -> Void
    /// For the buttons that open no panel.
    let act: (PlayerButton) -> Void
    /// The same for one that is held.
    let hold: (PlayerButton) -> Void
    /// In the top bar: buttons that the system draws, such as the one for AirPlay.
    @ViewBuilder let routes: Routes
    /// At the end of the dock, such as the Mac's volume.
    @ViewBuilder let atEnd: AtEnd
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        ZStack {
            if showsMiddle {
                MiddleButtons(model: model, fingers: fingers, layout: layout, touch: touch)
                    .position(x: layout.size.width / 2, y: isMiddleRaised ? layout.size.height * 0.28 : layout.middle)
                    // A part that repeats is played while its bar is open, so there these come before the tap that closes it.
                    .zIndex(panel == .moment ? 1 : 0)
            }
            FilmStrip(previews: companion.previews, chapters: model.chapters, shape: model.shape, layout: layout)
            // Below the bars, so that one tap on their buttons goes from one panel to the next.
            if panel != nil { BesidePanel { self.panel = nil; touch() }.transition(.fade) }
            Group {
                TopBar(model: model, sleep: companion.sleep, about: about, layout: layout, touched: touched, touch: touch, act: act,
                       onMore: { panel = panel == .more ? nil : .more; touch() }, onLabels: onLabels, onClose: onClose) { routes }
                    .animation(Motion.fade) { $0.opacity(isTopCovered || dragging ? 0 : 1) }
                    .accessibilityHidden(isTopCovered || dragging)
                    .frame(maxHeight: .infinity, alignment: .top)
                Dock(model: model, fingers: fingers, previews: companion.previews, skipper: companion.skipper, sleep: companion.sleep, layout: layout, buttons: buttons,
                     panel: $panel, dragging: $dragging, touch: touch, act: act, hold: hold,
                     nextName: companion.showing?.nextName ?? PlayerButton.next.name) { atEnd }
                    .animation(Motion.fade) { $0.opacity(isDockCovered ? 0 : 1) }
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

    /// A card stands between the bars where there is room for that. A sheet has the film above it, which moves up to where the bar at the top is.
    private var isBehindPanel: Bool { panel.map { !$0.isBar && $0 != .tracks } == true && !(layout.panel == .card && layout.cardLeavesBars) || panel == .sleep && !layout.isBig }
    /// An iPhone has no room above the dock for the high bars, and its ends would stick out beside or below them. It would show through
    /// a panel.
    private var isDockCovered: Bool { panel == .tracks || isBehindPanel || !layout.isBig && [.moment, .colours, .glow, .timing, .trial].contains(panel) }
    /// Where the sheet with the tracks leaves little, two ways to close would be too many.
    private var isTopCovered: Bool { panel == .tracks && !layout.tracksLeaveSubtitles || isBehindPanel }
    /// On an iPhone on its side these bars reach up to where the big buttons usually are. On an iPad the subtitles above them do.
    private var isMiddleRaised: Bool { [.moment, .colours].contains(panel) && !layout.isCompact }
}

/// Everything that isn't in a panel or a bar. A tap closes the panel. The film stays as bright as it is, because most panels change something in it.
private struct BesidePanel: View {
    let close: () -> Void

    var body: some View {
        Button(action: close) { Color.clear.contentShape(Rectangle()) }
            .buttonStyle(.plain)
            .ignoresSafeArea()
            .accessibilityLabel("Close")
    }
}
