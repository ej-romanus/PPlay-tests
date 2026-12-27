#if os(macOS)
import SwiftUI

/// What the player does only on the Mac: it follows the pointer, hides the window's buttons along with its own, and
/// hands the film to the small window.
struct MacPlayer: ViewModifier {
    let model: PlayerModel
    @Binding var showsControls: Bool
    let focused: FocusState<Bool>.Binding
    let touch: () -> Void
    let close: () -> Void

    @State private var small: SmallWindowPanel?
    @State private var pointer: CGPoint?
    @State private var heard = Date.distantPast

    private var isAside: Bool { model.smallWindow == .open }

    func body(content: Content) -> some View {
        content
            .opacity(isAside ? 0 : 1)
            .disabled(isAside)
            .allowsHitTesting(!isAside)
            .accessibilityHidden(isAside)
            .onContinuousHover(perform: follow)
            .onChange(of: showsControls) {
                if !showsControls, !isAside, pointer != nil, MainWindow.shared.window?.isKeyWindow == true { NSCursor.setHiddenUntilMouseMoves(true) }
                showWindowButtons()
            }
            .onChange(of: isAside) { isAside ? moveOut() : moveIn() }
            .onChange(of: model.choosesVideo) { if model.choosesVideo, isAside { back() } }
            .onChange(of: model.shape) { small?.fit(model.shape) }
            // The controls stay while a menu is open, and count again from then on.
            .onReceive(NotificationCenter.default.publisher(for: NSMenu.didEndTrackingNotification)) { _ in if !isAside { wake() } }
            .onChange(of: model.phase) { showWindowButtons() }
            .onAppear {
                PlayingNow.shared.touch = wake
                PlayingNow.shared.close = close
            }
            .onDisappear {
                PlayingNow.shared.closes(model)
                small?.close()
                small = nil
                showWindowButtons(always: true)
            }
            .onReceive(NotificationCenter.default.publisher(for: NSWindow.willCloseNotification)) {
                if let closing = $0.object as? NSWindow, closing === MainWindow.shared.window { close() }
            }
    }

    // MARK: The pointer

    private func follow(_ phase: HoverPhase) {
        guard case .active(let place) = phase else {
            pointer = nil
            return
        }
        // Views that come and go below a still pointer count as movement too.
        let last = pointer
        pointer = place
        guard let last, hypot(place.x - last.x, place.y - last.y) > 1 else { return }
        // It moves with every frame, and each time would draw the screen again.
        if !showsControls || Date().timeIntervalSince(heard) > 0.5 { wake() }
    }

    private func wake() {
        heard = Date()
        if !showsControls { withAnimation(.easeOut(duration: 0.2)) { showsControls = true } }
        touch()
    }

    /// Close, minimise and zoom. In full screen the system hides them itself.
    private func showWindowButtons(always: Bool = false) {
        let isBare = !always && !isAside && !showsControls && model.phase == .ready
        for kind in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
            MainWindow.shared.window?.standardWindowButton(kind)?.animator().alphaValue = isBare ? 0 : 1
        }
    }

    // MARK: The small window

    private func moveOut() {
        showsControls = false
        showWindowButtons(always: true)
        let panel = SmallWindowPanel(model: model, near: MainWindow.shared.window, back: back, close: close)
        panel.orderFrontRegardless()
        small = panel
    }

    private func back() {
        model.toggleSmallWindow()
        MainWindow.shared.window?.makeKeyAndOrderFront(nil)
        // The system may keep another app active, but the film has to be where it can be seen.
        MainWindow.shared.window?.orderFrontRegardless()
        NSApp.activate()
    }

    private func moveIn() {
        small?.close()
        small = nil
        focused.wrappedValue = true
        wake()
    }
}

/// The film's volume, next to the other controls.
struct VolumeControl: View {
    let model: PlayerModel
    let touch: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let volume = model.choices.volume
        HStack(spacing: 4) {
            Button { Volume.toggleMute(for: model); touch() } label: {
                Image(systemName: volume == 0 ? "speaker.slash.fill" : "speaker.wave.3.fill", variableValue: volume)
                    .font(.title3).frame(width: 44, height: 44).contentShape(Rectangle())
            }
            .accessibilityLabel(volume == 0 ? "Unmute" : "Mute")
            Slider(value: Binding(get: { volume }, set: { Volume.set($0, for: model); touch() }))
                .controlSize(.small).tint(theme.dockAccent.color).frame(width: 90).accessibilityLabel("Volume")
        }
    }
}

/// A click anywhere on the picture. The first of two would pause the film for a moment, so it waits a little. That is
/// shorter than the system gives a double click, or every pause would feel slow.
struct ClickArea: View {
    let onClick: () -> Void
    let onDoubleClick: () -> Void
    @State private var click: Task<Void, Never>?
    @State private var acted = false

    var body: some View {
        Color.clear.contentShape(Rectangle()).onTapGesture { clicked(NSApp.currentEvent?.clickCount ?? 1) }
    }

    private func clicked(_ count: Int) {
        click?.cancel()
        if count == 2 {
            if acted { onClick() }      // takes the first one back
            onDoubleClick()
        }
        acted = false
        guard count == 1 else { return }
        click = Task {
            try? await Task.sleep(for: .milliseconds(220))
            guard !Task.isCancelled else { return }
            acted = true
            onClick()
        }
    }
}

struct FullScreenButton: View {
    var body: some View {
        let fills = MainWindow.shared.fillsScreen
        Button { MainWindow.shared.toggleFullScreen() } label: {
            Image(systemName: fills ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right")
                .font(.system(size: 19, weight: .medium)).foregroundStyle(.white).frame(width: 46, height: 46).contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityLabel(fills ? "Leave full screen" : "Full screen")
        .help(fills ? "Leave full screen" : "Full screen")
    }
}
#endif
