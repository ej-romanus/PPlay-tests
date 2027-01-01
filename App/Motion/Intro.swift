import SwiftUI

/// The mark stands where the launch screen has it until Home is laid out below it. Then its two halves part, and Home is there. The app can
/// already be used in that moment.
///
/// For whoever wants less motion, or has VoiceOver on, it only fades, once the name on the large card is there.
struct Intro: View {
    /// Once for each start, however many windows there are.
    private static var hasPlayed = false
    /// The name on Home's large card can be seen. Without it there would be a hole in the page for a moment.
    static var homeHasName = false

    @State private var isGone = false
    @State private var isOver = Intro.hasPlayed || Device.isTesting || Intro.isShowing
    @State private var isPlain = !Openings.isWanted
    @Environment(\.theme) private var theme

    var body: some View {
        if !isOver {
            ZStack {
                theme.background.color.opacity(isGone ? 0 : 1)
                // The launch screen has the same in a picture, LaunchMark, in Cinema's colours: same size, same place.
                let parts = isGone && !isPlain
                ZStack {
                    Image("icon-markback").resizable().foregroundStyle(theme.muted).offset(x: parts ? 60 : 0)
                    Image("icon-markfront").resizable().foregroundStyle(theme.ink).offset(x: parts ? -60 : 0)
                }
                .frame(width: 92, height: 78)
                .opacity(isGone ? 0 : 1)
                .scaleEffect(parts ? 2.2 : 1)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            // Its middle is the window's, as on the launch screen.
            .ignoresSafeArea()
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .task {
                Self.hasPlayed = true
                // While Home is laid out for the first time nothing of this would be seen.
                await Openings.quiet()
                if isPlain { return await uncover() }
                withAnimation(.easeIn(duration: 0.26)) { isGone = true }
                try? await Task.sleep(for: .milliseconds(270))
                isOver = true
            }
        }
    }

    /// Never waits long: on the first day there is no large card yet.
    private func uncover() async {
        for _ in 0..<25 where !Self.homeHasName { try? await Task.sleep(for: .milliseconds(16)) }
        withAnimation(.easeOut(duration: 0.15)) { isGone = true }
        try? await Task.sleep(for: .milliseconds(170))
        isOver = true
    }

    /// The demo opens a page at the start, to take its picture.
    private static var isShowing: Bool {
        #if DEBUG
        if let page = UserDefaults.standard.string(forKey: "show") { return !["tap", "pull", "keep"].contains { page.hasPrefix($0) } }
        #endif
        return false
    }
}
