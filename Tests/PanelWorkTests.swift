import SwiftUI
import Testing
@testable import PPlay

/// The film's pictures go to the screen on the main thread, between everything else that is done there. So while a panel is open over a playing film,
/// what comes back every second has to be over quickly, or the film stutters.
@MainActor @Suite(.serialized) struct PanelWorkTests {
    /// The figures of the player change every second. Only the words that come from them may, not the whole panel.
    @Test func newFiguresLeaveMoreAsItIs() throws {
        let player = StandIn()
        let model = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A"), mpv: { player })
        model.start()
        defer { model.close() }
        player.say(.ready)
        let layout = PlayerLayout(size: CGSize(width: 1210, height: 834), safe: .init(top: 24, bottom: 20))
        let screen = try Screen(MorePanel(model: model, sleep: SleepTimer(), layout: layout, buttons: [], possible: Set(PlayerButton.allCases), open: .constant(nil),
                                          showsStatistics: .constant(false), sourceCount: 3, download: ("Download", {}), act: { _ in }, fromStart: {}, touch: {}, close: {}))
        defer { screen.close() }
        func figures(_ second: Int) { player.say(.info([.init(name: "Player", value: "mpv"), .init(name: "Downloaded ahead", value: "\(second) s")])) }
        figures(0)
        _ = screen.draw()
        // For comparison, something that a line of the panel shows.
        let whole = median((1...20).map { model.setRepeats($0 % 2 == 1); return screen.draw() })
        let each = median((1...20).map { figures($0); return screen.draw() })
        print("More takes \(whole) ms when it is built anew, and \(each) ms for new figures")
        #expect(whole > 0.1, "nothing was drawn, so this says nothing")
        #expect(each < whole / 4, "\(each) of \(whole) ms")
    }

    private func median(_ all: [Double]) -> Double { all.sorted()[all.count / 2] }

    /// A window that nobody sees.
    @MainActor private final class Screen {
        #if os(macOS)
        private let window: NSWindow
        #else
        private let window: UIWindow
        #endif

        init(_ panel: some View) throws {
            let size = CGRect(x: 0, y: 0, width: 1210, height: 834)
            let all = panel.environment(Core.shared).environment(Look.shared).environment(Places())
            #if os(macOS)
            window = NSWindow(contentRect: size, styleMask: .borderless, backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            window.contentView = NSHostingView(rootView: all)
            #else
            window = UIWindow(windowScene: try #require(UIApplication.shared.connectedScenes.first as? UIWindowScene))
            window.frame = size
            window.rootViewController = UIHostingController(rootView: all)
            window.isHidden = false
            #endif
        }

        /// How long the main thread works until what changed is laid out and handed to the system, in milliseconds.
        func draw() -> Double {
            let began = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)
            #if os(macOS)
            window.contentView?.layoutSubtreeIfNeeded()
            window.contentView?.displayIfNeeded()
            #else
            window.rootViewController?.view.layoutIfNeeded()
            #endif
            RunLoop.main.run(until: .now)
            CATransaction.flush()
            return Double(clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) - began) / 1e6
        }

        func close() {
            #if os(macOS)
            window.contentView = nil
            window.close()
            #else
            window.isHidden = true
            window.rootViewController = nil
            #endif
        }
    }
}
