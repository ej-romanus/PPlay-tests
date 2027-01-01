import SwiftUI

extension EnvironmentValues {
    /// Grows when the place around this page was tapped once more.
    @Entry var topCalls = 0
    /// Moves the page that is around something, for what has to bring itself into view.
    @Entry var pageMover: ScrollViewProxy?
    /// Grows when a page shows something else in the same place, such as the library in another order.
    @Entry var topJumps = 0
}

/// A page that scrolls, and goes back to its top when its place is tapped once more.
struct PageScroll<Content: View>: View {
    /// A page above the first one stays where it is.
    var isFirst = true
    @ViewBuilder let content: Content
    @Environment(\.topCalls) private var topCalls
    @Environment(\.topJumps) private var topJumps
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private static var top: String { "top" }

    var body: some View {
        ScrollViewReader { page in
            ScrollView { content.id(Self.top).environment(\.pageMover, page) }
                .onChange(of: topCalls) {
                    guard isFirst else { return }
                    withAnimation(reducesMotion ? nil : .spring(duration: 0.45, bounce: 0)) { page.scrollTo(Self.top, anchor: .top) }
                }
                .onChange(of: topJumps) { page.scrollTo(Self.top, anchor: .top) }
        }
    }
}
