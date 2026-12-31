import SwiftUI
#if os(iOS)
import GameController
import UIKit
#endif

/// A key that nothing on screen has. A button with a name is found in the middle of the page by VoiceOver's rotor, by a switch and by tests,
/// although it is hidden, so this one has none and takes no room.
struct HiddenKey: View {
    let shortcut: KeyboardShortcut?
    let act: () -> Void

    init(_ shortcut: KeyboardShortcut?, act: @escaping () -> Void) { (self.shortcut, self.act) = (shortcut.map { $0.modifiers.isEmpty ? KeyboardShortcut($0.key == .escape ? "x" : $0.key == .return ? "y" : $0.key, modifiers: []) : $0 }, act) }

    init(_ key: KeyEquivalent, _ modifiers: EventModifiers = [], act: @escaping () -> Void) { self.init(KeyboardShortcut(key, modifiers: modifiers), act: act) }

    var body: some View {
        #if os(iOS)
        // An iPad only gives SwiftUI's buttons keys that are pressed together with Command.
        if let shortcut, shortcut.modifiers.isEmpty, UserDefaults.standard.integer(forKey: "keyKind") != 4 {
            switch UserDefaults.standard.integer(forKey: "keyKind") {
            case 1: PlainKey(key: shortcut.key, act: act).frame(width: 2, height: 2)
            case 2: PlainKey(key: shortcut.key, act: act).frame(width: 2, height: 2).accessibilityHidden(true)
            default: PlainKey(key: shortcut.key, act: act).frame(width: 0, height: 0).allowsHitTesting(false).accessibilityHidden(true)
            }
        } else {
            button
        }
        #else
        button
        #endif
    }

    private var button: some View {
        Button(action: act) { Color.clear.frame(width: 0, height: 0) }
            .buttonStyle(.plain)
            .keyboardShortcut(shortcut)
            .opacity(0)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}

extension View {
    /// The key of a button that is on screen, pressed without Command: Escape, Return or Delete. `keyboardShortcut` alone does nothing for it on an iPad.
    @ViewBuilder func hears(_ shortcut: KeyboardShortcut?, act: @escaping () -> Void) -> some View {
        #if os(iOS)
        background { HiddenKey(shortcut, act: act) }
        #else
        keyboardShortcut(shortcut)
        #endif
    }
}

#if os(iOS)
private struct PlainKey: UIViewRepresentable {
    let key: KeyEquivalent
    let act: () -> Void

    func makeUIView(context: Context) -> KeyPoint { KeyPoint() }

    func updateUIView(_ point: KeyPoint, context: Context) {
        (point.input, point.act) = (KeyPoint.input(key), act)
        point.isOn = context.environment.isEnabled
    }
}

/// Listens to one key while it is on screen. The one that came last takes the keyboard, unless words are being written or a film has it,
/// and hears the keys of all others too.
final class KeyPoint: UIView {
    var input = ""
    var act: () -> Void = {}
    var isOn = false { didSet { if isOn != oldValue { Self.settle() } } }

    /// Without a keyboard nothing on screen changes.
    static var hasKeyboard = { GCKeyboard.coalesced != nil || UserDefaults.standard.string(forKey: "demo") != nil }

    private struct Weak { weak var point: KeyPoint? }
    /// In the order in which they came on screen.
    private static var all: [Weak] = []
    private static var settling: Task<Void, Never>?
    private static var isTold = false

    static var heard: [KeyPoint] { all.compactMap(\.point).filter { $0.isOn && $0.window != nil } }

    override var canBecomeFirstResponder: Bool { isOn }
    /// Otherwise the screen's own keyboard would come up.
    override var inputView: UIView? { noKeyboard }
    private let noKeyboard = UIView(frame: .zero)
    /// Three fingers would otherwise undo and paste.
    override var editingInteractionConfiguration: UIEditingInteractionConfiguration { .none }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        Self.all.removeAll { $0.point == nil || $0.point === self }
        if window != nil { Self.all.append(Weak(point: self)) }
        Self.settle()
    }

    // MARK: Who listens

