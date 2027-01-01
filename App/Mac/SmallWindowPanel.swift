#if os(macOS)
import SwiftUI

/// The film in a window of its own, above those of every app and on every desktop. PPlay's main window is free
/// meanwhile, to look for the next film. Apple's Picture in Picture could show neither our subtitles nor what mpv draws.
final class SmallWindowPanel: NSPanel {
    convenience init(model: PlayerModel, companion: Companion? = nil, fingers: Fingers? = nil, near window: NSWindow?, back: @escaping () -> Void, close: @escaping () -> Void) {
        self.init(contentRect: NSRect(x: 0, y: 0, width: 480, height: 270), styleMask: [.titled, .resizable, .fullSizeContentView, .nonactivatingPanel],
                  backing: .buffered, defer: false)
        title = model.item.title
        titleVisibility = .hidden
        titlebarAppearsTransparent = true
        for kind in [ButtonType.closeButton, .miniaturizeButton, .zoomButton] { standardWindowButton(kind)?.isHidden = true }
        level = .floating
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        hidesOnDeactivate = false
        becomesKeyOnlyIfNeeded = true
        isReleasedWhenClosed = false
        backgroundColor = .black
        minSize = NSSize(width: 240, height: 100)
        contentView = Host(rootView: SmallPlayer(model: model, companion: companion, fingers: fingers, back: back, close: close))
        // Tests don't move the viewer's.
        if Device.isTesting || !setFrameUsingName("SmallWindow"), let space = (window?.screen ?? .main)?.visibleFrame {
            setFrameOrigin(NSPoint(x: space.maxX - frame.width - 20, y: space.minY + 20))
        }
        if Device.isTesting { alphaValue = 0 }      // nobody sees it before the test has put it aside
        else { setFrameAutosaveName("SmallWindow") }
        fit(model.shape)
    }

    /// Takes the shape of the film, as wide as it was.
    func fit(_ shape: Double) {
        guard shape > 0.2, shape < 5 else { return }
        contentAspectRatio = NSSize(width: shape * 1000, height: 1000)
        setFrame(NSRect(origin: frame.origin, size: NSSize(width: frame.width, height: (frame.width / shape).rounded())), display: true)
    }

    /// Its buttons work with the first click, although another app is in front.
    private final class Host: NSHostingView<SmallPlayer> {
        override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    }
}

struct SmallPlayer: View {
    let model: PlayerModel
    var companion: Companion?
    var fingers: Fingers?
    let back: () -> Void
    let close: () -> Void
    @State private var hovers = false
    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private var hasFailed: Bool { if case .failed = model.phase { true } else { false } }
    private var showsControls: Bool { hovers || hasFailed || model.phase == .ended || Device.readsScreenAloud }

    var body: some View {
        GeometryReader { area in
            ZStack {
                PlayerSurface(picture: model.picture)
                Handle(hovers: $hovers, onDoubleClick: back)
                if hasFailed {
                    Image(systemName: "exclamationmark.triangle").font(.largeTitle).accessibilityLabel("Playback stopped")
                } else if !model.showing || model.buffering {
                    ProgressView().accessibilityLabel("Loading")
                }
                if showsControls { controls(area.size).transition(.opacity) }
                if let companion, !hasFailed {
                    SmallOffer(companion: companion, hovers: hovers, size: area.size, bottom: showsControls ? 30 : 10) {
                        // The next one opens where it can be seen.
                        back()
                        companion.playNext()
                    }
                }
            }
        }
        .animation(reducesMotion ? nil : .easeOut(duration: 0.15), value: showsControls)
        .ignoresSafeArea()
        .environment(\.theme, Look.shared.theme().onFilm)
        .environment(\.colorScheme, .dark)
        .dynamicTypeSize(.large)
    }

    private func controls(_ size: CGSize) -> some View {
        ZStack {
            VStack(spacing: 0) {
                LinearGradient(colors: [.black.opacity(0.55), .clear], startPoint: .top, endPoint: .bottom).frame(height: 56)
                Spacer(minLength: 0)
                LinearGradient(colors: [.clear, .black.opacity(0.55)], startPoint: .top, endPoint: .bottom).frame(height: 64)
            }
            .allowsHitTesting(false)
            if !hasFailed { middle(size).disabled(model.phase == .opening) }
            HStack {
                button(.close, tr("Close film"), size: 20, action: close)
                Spacer()
                button(.pip, tr("Back to the main window"), size: 20, action: back)
            }
            .padding(6)
            .frame(maxHeight: .infinity, alignment: .top)
            if !hasFailed, size.width >= 280 {
                SmallTimeline(model: model, width: size.width - 24).padding(.bottom, 3).frame(maxHeight: .infinity, alignment: .bottom)
            }
        }
        .onFilm()
        .buttonStyle(.plain)
    }

    private func middle(_ size: CGSize) -> some View {
        HStack(spacing: 22) {
            if size.width >= 320, size.height >= 130 { skip(-1, tr("Back \(count: step) seconds"), size) }
            button(model.phase == .ended ? .refresh : model.paused ? .play : .pause,
                   model.phase == .ended ? tr("Play again") : model.paused ? tr("Play") : tr("Pause"), size: 30) { model.togglePlay() }
                // It would fade from one icon to the other.
                .transaction { $0.animation = nil }
            if size.width >= 320, size.height >= 130 { skip(1, tr("Forward \(count: step) seconds"), size) }
        }
    }

