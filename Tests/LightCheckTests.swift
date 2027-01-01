#if os(iOS)
import Testing
import UIKit
@testable import PPlay

/// What a real iPad says is only in its log. Here it only has to go through, leave nothing behind and say something for every patch.
@Suite @MainActor struct LightCheckTests {
    @Test func theDeviceSaysHowItShowsHDR() async throws {
        let window = UIWindow(windowScene: try #require(UIApplication.shared.connectedScenes.first as? UIWindowScene)), surface = UIView(frame: CGRect(x: 0, y: 0, width: 400, height: 300))
        window.frame = surface.frame
        window.isHidden = false
        window.addSubview(surface)
        defer { window.isHidden = true }
        let words = try #require(await LightCheck.look(behind: surface))
        #expect(surface.subviews.isEmpty)
        for row in ["HDR10 ", "made for 1000 ", "made for 4000 ", "known "] { #expect(words.contains(row), Comment(rawValue: words)) }
        #expect(words.split(separator: ";").allSatisfy { $0.split(separator: " ").suffix(16).allSatisfy { Double($0) != nil } }, Comment(rawValue: words))
        print(words)
    }
}
#endif
