import SwiftUI

/// Back, play and forward: only the icons, far apart, with a soft shadow so that they show over snow, sky and daylight.
struct MiddleButtons: View {
    let model: PlayerModel
    let fingers: Fingers
    let layout: PlayerLayout
    let touch: () -> Void
    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: layout.middleGap) {
            skip(-1, tr("Back \(count: step) seconds"))
            play
            skip(1, tr("Forward \(count: step) seconds"))
        }
        .onFilm()
        // They are large already.
        .dynamicTypeSize(.large)
        .disabled(model.phase == .opening && !model.takesSkips)
    }

    private var play: some View {
        let (label, icon): (String, Icon) = model.phase == .ended ? (tr("Play again"), .refresh) : model.paused ? (tr("Play"), .play) : (tr("Pause"), .pause)
        // A pause sign would say that it plays.
        let waits = model.phase != .ended && !model.paused && (model.buffering || !model.showing)
        return Button { model.togglePlay(); touch() } label: {
            ZStack {
                if waits { FilmRing(size: layout.isBig ? 56 : 46, line: 5).accessibilityHidden(true) } else { IconView(icon, size: layout.isBig ? 60 : 50) }
            }
            // It changes while the button springs back from the finger, and would fade from one icon to the other.
            .transaction { $0.animation = nil }
            .frame(width: layout.play, height: layout.play)
            .contentShape(Rectangle())
        }
        .buttonStyle(PlainPress(pales: false, grows: 1.1))
        .accessibilityLabel(label)
        .accessibilityValue(waits ? tr("Loading") : "")
        .helped(label)
    }

    private func skip(_ way: Int, _ label: String) -> some View {
        Button { fingers.skip(way, feels: false); touch() } label: { SkipArrow(way: way, fingers: fingers, layout: layout) }
            .buttonStyle(.bare)
            .accessibilityLabel(label)
            .helped(label)
    }
}

/// The one sign for a skip, whether a button, a tap, a key or a wheel did it. The arrow turns with every skip, and the seconds fly out of it
/// to the side that the film goes to. Quick ones add up.
struct SkipArrow: View {
    /// 1 for forward, -1 for back.
    let way: Int
    let fingers: Fingers
    let layout: PlayerLayout
    /// `nil` for the player's own.
    var size: Double?
    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep
    @State private var turns = 0
    /// Kept while it fades, when the skip is over.
    @State private var sum = 0
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private struct Turn {
        var angle = 0.0
        /// How far the seconds are on their way, and how much is seen of them.
        var way = 0.0, shown = 0.0
    }

    var body: some View {
        let side = Double(way), size = size ?? (layout.isBig ? 46.0 : 38.0)
        KeyframeAnimator(initialValue: Turn(), trigger: turns) { turn in
            IconView(way < 0 ? .skipback : .skipforward, size: size)
                .rotationEffect(.degrees(reducesMotion ? 0 : turn.angle * side))
                .overlay {
                    Text("\(step)").font(theme.fixedFont(size * 12 / 34, .bold)).offset(y: size * 1.4 / 34).opacity(1 - turn.shown)
                }
                .overlay {
                    Text((way < 0 ? "−" : "+") + "\(abs(sum))").font(theme.fixedFont(size * 17 / 34, .bold)).monospacedDigit().fixedSize()
                        .offset(x: side * size * (reducesMotion ? 1.25 : 0.2 + 1.05 * turn.way))
                        .opacity(turn.shown)
                        .accessibilityHidden(true)
                }
                .frame(width: self.size.map { $0 + 14 } ?? layout.skip, height: self.size.map { $0 + 14 } ?? layout.skip)
                .contentShape(Rectangle())
        } keyframes: { _ in
            KeyframeTrack(\.angle) {
                CubicKeyframe(55, duration: 0.13)
                SpringKeyframe(0, duration: 0.5, spring: .snappy)
            }
            KeyframeTrack(\.way) {
                CubicKeyframe(1, duration: 0.26)
                LinearKeyframe(1, duration: 0.55)
            }
            KeyframeTrack(\.shown) {
                LinearKeyframe(1, duration: 0.09)
                LinearKeyframe(1, duration: 0.52)
                LinearKeyframe(0, duration: 0.2)
            }
        }
        // Where it only comes because of a skip, it turns as it comes.
        .onChange(of: fingers.skipped(way), initial: true) { _, skipped in
            guard let skipped else { return }
            sum = skipped
            turns += 1
        }
    }
}

extension View {
    /// For words and icons that stand on the film by themselves: white, without a box, and with a small soft shadow so that
    /// they show over snow and daylight.
    func onFilm() -> some View {
        foregroundStyle(.white)
            .shadow(color: .black.opacity(0.9), radius: 1)
            .shadow(color: .black.opacity(0.6), radius: 4, y: 1)
    }
}
