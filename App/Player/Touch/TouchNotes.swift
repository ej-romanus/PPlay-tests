import Accessibility
import SwiftUI

/// What a finger or a key is doing with the film, over the picture.
struct TouchNotes: View {
    let fingers: Fingers
    let model: PlayerModel
    let previews: Previews
    let layout: PlayerLayout
    let showsControls: Bool
    /// The large buttons, which show a skip themselves.
    let showsMiddle: Bool

    var body: some View {
        ZStack {
            switch fingers.shown {
            case .skipped(let seconds): if !showsMiddle { SkipNote(way: seconds.signum(), fingers: fingers, layout: layout).id(seconds.signum()) }
            case .moving(let from, let to):
                MoveNote(from: from, to: to, chapter: model.chapters.at(to)?.title ?? "", shape: model.shape, previews: previews, layout: layout)
                    .position(x: layout.size.width / 2, y: layout.middle)
            case .brightness(let level): Meter(name: tr("Brightness"), icon: .sun, level: level, past: fingers.past, isOnLeft: true, layout: layout)
            case .volume(let level): Meter(name: tr("Volume"), icon: level > 0 ? .sound : .soundoff, level: level, past: fingers.past, isOnLeft: false, layout: layout)
            case .fast(let stays):
                FilmTag(text: stays ? tr("2× stays on") : tr("2×. Slide up to keep it"), layout: layout, icon: .speed, showsControls: showsControls)
            // The large button shows it already.
            case .paused(let paused): if !showsControls { PauseNote(paused: paused).position(x: layout.size.width / 2, y: layout.middle).transition(.identity) }
            case .word(let word): FilmTag(text: word, layout: layout, showsControls: showsControls)
            case nil: EmptyView()
            }
        }
        .animation(Motion.fade, value: fingers.shown == nil)
        .allowsHitTesting(false)
        .onChange(of: fingers.shown) { previews.sweep = sweep }
        .onDisappear { previews.sweep = nil }
    }

    private var sweep: Scrub? {
        guard case .moving(let from, let to) = fingers.shown, from != to else { return nil }
        return Scrub(to: to, duration: model.duration)
    }
}

/// The menu's own button, where the menu has it, while the menu is away.
private struct SkipNote: View {
    let way: Int
    let fingers: Fingers
    let layout: PlayerLayout

    var body: some View {
        SkipArrow(way: way, fingers: fingers, layout: layout)
            .onFilm()
            .dynamicTypeSize(.large)
            .position(x: layout.skipPlace(way), y: layout.middle)
            .accessibilityHidden(true)
    }
}

/// Where letting go takes the film, with its picture above the words, so that those never move.
private struct MoveNote: View {
    let from, to: TimeInterval
    let chapter: String
    /// How wide the film is for its height.
    let shape: Double
    let previews: Previews
    let layout: PlayerLayout
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    /// `nil` where it would be too small to tell anything, on a very low screen.
    private var width: Double? {
        let usual = layout.isBig ? 268.0 : 208, high = PreviewPicture.height(width: usual, shape: shape)
        // Half the words, the gap, and the edge of the screen.
        let room = layout.middle - 48 - 10 - max(12, layout.safe.top)
        let width = min(usual, usual * room / high)
        return width >= 120 ? width : nil
    }

    var body: some View {
        let picture = from == to || previews.isOff ? nil : previews.current
        VStack(spacing: 2) {
            Text(Clock.text(to)).lettering(34, .bold)
            Text(from == to ? tr("Let go here to stay") : (to > from ? "+" : "−") + Clock.text(abs(to - from))).lettering(16, .semibold)
            if !chapter.isEmpty { Text(chapter).lettering(15, .medium).lineLimit(1) }
        }
        .monospacedDigit()
        .onFilm()
        .overlay(alignment: .top) {
            if let picture, let width {
                PreviewPicture(picture: picture, width: width, border: 2, shape: shape).fixedSize()
                    .alignmentGuide(.top) { $0[.bottom] + 10 }
                    .transition(.opacity)
            }
        }
        // Only the first one comes softly.
        .animation(Motion.quick(reduced: reducesMotion), value: picture == nil)
        .frame(maxWidth: 340)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityHidden(true)
    }
}

private struct Meter: View {
    let name: String
    let icon: Icon
    let level: Double
    /// How far the finger is past its end.
    let past: Double
    let isOnLeft: Bool
    let layout: PlayerLayout
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let height = min(176, layout.size.height * 0.45), shape = RoundedRectangle(cornerRadius: min(theme.corner, 5))
        VStack(spacing: 11) {
            ChangingIcon(icon, size: 27)
            ZStack(alignment: .bottom) {
                Rectangle().fill(.white.opacity(0.34))
                Rectangle().fill(theme.heroPlay).frame(height: height * level)
            }
            .frame(width: 10, height: height)
            .clipShape(shape)
            // Away from the end that the finger pushes against.
            .scaleEffect(y: reducesMotion ? 1 : 1 + Swipe.gives(past: past) / max(1, height), anchor: level > 0.5 ? .bottom : .top)
            Text(level, format: .percent.precision(.fractionLength(0))).lettering(15, .bold).monospacedDigit()
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .foregroundStyle(.white)
        .frame(width: 60)
        .padding(.horizontal, layout.side)
        .frame(maxHeight: .infinity)
        .background(alignment: .center) {
            LinearGradient(colors: [.black.opacity(0.7), .clear], startPoint: isOnLeft ? .leading : .trailing, endPoint: isOnLeft ? .trailing : .leading)
                .frame(width: 60 + layout.side * 2 + 100)
                .offset(x: isOnLeft ? 50 : -50)
        }
        .frame(maxWidth: .infinity, alignment: isOnLeft ? .leading : .trailing)
        .environment(\.layoutDirection, .leftToRight)
        .accessibilityElement()
        .accessibilityLabel(name)
        .accessibilityValue(level.formatted(.percent.precision(.fractionLength(0))))
    }
}

