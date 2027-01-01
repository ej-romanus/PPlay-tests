import SwiftUI

extension View {
    /// Its digits roll to the next ones when this value changes. For a number that changes now and then while one looks at it, and
    /// not for one that runs, such as the time.
    /// - Parameter value: `nil` where there is no number. Words that come in its place are simply there.
    func rolls<Value: Equatable>(_ value: Value?) -> some View { modifier(Rolls(value: value)) }
}

private struct Rolls<Value: Equatable>: ViewModifier {
    let value: Value?
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    func body(content: Content) -> some View {
        content
            .monospacedDigit()
            .contentTransition(reducesMotion || value == nil ? .identity : .numericText())
            .animation(reducesMotion || value == nil ? nil : .easeOut(duration: 0.24), value: value)
    }
}
