#if os(iOS)
import SwiftUI

/// Fingers, a trackpad and a keyboard on the film itself. UIKit has what SwiftUI lacks for that: taps with several fingers, two
/// fingers on a trackpad, and keys that work without anything being selected.
struct FilmTouches: UIViewRepresentable {
    enum Act {
        /// Someone is there. Comes with every touch.
        case somewhere
        /// One tap, for the controls.
        case once
        case play, more
        /// Fingers did something with the film themselves.
        case did
        /// The film was swiped away.
        case leave
        case key(FilmKey)
        /// So many tenths into the film.
        case tenth(Int)
    }

    let fingers: Fingers
    /// Nothing else is on the screen that needs them.
    let takesKeys: Bool
    /// The picture is there, and nothing lies over it.
    let movesPicture: Bool
    let act: (Act) -> Void

    func makeUIView(context: Context) -> TouchArea { TouchArea(fingers: fingers) }

    func updateUIView(_ area: TouchArea, context: Context) {
        area.act = act
        area.takesKeys = takesKeys
        area.movesPicture = movesPicture
    }
}

final class TouchArea: UIView, UIGestureRecognizerDelegate {
    var act: (FilmTouches.Act) -> Void = { _ in }
    var takesKeys = false { didSet { if takesKeys != oldValue { listen() } } }

    var movesPicture = false

    private let fingers: Fingers
    private let impact = UIImpactFeedbackGenerator(style: .light)
    private lazy var once = UITapGestureRecognizer(target: self, action: #selector(tapped))
    private lazy var twice = UITapGestureRecognizer(target: self, action: #selector(tappedTwice))
    private lazy var pan = UIPanGestureRecognizer(target: self, action: #selector(swiped))
    private lazy var hold = UILongPressGestureRecognizer(target: self, action: #selector(held))
    private var heldAt = 0.0
    /// One tap at a side, which may become two.
    private var waiting: Task<Void, Never>?
    /// The tap is a click on a trackpad or a mouse.
    private var byPointer = false

    /// How soon the second of two taps comes. The system waits longer, and every single tap would feel slow.
    private static let gap = Duration.milliseconds(250)

    init(fingers: Fingers) {
        self.fingers = fingers
        super.init(frame: .zero)
        isMultipleTouchEnabled = true
        fingers.feel = { [impact] in impact.impactOccurred() }
        fingers.leave = { [weak self] in self?.act(.leave) }

        twice.numberOfTapsRequired = 2
        let withTwo = UITapGestureRecognizer(target: self, action: #selector(tappedWithTwo))
        withTwo.numberOfTouchesRequired = 2
        let withThree = UITapGestureRecognizer(target: self, action: #selector(tappedWithThree))
        withThree.numberOfTouchesRequired = 3
        withThree.numberOfTapsRequired = 2
        pan.maximumNumberOfTouches = 1
        pan.allowedScrollTypesMask = .continuous
        hold.minimumPressDuration = 0.35
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched))
        let second = UITapGestureRecognizer(target: self, action: #selector(clickedSecond))
        second.buttonMaskRequired = .secondary
        // Of a finger the system asks no button, so every tap on the film could open More.
        second.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.indirectPointer.rawValue)]
        for recognizer in [once, twice, withTwo, withThree, pan, hold, pinch, second] {
            recognizer.delegate = self
            addGestureRecognizer(recognizer)
        }
    }

    required init?(coder: NSCoder) { nil }

    // MARK: Which touches count

    private func part(_ recognizer: UIGestureRecognizer) -> Double { recognizer.location(in: self).x / max(1, bounds.width) }

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        if recognizer === once { byPointer = touch.type == .indirectPointer }
        if fingers.isLocked { return recognizer === once }
        let part = touch.location(in: self).x / max(1, bounds.width), isAtSide = Swipe.side(at: part) != nil
        // While it skips, every tap counts by itself, and at once.
        if fingers.isSkipping(at: part) { return recognizer !== twice }
        // The second tap at a side belongs to the two. A click in the middle has done all there is to do.
        if recognizer === once { return !isAtSide || touch.tapCount != 2 }
        if recognizer === twice { return isAtSide || touch.type != .indirectPointer }
        return true
    }

    /// Neither waits for the other.
    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        recognizer === once && other === twice || recognizer === twice && other === once
    }

    override func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
        if fingers.isLocked { return recognizer === once }
        guard recognizer === pan else { return true }
        let moved = pan.translation(in: self), now = pan.location(in: self)
        return Swipe.isFree(CGPoint(x: now.x - moved.x, y: now.y - moved.y), in: bounds)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesBegan(touches, with: event)
        // Also for a swipe or several fingers, which do nothing else then.
        if fingers.isLocked { fingers.offerUnlock() }
        act(.somewhere)
    }

    // MARK: What they do

    @objc private func tapped() {
        waiting?.cancel()
        let place = part(once), one: FilmTouches.Act = byPointer ? .play : .once
        guard !fingers.isLocked else { return _ = fingers.tapped(at: place) }
        if fingers.tapped(at: place) { return act(.did) }
        // Two in the middle play or pause, and the second one puts the controls back as they were.
        guard Swipe.side(at: place) != nil else { return act(one) }
        waiting = Task { [weak self] in
            try? await Task.sleep(for: Self.gap)
            if !Task.isCancelled { self?.act(one) }
        }
    }

