#if os(iOS)
import Testing
import UIKit
@testable import PPlay

/// The film listens to the keys of a real keyboard. That may neither bring up the one on the screen nor lay anything over the
/// lower edge, where a menu has its Done.
@MainActor
@Suite(.serialized)
struct TouchAreaTests {
    @Test func listeningToKeysLeavesTheLowerEdgeFree() async throws {
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = try #require(scene.windows.first)
        var heights: [Double] = []
        let shown = NotificationCenter.default.addObserver(forName: UIResponder.keyboardWillShowNotification, object: nil, queue: .main) { note in
            let frame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect
            MainActor.assumeIsolated { heights.append(frame.map { Double($0.height) } ?? -1) }
        }
        defer { NotificationCenter.default.removeObserver(shown) }

        let area = TouchArea(fingers: Fingers(model: PlayerModel(item: PlayerItem(url: URL(filePath: "/film.mkv"), title: "A")), levels: nil))
        area.frame = window.bounds
        window.addSubview(area)
        defer { area.removeFromSuperview() }
        area.takesKeys = true
        try await Task.sleep(for: .seconds(1.5))

        #expect(area.isFirstResponder)
        #expect(heights.isEmpty, "the keyboard came up, \(heights) high")
        // From the lower edge to above Done, on its left, in its middle and on its right.
        for up in stride(from: 4.0, through: 120, by: 8) {
            for part in [0.1, 0.5, 0.85] {
                let place = CGPoint(x: window.bounds.width * part, y: window.bounds.height - up)
                let above = scene.windows.filter { $0 !== window && !$0.isHidden && $0.windowLevel >= window.windowLevel }
                    .compactMap { other in other.hitTest(other.convert(place, from: window), with: nil).map { "\(type(of: other)): \(type(of: $0))" } }
                #expect(above.isEmpty, "\(up) points up, at \(part): \(above)")
            }
        }
    }
}
#endif
