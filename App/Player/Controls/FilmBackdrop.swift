import SwiftUI

/// The film's artwork under a dark shade, for while there is no picture, with the way out and something in the middle.
struct FilmBackdrop<Content: View>: View {
    let about: FilmAbout
    let onClose: () -> Void
    @ViewBuilder let content: Content
    /// Nothing is where the wide artwork should be, so the poster takes its place.
    @State private var lacksArt = false

    var body: some View {
        PlayerSpace { layout in
            ZStack(alignment: .topTrailing) {
                Color.black
                if let art = lacksArt ? about.poster : about.art ?? about.poster {
                    Drifting(art: art) { Artwork(address: art, size: layout.size) { lacksArt = true } }
                }
                LinearGradient(colors: [.black.opacity(0.56), .black.opacity(0.66), .black.opacity(0.84)], startPoint: .top, endPoint: .bottom)
                ViewThatFits(in: .vertical) {
                    middle
                    ScrollView { middle }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(.horizontal, layout.side)
                .padding(.vertical, layout.top + 50)
                FilmButton(tr("Close"), .close, layout, action: onClose)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .padding(.trailing, layout.side - 6)
                    .padding(.top, layout.top)
                    .accessibilitySortPriority(1)
            }
            .foregroundStyle(.white)
        }
    }

    private var middle: some View {
        VStack(spacing: 14) { content }
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
    }
}

/// Comes closer very slowly, so that a wait doesn't look like a standstill. From the search for a source to the first picture there are
/// several of these after each other, and each goes on where the last one was.
private struct Drifting<Content: View>: View {
    let art: URL
    @ViewBuilder let content: Content
    @State private var scale = 1.0
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private static var length: TimeInterval { 24 }
    private static var farthest: Double { 1.08 }

    var body: some View {
        content
            .scaleEffect(reducesMotion ? 1 : scale)
            .onAppear {
                let left = Self.length - DriftStart.passed(art)
                guard !reducesMotion, left > 0 else { return scale = Self.farthest }
                scale = Self.farthest - (Self.farthest - 1) * left / Self.length
                withAnimation(.linear(duration: left)) { scale = Self.farthest }
            }
    }
}

/// When the artwork that is up began to move.
@MainActor private enum DriftStart {
    private static var last: (art: URL, began: TimeInterval, seen: TimeInterval)?

    static func passed(_ art: URL) -> TimeInterval {
        let now = ProcessInfo.processInfo.systemUptime
        // The same film opened again some time later begins anew.
        if let last, last.art == art, now - last.seen < 60 {
            self.last?.seen = now
            return now - last.began
        }
        last = (art, now, now)
        return 0
    }
}
