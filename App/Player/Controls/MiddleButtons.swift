import SwiftUI

/// Back, play and forward: only the icons, each with a soft round shadow behind it, so that
/// they show over snow, sky and daylight.
struct MiddleButtons: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let touch: () -> Void
    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: layout.middleGap) {
            skip(-step, "Back \(step) seconds", .skipback)
            play
            skip(step, "Forward \(step) seconds", .skipforward)
        }
        .foregroundStyle(.white)
        // They are large already.
        .dynamicTypeSize(.large)
        .disabled(model.phase == .opening)
    }

    private var play: some View {
        let (label, icon): (String, Icon) = model.phase == .ended ? ("Play again", .refresh) : model.paused ? ("Play", .play) : ("Pause", .pause)
        return Button { model.togglePlay(); touch() } label: {
            IconView(icon, size: layout.isBig ? 60 : 50)
                .frame(width: layout.play, height: layout.play)
                .background { RoundShadow(size: layout.play) }
                .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityLabel(label)
        .helped(label)
    }

    private func skip(_ seconds: Int, _ label: String, _ icon: Icon) -> some View {
        let size = layout.isBig ? 46.0 : 38
        return Button { model.skip(TimeInterval(seconds)); touch() } label: {
            IconView(icon, size: size)
                .overlay { Text("\(step)").font(theme.fixedFont(size * 12 / 34, .bold)).offset(y: size * 1.4 / 34) }
                .frame(width: layout.skip, height: layout.skip)
                .background { RoundShadow(size: layout.skip) }
                .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityLabel(label)
        .helped(label)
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

/// Dark in the middle and gone at its edge, so it never looks like a button of its own.
struct RoundShadow: View {
    let size: Double

    var body: some View {
        RadialGradient(stops: [.init(color: .black.opacity(0.62), location: 0), .init(color: .black.opacity(0.55), location: 0.45),
                               .init(color: .black.opacity(0.2), location: 0.78), .init(color: .clear, location: 1)],
                       center: .center, startRadius: 0, endRadius: size / 2)
            .frame(width: size, height: size)
    }
}