    @objc private func tappedTwice() {
        waiting?.cancel()
        fingers.tappedTwice(at: part(twice))
        if !fingers.isLocked { act(.did) }
    }

    @objc private func tappedWithTwo() { act(.play) }
    @objc private func tappedWithThree() { act(.more) }
    @objc private func clickedSecond() { act(.more) }

    @objc private func swiped() {
        let moved = pan.translation(in: self)
        switch pan.state {
        case .began:
            waiting?.cancel()
            fingers.swipeBegins(at: (pan.location(in: self).x - moved.x) / max(1, bounds.width),
                                // Not with two fingers on a trackpad, which has no weight to hold and let go.
                                mayLeave: movesPicture && pan.numberOfTouches > 0)
            act(.did)
            fingers.swipes(x: moved.x, y: moved.y, width: bounds.width)
        case .changed: fingers.swipes(x: moved.x, y: moved.y, width: bounds.width)
        case .ended: fingers.swipeEnds(speed: pan.velocity(in: self).y)
        case .cancelled, .failed: fingers.swipeEnds(isMeant: false)
        default: break
        }
    }

    @objc private func held() {
        switch hold.state {
        case .began:
            waiting?.cancel()
            heldAt = hold.location(in: self).y
            fingers.holds()
        case .changed: fingers.holds(up: heldAt - hold.location(in: self).y)
        case .ended, .cancelled, .failed: fingers.letsGo()
        default: break
        }
    }

    @objc private func pinched(_ pinch: UIPinchGestureRecognizer) {
        switch pinch.state {
        case .began:
            waiting?.cancel()
            fingers.pinchBegins(mayMove: movesPicture)
        case .changed: fingers.pinches(pinch.scale)
        case .ended: fingers.pinchEnds(pinch.scale, speed: pinch.velocity)
        case .cancelled, .failed: fingers.pinchEnds(pinch.scale, isMeant: false)
        default: break
        }
    }

    // MARK: Keys

    override var canBecomeFirstResponder: Bool { true }
    /// It only listens to real keys. Without this, every menu over the film brought up the keyboard of the screen.
    override var inputView: UIView? { noKeyboard }
    private let noKeyboard = UIView(frame: .zero)
    /// Three fingers would otherwise undo and paste.
    override var editingInteractionConfiguration: UIEditingInteractionConfiguration { .none }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil { waiting?.cancel() }
        (fingers.levels as? DeviceLevels)?.window = window
        listen()
    }

    private func listen() {
        guard window != nil else { return }
        guard takesKeys else { return _ = resignFirstResponder() }
        // Not while SwiftUI is still putting the screen together, or a sheet is on its way out.
        DispatchQueue.main.async { [weak self] in if let self, self.takesKeys, self.window != nil { self.becomeFirstResponder() } }
    }

    override var keyCommands: [UIKeyCommand]? { !takesKeys ? nil : fingers.isLocked ? Self.toUnlock : Self.commands }

    private static let commands = FilmKey.allCases.flatMap { key in key.keys.enumerated().map { command(for: key, $1, isListed: $0 == 0) } } + tenths
    private static let tenths = (0...9).map { number in
        let command = UIKeyCommand(input: "\(number)", modifierFlags: [], action: #selector(pressedNumber))
        if number == 5 { command.discoverabilityTitle = tr("To the middle, or 0 to 9 for a tenth") }
        command.wantsPriorityOverSystemBehavior = true
        command.repeatBehavior = .nonRepeatable
        return command
    }
    private static let toUnlock: [UIKeyCommand] = {
        let command = TouchArea.command(for: .close, .escape, isListed: true)
        command.discoverabilityTitle = tr("Unlock the screen")
        return [command]
    }()

    private static func command(for key: FilmKey, _ equivalent: KeyEquivalent, isListed: Bool) -> UIKeyCommand {
        let command = UIKeyCommand(input: input(equivalent), modifierFlags: [], action: #selector(pressed))
        if isListed { command.discoverabilityTitle = key.name }
        command.wantsPriorityOverSystemBehavior = true
        command.repeatBehavior = key.repeats ? .repeatable : .nonRepeatable
        return command
    }

    private static func input(_ key: KeyEquivalent) -> String {
        switch key {
        case .leftArrow: UIKeyCommand.inputLeftArrow
        case .rightArrow: UIKeyCommand.inputRightArrow
        case .upArrow: UIKeyCommand.inputUpArrow
        case .downArrow: UIKeyCommand.inputDownArrow
        case .escape: UIKeyCommand.inputEscape
        case .pageUp: UIKeyCommand.inputPageUp
        case .pageDown: UIKeyCommand.inputPageDown
        default: String(key.character)
        }
    }

    @objc private func pressed(_ command: UIKeyCommand) {
        guard let input = command.input, let key = FilmKey.allCases.first(where: { $0.keys.contains { Self.input($0) == input } }) else { return }
        act(.key(key))
    }

    @objc private func pressedNumber(_ command: UIKeyCommand) { if let number = command.input.flatMap({ Int($0) }) { act(.tenth(number)) } }
}
#endif