    static func say(_ text: String) {
        guard let file = fopen("/tmp/pplay-keys", "a") else { return }
        fputs("KEYS \(Date().timeIntervalSince1970.truncatingRemainder(dividingBy: 10000)) \(text)\n", file)
        fclose(file)
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        let can = super.canPerformAction(action, withSender: sender)
        if action == #selector(pressed) { Self.say("may it: \(can), touched \(isUserInteractionEnabled) hidden \(isHidden) \(frame) \((sender as? UIKeyCommand)?.input ?? "-")") }
        return can
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        Self.say("press \(presses.map { $0.key.map { "\($0.keyCode.rawValue)" } ?? "?" })")
        super.pressesBegan(presses, with: event)
    }

    private static func settle() {
        tellMe()
        settling?.cancel()
        settling = Task {
            // Not while SwiftUI is still putting the page together. A sheet on its way out keeps the keyboard until it has gone.
            for wait in [50, 700] {
                do { try await Task.sleep(for: .milliseconds(wait)) } catch { return }
                claim()
            }
        }
    }

    static func claim() {
        let heard = heard
        for point in all.compactMap(\.point) where point.isFirstResponder && !point.isOn { point.resignFirstResponder() }
        guard hasKeyboard(), let front = heard.last, let window = front.window, !front.isFirstResponder else { return }
        // A field that is written in, or the film.
        if let current = window.listener, !(current is KeyPoint) { return say("\(Swift.type(of: current)) has it") }
        let took = front.becomeFirstResponder()
        say("claims \(took) \(front.isFirstResponder) key window \(window.isKeyWindow) heard \(heard.map(\.input)) keyboard \(GCKeyboard.coalesced != nil)")
    }

    private static func tellMe() {
        guard !isTold else { return }
        isTold = true
        GCKeyboard.coalesced?.keyboardInput?.keyChangedHandler = { _, _, code, isDown in KeyPoint.say("game controller \(code.rawValue) \(isDown)") }
        for name in [UITextField.textDidEndEditingNotification, UITextView.textDidEndEditingNotification, .GCKeyboardDidConnect] {
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { _ in MainActor.assumeIsolated { settle() } }
        }
    }

    // MARK: Keys

    override var keyCommands: [UIKeyCommand]? {
        guard !isCovered else { Self.say("covered"); return nil }
        // A card that was chosen with the arrows is opened with Return.
        let isMoving = window.flatMap { UIFocusSystem.focusSystem(for: $0)?.focusedItem }.map { !($0 is KeyPoint) } ?? false
        var known: Set<String> = []
        Self.say("asked, moving \(isMoving)")
        return Self.heard.reversed().filter { $0.window === window && known.insert($0.input).inserted }.compactMap { point in
            if isMoving, point.input != UIKeyCommand.inputEscape { return nil }
            let command = UIKeyCommand(input: point.input, modifierFlags: [], action: #selector(pressed))
            command.wantsPriorityOverSystemBehavior = UserDefaults.standard.integer(forKey: "keyKind") != 3
            command.repeatBehavior = .nonRepeatable
            return command
        }
    }

    /// A menu, a question or a sheet lies over it, and has the keys for itself.
    private var isCovered: Bool {
        guard let window else { return true }
        var top = window.rootViewController
        while let next = top?.presentedViewController, !next.isBeingDismissed { top = next }
        if let view = top?.viewIfLoaded, !isDescendant(of: view) { return true }
        return window.subviews.contains { String(describing: Swift.type(of: $0)).contains("ContextMenu") }
    }

    @objc func pressed(_ command: UIKeyCommand) {
        Self.say("pressed")
        Self.heard.last { $0.window === window && $0.input == command.input }?.act()
    }

    static func input(_ key: KeyEquivalent) -> String {
        switch key {
        case .leftArrow: UIKeyCommand.inputLeftArrow
        case .rightArrow: UIKeyCommand.inputRightArrow
        case .upArrow: UIKeyCommand.inputUpArrow
        case .downArrow: UIKeyCommand.inputDownArrow
        case .escape: UIKeyCommand.inputEscape
        case .delete: UIKeyCommand.inputDelete
        default: String(key.character)
        }
    }
}

private extension UIView {
    var listener: UIView? {
        if isFirstResponder { return self }
        for view in subviews { if let found = view.listener { return found } }
        return nil
    }
}
#endif
