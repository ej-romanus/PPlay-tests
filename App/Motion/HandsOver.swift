import SwiftUI

/// What was waited for comes in softly over its placeholder, in the same place. What is there from the start is simply there.
/// Only the opacity moves, so it is the same with Reduce Motion.
struct HandsOver<Content: View, Blank: View>: View {
    let isHere: Bool
    @ViewBuilder let content: Content
    @ViewBuilder let blank: Blank

    var body: some View {
        // One on the other while they change, so nothing beside them moves.
        ZStack(alignment: .topLeading) {
            if isHere { content.transition(.opacity) } else { blank.transition(.opacity) }
        }
        .animation(HandingOver.motion, value: isHere)
    }
}

enum HandingOver {
    static let motion = Animation.easeOut(duration: 0.2)
}

extension View {
    /// Comes in softly when it takes the place of something that was waited for.
    /// - Parameter wasBlank: there was a placeholder before.
    func fadesIn(after wasBlank: Bool) -> some View { modifier(FadesIn(wasBlank: wasBlank)) }
}

private struct FadesIn: ViewModifier {
    let wasBlank: Bool
    @State private var isIn = false

    func body(content: Content) -> some View {
        content
            .opacity(isIn || !wasBlank ? 1 : 0)
            .onAppear { withAnimation(HandingOver.motion) { isIn = true } }
    }
}
