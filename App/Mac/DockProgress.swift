#if os(macOS)
import AppKit
import Observation

/// How far the downloads are, on PPlay's icon in the Dock.
@MainActor
final class DockProgress {
    static let shared = DockProgress()

    private var shown: Double?

    func start() {
        let share = withObservationTracking { Self.share(of: Downloads.shared.items) } onChange: {
            Task { @MainActor in
                // It changes every second. The icon needn't.
                try? await Task.sleep(for: .seconds(2))
                DockProgress.shared.start()
            }
        }
        show(share)
    }

    /// Of all that run now, in hundredths. `nil` when none does or no size is known.
    nonisolated static func share(of items: [Download]) -> Double? {
        let running = items.filter { $0.state == .running && ($0.size ?? 0) > 0 }
        let size = running.reduce(0) { $0 + Double($1.size ?? 0) }
        guard size > 0 else { return nil }
        return min(1, (running.reduce(0) { $0 + Double($1.bytes) } / size * 100).rounded() / 100)
    }

    private func show(_ share: Double?) {
        guard share != shown else { return }
        shown = share
        let tile = NSApp.dockTile
        if let share {
            let view = tile.contentView as? Tile ?? Tile()
            view.share = share
            tile.contentView = view
        } else { tile.contentView = nil }
        tile.display()
    }

    private final class Tile: NSView {
        var share = 0.0

        override func draw(_ dirtyRect: NSRect) {
            NSApp.applicationIconImage.draw(in: bounds)
            let bar = NSRect(x: bounds.width * 0.14, y: bounds.height * 0.16, width: bounds.width * 0.72, height: bounds.height * 0.085)
            draw(bar, NSColor.black.withAlphaComponent(0.65))
            var done = bar.insetBy(dx: 1.5, dy: 1.5)
            done.size.width = max(done.height, done.width * share)
            draw(done, .white)
        }

        private func draw(_ bar: NSRect, _ color: NSColor) {
            color.setFill()
            NSBezierPath(roundedRect: bar, xRadius: bar.height / 2, yRadius: bar.height / 2).fill()
        }
    }
}
#endif