private struct PauseNote: View {
    let paused: Bool

    var body: some View {
        IconView(paused ? .pause : .play, size: 50)
            // It is there and gone at once, like the pause itself.
            .transaction { $0.animation = nil }
            .onFilm()
            .accessibilityHidden(true)
    }
}

/// Back to where the film was, for a few seconds after it was moved far.
struct ReturnButton: View {
    let fingers: Fingers
    let layout: PlayerLayout
    let showsControls: Bool
    let touch: () -> Void

    var body: some View {
        ZStack {
            if let place = fingers.cameFrom {
                Button { fingers.goBack(); touch() } label: {
                    HStack(spacing: 10) {
                        IconView(.back, size: 21)
                        Text(tr("Return to \(Clock.text(place))")).lettering(16, .bold).monospacedDigit().lineLimit(1)
                    }
                    .filmWords()
                }
                .buttonStyle(.bareWords)
                .transition(.opacity)
            }
        }
        .animation(Motion.fade, value: fingers.cameFrom)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.leading, layout.side)
        .padding(.bottom, showsControls ? layout.dockTop + 14 : layout.alone)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
    }
}

/// Back to the episode that was left in its middle, for whoever pressed Next by mistake.
struct WayBackButton: View {
    let companion: Companion
    let layout: PlayerLayout
    let showsControls: Bool
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let isHere = companion.wayBack == .alone || companion.wayBack == .withControls && showsControls
        ZStack {
            if isHere, let episode = companion.showing?.left?.episode {
                let words = tr("Back to \(episode.number ?? TitleWords.name(of: episode.covered()))")
                Button(action: companion.goBack) {
                    HStack(spacing: 10) {
                        IconView(.back, size: 21)
                        Text(words).lettering(16, .bold).lineLimit(1)
                    }
                    .filmWords()
                }
                .buttonStyle(.press)
                .transition(.opacity)
                .onAppear { AccessibilityNotification.Announcement(words).post() }
            }
        }
        .animation(Motion.quick(reduced: reducesMotion), value: isHere)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.leading, layout.side)
        .padding(.bottom, showsControls ? layout.dockTop + 14 : layout.alone)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
    }
}

/// The stream stalls, or is too slow, so there is another one to go to.
struct TroubleButton: View {
    let trouble: PlayerModel.Trouble
    let layout: PlayerLayout
    let showsControls: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 1) {
                Text(trouble == .slow ? tr("This source is too slow") : tr("This source keeps stalling")).lettering(14, .medium)
                Text(trouble == .slow ? tr("Try a smaller one") : tr("Try another one")).lettering(16, .bold)
            }
            .lineLimit(1)
            .filmWords()
        }
        .buttonStyle(.bareWords)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.leading, layout.side)
        .padding(.bottom, showsControls ? layout.dockTop + 14 : layout.alone)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
        .transition(.opacity)
        .onAppear { AccessibilityNotification.Announcement(trouble == .slow ? tr("This source is too slow") : tr("This source keeps stalling")).post() }
    }
}

/// All there is on a locked screen, for a moment after it was touched.
struct LockedScreen: View {
    let fingers: Fingers
    let layout: PlayerLayout
    @State private var isHeld = false
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private static let patience = 0.7

    var body: some View {
        ZStack {
            if fingers.showsUnlock {
                HStack(spacing: 10) {
                    IconView(.lock, size: 22)
                    Text("Hold to unlock").lettering(16, .bold).lineLimit(1)
                }
                .filmWords()
                .overlay(alignment: .leading) {
                    // It fills up while the finger holds.
                    GeometryReader { area in
                        Rectangle().fill(theme.accent).opacity(0.35).frame(width: isHeld ? area.size.width : 0)
                    }
                    .clipShape(.rect(cornerRadius: theme.corner))
                    .allowsHitTesting(false)
                }
                .scaleEffect(isHeld && !reducesMotion ? 0.97 : 1)
                .contentShape(Rectangle())
                .onLongPressGesture(minimumDuration: Self.patience, maximumDistance: 60, perform: fingers.unlock) { held in
                    withAnimation(.linear(duration: held ? Self.patience : 0.15)) { isHeld = held }
                    if held { fingers.keepsUnlock() } else { fingers.letsUnlockGo() }
                }
                .accessibilityElement()
                .accessibilityLabel("Unlock the screen")
                .accessibilityAddTraits(.isButton)
                .accessibilityAction(.default, fingers.unlock)
                .transition(.opacity)
            }
        }
        .animation(Motion.fade, value: fingers.showsUnlock)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.bottom, max(layout.isBig ? 60 : 30, layout.safe.bottom + 10))
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
    }
}

/// Watches the film's time while there is a loop, and only then.
struct LoopKeeper: View {
    let fingers: Fingers
    let model: PlayerModel

    var body: some View {
        if fingers.loop != nil {
            Color.clear.allowsHitTesting(false).accessibilityHidden(true).onChange(of: model.time) { fingers.plays(at: $1) }
        }
    }
}

extension View {
    /// The look of the buttons that stand on the film by themselves: only their words, with room for a finger around them.
    func filmWords() -> some View {
        onFilm()
            .padding(.horizontal, 8)
            .frame(minHeight: 50)
            .contentShape(Rectangle())
    }
}
