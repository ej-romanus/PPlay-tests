#if os(macOS)
import SwiftUI

/// The film in a window of its own, above those of every app and on every desktop. PPlay's main window is free
/// meanwhile, to look for the next film. Apple's Picture in Picture could show neither our subtitles nor what mpv draws.
final class SmallWindowPanel: NSPanel {
    convenience init(model: PlayerModel, near window: NSWindow?, back: @escaping () -> Void, close: @escaping () -> Void) {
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
        contentView = Host(rootView: SmallPlayer(model: model, back: back, close: close))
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
    let back: () -> Void
    let close: () -> Void
    @State private var hovers = false
    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep

    private var hasFailed: Bool { if case .failed = model.phase { true } else { false } }

    var body: some View {
        ZStack {
            PlayerSurface(picture: model.picture)
            Handle(hovers: $hovers, onDoubleClick: back)
            if hasFailed {
                Image(systemName: "exclamationmark.triangle").font(.largeTitle).accessibilityLabel("The film stopped")
            } else if !model.showing || model.buffering {
                ProgressView().accessibilityLabel("Loading")
            }
            if hovers || hasFailed || model.phase == .ended || Device.readsScreenAloud { controls.transition(.opacity) }
        }
        .animation(.easeOut(duration: 0.15), value: hovers)
        .ignoresSafeArea()
        .environment(\.colorScheme, .dark)
    }

    private var controls: some View {
        VStack {
            HStack {
                button("xmark", tr("Close film"), action: close)
                Spacer()
                button("pip.exit", tr("Back to the main window"), action: back)
            }
            Spacer()
            if !hasFailed {
                HStack(spacing: 24) {
                    button("gobackward.\(step)", tr("Back \(count: step) seconds")) { model.onTouch?(); model.skip(-TimeInterval(step)) }
                    button(model.phase == .ended ? "arrow.counterclockwise" : model.paused ? "play.fill" : "pause.fill",
                           model.phase == .ended ? tr("Play again") : model.paused ? tr("Play") : tr("Pause"), size: .title) { model.onTouch?(); model.togglePlay() }
                    button("goforward.\(step)", tr("Forward \(count: step) seconds")) { model.onTouch?(); model.skip(TimeInterval(step)) }
                }
                .disabled(model.phase == .opening)
                Spacer()
            }
        }
        .padding(8)
        .foregroundStyle(.white)
        .background { Color.black.opacity(0.4).allowsHitTesting(false) }
        .buttonStyle(.plain)
    }

    private func button(_ symbol: String, _ label: String, size: Font = .title3, action: @escaping () -> Void) -> some View {
        Button(action: action) { Image(systemName: symbol).font(size).frame(width: 36, height: 36).contentShape(Rectangle()) }
            .accessibilityLabel(label)
            .help(label)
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
