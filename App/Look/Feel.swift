import SwiftUI

/// A small tap that one feels in the device. The Mac has none of these.
///
/// SwiftUI's own `sensoryFeedback` looks up where its view stands on the screen at the moment of the tap. When that view had just gone,
/// as a button does that closes its page, iPadOS 27.2 stopped the app there. This doesn't ask any view. scripts/package.sh refuses the other.
enum Feel {
    /// Something is done.
    case done
    /// Another choice, one step further.
    case step
    /// A button under the finger.
    case press
    /// Something that was held down answers.
    case hold

    @MainActor func play() {
        #if os(iOS)
        switch self {
        case .done: Self.word.notificationOccurred(.success)
        case .step:
            Self.choice.selectionChanged()
            // Another step often follows at once.
            Self.choice.prepare()
        case .press: Self.light.impactOccurred(intensity: 0.7)
        case .hold: Self.medium.impactOccurred()
        }
        #endif
    }

    /// A finger begins something that it may soon feel. Without this the first tap comes a moment late.
    @MainActor static func ready() {
        #if os(iOS)
        choice.prepare()
        light.prepare()
        medium.prepare()
        #endif
    }

    #if os(iOS)
    @MainActor private static let word = UINotificationFeedbackGenerator()
    @MainActor private static let choice = UISelectionFeedbackGenerator()
    @MainActor private static let light = UIImpactFeedbackGenerator(style: .light)
    @MainActor private static let medium = UIImpactFeedbackGenerator(style: .medium)
    #endif
}

extension View {
    /// One feels it when this value changes, or only when it changes in a certain way.
    func feels<Value: Equatable>(_ feel: Feel, when value: Value, if counts: @escaping (_ old: Value, _ new: Value) -> Bool = { _, _ in true }) -> some View {
        onChange(of: value) { old, new in if counts(old, new) { feel.play() } }
    }
}
