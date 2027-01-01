import SwiftUI
import Testing
@testable import PPlay

/// Where a page is when it opens above one that was moved down, and where that one is after going back. Not for main.
@Suite(.serialized) @MainActor struct PageTrialTests {
    enum Way: String, CaseIterable { case plain, own, inside }

    @Observable final class Steps { var path: [Int] = [] }

    struct Page: View {
        let number: Int
        var body: some View {
            PageScroll { VStack(spacing: 0) { ForEach(0..<20, id: \.self) { Color(hue: Double($0) / 20, saturation: number == 1 ? 1 : 0.4, brightness: 1).frame(height: 200) } } }
        }
    }

    struct Stack: View {
        let steps: Steps
        let way: Way
        var body: some View {
            @Bindable var steps = steps
            NavigationStack(path: $steps.path) {
                Page(number: 0).navigationDestination(for: Int.self) { number in
                    switch way {
                    case .plain: Page(number: number)
                    case .own: Page(number: number).navigationBarBackButtonHidden().id(number)
                    case .inside: VStack(spacing: 0) { Page(number: number).id(number) }
                    }
                }
            }
        }
    }

    @Test func allWays() async throws {
        for way in Way.allCases {
            let steps = Steps(), window = try window(Stack(steps: steps, way: way).measured().themed().environment(Look.shared))
            defer { close(window) }
            try await Task.sleep(for: .seconds(1))
            var said: [String] = []
            func tell(_ what: String) { said.append("\(what) \(lists(window).map { "\(Int(top($0)))" })") }
            move(window, to: 300)
            tell("start moved")
            steps.path = [1]
            try await Task.sleep(for: .seconds(1.5))
            tell("first")
            move(window, to: 900)
            try await Task.sleep(for: .seconds(0.5))
            tell("first moved")
            steps.path = [1, 2]
            try await Task.sleep(for: .seconds(1.5))
            tell("second")
            move(window, to: 1500)
            try await Task.sleep(for: .seconds(0.5))
            tell("second moved")
            steps.path = [1]
            try await Task.sleep(for: .seconds(1.5))
            tell("first again")
            steps.path = [3]
            try await Task.sleep(for: .seconds(1.5))
            tell("third in its place")
            steps.path = []
            try await Task.sleep(for: .seconds(1.5))
            tell("start again")
            say("rows \(way.rawValue): " + said.joined(separator: ", "))
        }
    }

    private func say(_ words: String) {
        guard let file = fopen("/tmp/pplay-said", "a") else { return }
        fputs(words + "\n", file)
        fclose(file)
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
