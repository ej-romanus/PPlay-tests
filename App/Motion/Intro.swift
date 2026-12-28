import SwiftUI

/// The mark's two halves come together when the app starts, and make way for Home, which is already there below them. It takes
/// a little more than half a second, in which one can already use the app.
struct Intro: View {
    private enum Step { case apart, together, gone }

    /// Once for each start, however many windows there are.
    private static var hasPlayed = false

    @State private var step = Step.apart
    @State private var isOver = Intro.hasPlayed || !Openings.isWanted || Device.isTesting || Intro.isShowing
    @Environment(\.theme) private var theme

    var body: some View {
        if !isOver {
            ZStack {
                theme.background.color.opacity(step == .gone ? 0 : 1).ignoresSafeArea()
                ZStack {
                    Image("icon-markback").resizable().foregroundStyle(theme.muted).offset(x: step == .apart ? 26 : 0)
                    Image("icon-markfront").resizable().foregroundStyle(theme.ink).offset(x: step == .apart ? -26 : 0)
                }
                .frame(width: 92, height: 78)
                .opacity(step == .together ? 1 : 0)
                .scaleEffect(step == .gone ? 4 : 1)
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .task {
                Self.hasPlayed = true
                // While Home is laid out for the first time nothing of this would be seen.
                await Openings.quiet()
                withAnimation(.spring(duration: 0.34, bounce: 0.22)) { step = .together }
                try? await Task.sleep(for: .milliseconds(380))
                withAnimation(.easeIn(duration: 0.24)) { step = .gone }
                try? await Task.sleep(for: .milliseconds(260))
                isOver = true
            }
        }
    }

    /// The demo opens a page at the start, to take its picture.
    private static var isShowing: Bool {
        #if DEBUG
        if let page = UserDefaults.standard.string(forKey: "show") { return !["tap", "pull", "keep"].contains { page.hasPrefix($0) } }
        #endif
        return false
    }
}
