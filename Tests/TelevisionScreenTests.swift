#if os(iOS)
import Testing
import UIKit
@testable import PPlay

@Suite(.serialized) @MainActor struct TelevisionScreenTests {
    private let screen = TelevisionScreen()

    /// The simulator has no television, so this one stands on the device's own screen.
    private func window() throws -> UIWindow {
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 640, height: 360)
        return window
    }

    @Test func showsTheFilmAndGivesItBack() throws {
        let window = try window(), picture = LayerView(), other = LayerView()
        screen.show(picture)
        #expect(!screen.isThere && picture.superview == nil && !PictureDisplay.hasTelevision)
        screen.open(window)
        #expect(screen.isThere && screen.size == CGSize(width: 640, height: 360) && !window.isKeyWindow)
        screen.show(picture)
        #expect(picture.window === window && picture.frame.size == screen.size && PictureDisplay.hasTelevision)
        // The next film.
        screen.show(other)
        #expect(picture.superview == nil && other.window === window)
        screen.show(nil)
        #expect(other.superview == nil && !PictureDisplay.hasTelevision)
        screen.show(picture)
        screen.close()
        #expect(!screen.isThere && picture.superview == nil && !PictureDisplay.hasTelevision)
    }

    /// The device's own page may have taken the picture back before it says so here.
    @Test func leavesAPictureThatIsElsewhere() throws {
        let window = try window(), picture = LayerView(), page = UIView()
        screen.open(window)
        screen.show(picture)
        page.addSubview(picture)
        screen.show(nil)
        #expect(picture.superview === page)
        screen.close()
        #expect(picture.superview === page)
    }

    @Test func aLateGoodbyeDoesNotCloseTheNextOne() throws {
        let first = try window(), second = try window()
        screen.open(first)
        screen.open(second)
        #expect(screen.has(second) && !screen.has(first))
        screen.close()
    }
}
#endif
