import SwiftUI
import Testing
@testable import PPlay

@Suite(.serialized) @MainActor struct PagePlaceTests {
    @Observable final class Steps { var path: [Int] = [] }

    private struct Page: View {
        var body: some View {
            PageScroll { VStack(spacing: 0) { ForEach(0..<20, id: \.self) { Color(hue: Double($0) / 20, saturation: 1, brightness: 1).frame(height: 200) } } }
        }
    }

    private struct Stack: View {
        let steps: Steps

        var body: some View {
            @Bindable var steps = steps
            NavigationStack(path: $steps.path) { Page().asPage().navigationDestination(for: Int.self) { Page().asPage($0) } }
        }
    }

    /// Above another or in its place. The one below is where it was left.
    @Test func aPageOpensAtItsTop() async throws {
        let steps = Steps(), window = try window(Stack(steps: steps).measured().themed().environment(Look.shared))
        defer { close(window) }
        func place(after path: [Int]) async throws -> Double {
            steps.path = path
            try await Task.sleep(for: .seconds(1.5))
            return top(try #require(lists(window).last))
        }
        let start = try await place(after: [])
        #expect(try await place(after: [1]) == start)
        move(window, to: 900)
        let left = try await place(after: [1])
        #expect(left > start + 800)
        #expect(try await place(after: [1, 2]) == start)
        move(window, to: 1500)
        #expect(try await place(after: [1]) == left)
        #expect(try await place(after: [3]) == start)
    }

    #if os(macOS)
    private func window(_ view: some View) throws -> NSWindow {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 800, height: 865), styleMask: [.titled, .fullSizeContentView], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: view)
        window.setContentSize(NSSize(width: 800, height: 865))
        try TestWindow.show(window)
        return window
    }

    private func close(_ window: NSWindow) { window.close() }
    private func top(_ list: NSScrollView) -> Double { list.contentView.bounds.minY + list.contentInsets.top }
    private func lists(_ window: NSWindow) -> [NSScrollView] {
        func lists(_ view: NSView) -> [NSScrollView] { ((view as? NSScrollView).map { [$0] } ?? []) + view.subviews.filter { !$0.isHidden }.flatMap(lists) }
        return (window.contentView.map(lists) ?? []).filter { ($0.documentView?.frame.height ?? 0) > 3000 }
    }

    private func move(_ window: NSWindow, to place: Double) {
        guard let list = lists(window).last else { return }
        list.contentView.scroll(to: NSPoint(x: 0, y: place))
        list.reflectScrolledClipView(list.contentView)
    }
    #else
    private func window(_ view: some View) throws -> UIWindow {
        let window = UIWindow(windowScene: try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first))
        window.rootViewController = UIHostingController(rootView: view)
        window.isHidden = false
        return window
    }

    private func close(_ window: UIWindow) { window.isHidden = true }
    private func top(_ list: UIScrollView) -> Double { list.contentOffset.y + list.adjustedContentInset.top }
    private func lists(_ window: UIWindow) -> [UIScrollView] {
        func lists(_ view: UIView) -> [UIScrollView] { ((view as? UIScrollView).map { [$0] } ?? []) + view.subviews.filter { !$0.isHidden }.flatMap(lists) }
        return lists(window).filter { $0.contentSize.height > 3000 }
    }

    private func move(_ window: UIWindow, to place: Double) { lists(window).last?.setContentOffset(CGPoint(x: 0, y: place), animated: false) }
    #endif
}