    @ViewBuilder private func skip(_ way: Int, _ label: String, _ size: CGSize) -> some View {
        if let fingers {
            Button { model.onTouch?(); fingers.skip(way, feels: false) } label: { SkipArrow(way: way, fingers: fingers, layout: PlayerLayout(size: size), size: 26) }
                .accessibilityLabel(label)
                .help(label)
        }
    }

    private func button(_ icon: Icon, _ label: String, size: Double, action: @escaping () -> Void) -> some View {
        Button { model.onTouch?(); action() } label: { IconView(icon, size: size).frame(width: 36, height: 36).contentShape(Rectangle()) }
            .accessibilityLabel(label)
            .help(label)
    }
}

/// The one thing that can be done now: go on with the next episode, or skip a part. It reads the player's news by itself, several times a second.
private struct SmallOffer: View {
    let companion: Companion
    let hovers: Bool
    let size: CGSize
    let bottom: Double
    let playNext: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private var offer: (question: String?, words: String, act: () -> Void)? {
        let skipper = companion.skipper
        switch companion.upNext.card {
        case .asking: return (tr("Still watching?"), tr("Keep watching"), playNext)
        case .next(let seconds, _): return (nil, UpNextCard.words(seconds, companion.showing?.nextName ?? tr("Next episode")), playNext)
        case .over, nil: break
        }
        guard let part = skipper.offer, hovers || skipper.standsAlone else { return nil }
        return (nil, SkipButton.words(part, of: skipper), { companion.touched(); companion.skip() })
    }

    var body: some View {
        let offer = offer
        ZStack {
            if let offer {
                VStack(alignment: .trailing, spacing: 0) {
                    if let question = offer.question { Text(question).lettering(size.width < 300 ? 11 : 13, .medium) }
                    Button(action: offer.act) {
                        Text(offer.words).lettering(size.width < 300 ? 12 : 14, .bold).lineLimit(1).frame(minHeight: 32).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
                .onFilm()
                .transition(.opacity)
            }
        }
        .animation(reducesMotion ? nil : .easeOut(duration: 0.15), value: offer?.words)
        .padding(.horizontal, 12)
        .padding(.bottom, bottom)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
    }
}

/// How far the film is, and the way to another place in it.
private struct SmallTimeline: View {
    let model: PlayerModel
    let width: Double
    /// Where the pointer drags it to.
    @State private var target: TimeInterval?
    @State private var isNear = false
    @Environment(\.theme) private var theme

    var body: some View {
        let length = model.duration
        if length > 0 {
            let time = target ?? model.time, x = width * min(1, max(0, time / length))
            ZStack(alignment: .leading) {
                Capsule().fill(.white.opacity(0.3))
                Capsule().fill(theme.dockAccent).frame(width: max(3, x))
            }
            .frame(width: width, height: target != nil || isNear ? 5 : 3)
            .frame(height: 20)
            .contentShape(Rectangle())
            .overlay(alignment: .topLeading) {
                if target != nil {
                    Text(Clock.text(time)).lettering(13, .bold).monospacedDigit().fixedSize().frame(width: 60)
                        .offset(x: min(width - 60, max(0, x - 30)), y: -14)
                }
            }
            .onHover { isNear = $0 }
            .gesture(DragGesture(minimumDistance: 0)
                .onChanged { target = length * min(1, max(0, $0.location.x / width)) }
                .onEnded { _ in
                    if let target { model.seek(to: target) }
                    model.onTouch?()
                    target = nil
                })
            .accessibilityElement()
            .accessibilityLabel("Timeline")
            .accessibilityValue(Clock.text(time))
            .accessibilityAdjustableAction { model.seek(to: model.time + ($0 == .increment ? 30 : -30)) }
        }
    }
}

/// Moves the window from anywhere on the picture, and knows when the pointer is over it although another app is in front.
private struct Handle: NSViewRepresentable {
    @Binding var hovers: Bool
    let onDoubleClick: () -> Void

    final class Grip: NSView {
        var onHover: ((Bool) -> Void)?
        var onDoubleClick: (() -> Void)?

        override func updateTrackingAreas() {
            super.updateTrackingAreas()
            trackingAreas.forEach(removeTrackingArea)
            addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self))
        }

        override func mouseEntered(with event: NSEvent) { onHover?(true) }
        override func mouseExited(with event: NSEvent) { onHover?(false) }
        override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

        override func mouseDown(with event: NSEvent) {
            if event.clickCount == 2 { onDoubleClick?() } else { window?.performDrag(with: event) }
        }
    }

    func makeNSView(context: Context) -> Grip {
        let grip = Grip()
        grip.onHover = { hovers = $0 }
        grip.onDoubleClick = onDoubleClick
        return grip
    }

    func updateNSView(_ grip: Grip, context: Context) {}
}
#endif
