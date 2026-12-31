import SwiftUI

// What the player's controls are put together from.

/// Gives the player's whole area, from edge to edge, and the sizes that follow from it. Nothing around it may ignore the
/// safe area, or it can't tell what the clock and the camera take.
struct PlayerSpace<Content: View>: View {
    @ViewBuilder let content: (PlayerLayout) -> Content

    var body: some View {
        GeometryReader { area in
            let layout = PlayerLayout(area)
            content(layout)
                .frame(width: layout.size.width, height: layout.size.height)
                .ignoresSafeArea()
        }
    }
}

extension PlayerLayout {
    init(_ area: GeometryProxy) {
        let safe = area.safeAreaInsets
        self.init(size: CGSize(width: area.size.width + safe.leading + safe.trailing, height: area.size.height + safe.top + safe.bottom),
                  safe: Edges(top: safe.top, leading: safe.leading, bottom: safe.bottom, trailing: safe.trailing))
    }
}

extension Tone {
    /// Smaller words over a film.
    static let filmMuted = Tone("#DFE5E6")
}

/// An icon over the film.
struct FilmButton: View {
    let label: String
    let icon: Icon
    let layout: PlayerLayout
    let action: () -> Void

    init(_ label: String, _ icon: Icon, _ layout: PlayerLayout, action: @escaping () -> Void) {
        (self.label, self.icon, self.layout, self.action) = (label, icon, layout, action)
    }

    var body: some View {
        Button(action: action) { IconView(icon, size: layout.isBig ? 27 : 25).frame(minWidth: 46, minHeight: 46) }
            .buttonStyle(.bare)
            .accessibilityLabel(label)
            .accessibilityShowsLargeContentViewer { Text(label) }
            .helped(label)
    }
}

extension View {
    /// The words that a pointer gets when it rests on a button.
    @ViewBuilder func helped(_ text: String) -> some View {
        #if os(macOS)
        help(text)
        #else
        self
        #endif
    }
}

extension Theme {
    /// Of the timeline.
    func knobShape(_ size: Double) -> RoundedRectangle { RoundedRectangle(cornerRadius: size / 2) }
}

/// Turns while the film is on its way. With Reduce Motion it stands still.
struct FilmRing: View {
    var size = 38.0, line = 4.0
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var turns = false

    var body: some View {
        ZStack {
            Circle().stroke(.white.opacity(0.25), lineWidth: line)
            Circle().trim(from: 0, to: 0.314)
                .stroke(theme.heroPlay, style: StrokeStyle(lineWidth: line, lineCap: .round))
                .rotationEffect(.degrees(turns ? 270 : -90))
                .animation(reducesMotion ? nil : .linear(duration: 1).repeatForever(autoreverses: false), value: turns)
        }
        .frame(width: size, height: size)
        .padding(4)
        .onAppear { if !reducesMotion { turns = true } }
        .accessibilityElement()
        .accessibilityLabel("Loading")
    }
}
