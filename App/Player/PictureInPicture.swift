import AVKit

/// Picture in Picture for either player. iOS draws the window and its buttons. The Mac has a window of our own instead.
final class PictureInPicture: NSObject {
    struct Hooks {
        var state: (SmallWindow) -> Void
        /// Just before it opens.
        var opening: () -> Void
        /// Out of sight means that it was closed with its own button while the app was away.
        var closed: (_ outOfSight: Bool) -> Void
    }

    /// The first answer can take a while, so it is asked away from the main thread.
    static let isSupported = Task.detached { !SmallWindow.isOurs && AVPictureInPictureController.isPictureInPictureSupported() }

    private let controller: AVPictureInPictureController
    private let hooks: Hooks
    private var possible: NSKeyValueObservation?
    private var observers: [NSObjectProtocol] = []
    private var left = false

    /// Make it once the film shows in a window, and one at a time for each layer.
    init(source: AVPictureInPictureController.ContentSource, hooks: Hooks) {
        controller = AVPictureInPictureController(contentSource: source)
        self.hooks = hooks
        super.init()
        controller.delegate = self
        #if os(iOS)
        controller.canStartPictureInPictureAutomaticallyFromInline = true
        #endif
        possible = controller.observe(\.isPictureInPicturePossible, options: .initial) { [weak self] _, _ in
            DispatchQueue.main.async { self?.report() }
        }
        #if os(iOS)
        observe(UIApplication.didEnterBackgroundNotification) { [weak self] in self?.left = true }
        // Back in the app the film belongs in the player again. iOS leaves that to us.
        observe(UIApplication.didBecomeActiveNotification) { [weak self] in
            guard let self, self.left else { return }
            self.left = false
            self.set(open: false)
        }
        #endif
    }

    var isOpen: Bool { controller.isPictureInPictureActive }

    /// When the viewer leaves the app. Off while the layer doesn't have the film.
    #if os(iOS)
    var opensByItself: Bool {
        get { controller.canStartPictureInPictureAutomaticallyFromInline }
        set { controller.canStartPictureInPictureAutomaticallyFromInline = newValue }
    }
    #else
    var opensByItself = false
    #endif

    func set(open: Bool) {
        if open { controller.startPictureInPicture() }
        else if controller.isPictureInPictureActive { controller.stopPictureInPicture() }
    }

    /// Call when a film that isn't an AVPlayer's plays, pauses, moves or gets its length.
    func refresh() { controller.invalidatePlaybackState() }

    /// Before the layer goes away.
    func end() {
        observers.forEach(NotificationCenter.default.removeObserver)
        observers = []
        possible = nil
        controller.delegate = nil
        set(open: false)
        controller.contentSource = nil
    }

    /// Tells what is possible now. It does so by itself when that changes.
    func report() { hooks.state(isOpen ? .open : controller.isPictureInPicturePossible ? .ready : .unavailable) }

    private func observe(_ name: Notification.Name, _ action: @escaping () -> Void) {
        observers.append(NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { _ in action() })
    }
}

extension PictureInPicture: AVPictureInPictureControllerDelegate {
    func pictureInPictureControllerWillStartPictureInPicture(_ controller: AVPictureInPictureController) { hooks.opening() }
    func pictureInPictureControllerDidStartPictureInPicture(_ controller: AVPictureInPictureController) { report() }

    func pictureInPictureController(_ controller: AVPictureInPictureController, failedToStartPictureInPictureWithError error: Error) {
        hooks.closed(false)
        report()
    }

    func pictureInPictureControllerDidStopPictureInPicture(_ controller: AVPictureInPictureController) {
        hooks.closed(Device.appIsAway)
        report()
    }

    func pictureInPictureController(_ controller: AVPictureInPictureController,
                                    restoreUserInterfaceForPictureInPictureStopWithCompletionHandler done: @escaping (Bool) -> Void) {
        done(true)      // the player's screen is still there
    }
}
