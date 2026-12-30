import SwiftUI

/// Back, play and forward: only the icons, far apart, with a soft shadow so that they show over snow, sky and daylight.
struct MiddleButtons: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let touch: () -> Void
    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: layout.middleGap) {
            skip(-step, tr("Back \(count: step) seconds"), .skipback)
            play
            skip(step, tr("Forward \(count: step) seconds"), .skipforward)
        }
        .onFilm()
        // They are large already.
        .dynamicTypeSize(.large)
        .disabled(model.phase == .opening && !model.takesSkips)
    }

    private var play: some View {
        let (label, icon): (String, Icon) = model.phase == .ended ? (tr("Play again"), .refresh) : model.paused ? (tr("Play"), .play) : (tr("Pause"), .pause)
        return Button { model.togglePlay(); touch() } label: {
            IconView(icon, size: layout.isBig ? 60 : 50)
                // It changes while the button springs back from the finger, and would fade from one icon to the other.
                .transaction { $0.animation = nil }
                .frame(width: layout.play, height: layout.play)
                .contentShape(Rectangle())
        }
        .buttonStyle(PlainPress(pales: false))
        .accessibilityLabel(label)
        .helped(label)
    }

    private func skip(_ seconds: Int, _ label: String, _ icon: Icon) -> some View {
        SkipAround(seconds: seconds, icon: icon, size: layout.isBig ? 46 : 38, room: layout.skip) { model.skip(TimeInterval(seconds)); touch() }
            .accessibilityLabel(label)
            .helped(label)
    }
}

/// The arrow turns with every press, and the seconds fly out of it to the side that the film goes to. Quick presses add up.
private struct SkipAround: View {
    /// Below 0 for back.
    let seconds: Int
    let icon: Icon
    let size, room: Double
    let act: () -> Void
    @State private var presses = 0
    @State private var sum = 0
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private struct Turn {
        var angle = 0.0
        /// How far the seconds are on their way, and how much is seen of them.
        var way = 0.0, shown = 0.0
    }

    var body: some View {
        let side = Double(seconds.signum())
        Button {
            act()
            sum += seconds
            presses += 1
        } label: {
            KeyframeAnimator(initialValue: Turn(), trigger: presses) { turn in
                IconView(icon, size: size)
                    .rotationEffect(.degrees(reducesMotion ? 0 : turn.angle * side))
                    .overlay {
                        Text("\(abs(seconds))").font(theme.fixedFont(size * 12 / 34, .bold)).offset(y: size * 1.4 / 34).opacity(1 - turn.shown)
                    }
                    .overlay {
                        Text((side < 0 ? "−" : "+") + "\(abs(sum == 0 ? seconds : sum))").font(theme.fixedFont(size * 17 / 34, .bold)).monospacedDigit().fixedSize()
                            .offset(x: side * size * (reducesMotion ? 1.25 : 0.2 + 1.05 * turn.way))
                            .opacity(turn.shown)
                            .accessibilityHidden(true)
                    }
                    .frame(width: room, height: room)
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
        }
        .buttonStyle(.press)
        .task(id: presses) {
            try? await Task.sleep(for: .seconds(0.85))
            if !Task.isCancelled { sum = 0 }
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
