import AVFoundation
import MediaPlayer
import SwiftUI

/// What the lock screen gets from around the player.
struct LockScreen {
    /// Under the title, such as "S1 E2, Night Shift".
    var detail: String?
    var art: URL?
    /// `nil` when nothing comes after this.
    var onNext: (() -> Void)?
}

/// Calls, headphones, the lock screen and Control Centre. On the Mac, the media keys and the Mac going to sleep.
final class SystemPlayback {
    #if os(iOS)
    /// iOS can take a tenth of a second over these calls, so they run here, in order, and not on the main thread.
    private static let sessionQueue = DispatchQueue(label: "com.pplay.audio-session", qos: .userInitiated)
    /// The film's picture for the lock screen, and where it is from.
    private var art: (url: URL, picture: MPMediaItemArtwork)?
    private var fetching: (url: URL, task: Task<Void, Never>)?
    #endif

    private weak var model: PlayerModel?
    private var interruption = Interruption()
    /// What the lock screen was told last, and when. It counts on from there.
    private var told: (time: TimeInterval, speed: Double, at: TimeInterval)?
    private var observers: [(NotificationCenter, NSObjectProtocol)] = []
    private var commands: [(MPRemoteCommand, Any)] = []
    #if os(macOS)
    /// Stops watching what the Mac's sound comes out of.
    private var output: (() -> Void)?
    #endif

    private static var hold = SoundHold()

    /// What the system calls whatever the sound goes to over AirPlay. Unlike its name, it stays the same.
    private(set) static var television: String?

    /// Another film or source takes over in a moment.
    static func expectMore() { hold.expectsMore = true }

    /// Nothing comes after all.
    static func letGo() { if hold.letGo() { giveBack() } }

    private static func giveBack() {
        #if os(macOS)
        MPNowPlayingInfoCenter.default().playbackState = .stopped
        #else
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
        sessionQueue.async { try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation) }
        #endif
    }

    init(model: PlayerModel) {
        self.model = model
        Self.hold.opens(self)
        #if os(macOS)
        observe(NSWorkspace.willSleepNotification, from: NSWorkspace.shared.notificationCenter) { [weak self] _ in
            self?.model?.pause()
            self?.model?.left()
        }
        observe(NSWorkspace.didWakeNotification, from: NSWorkspace.shared.notificationCenter) { [weak self] _ in self?.model?.returned() }
        output = SoundOutput.watch { [weak self] in self?.model?.lookAtOutput() }
        #else
        setUpSound()
        lookForAirPlay()
        observe(AVAudioSession.interruptionNotification) { [weak self] in self?.interrupted($0) }
        observe(AVAudioSession.routeChangeNotification) { [weak self] in self?.routeChanged($0) }
        observe(AVAudioSession.mediaServicesWereResetNotification) { [weak self] _ in
            self?.setUpSound()
            self?.model?.mediaRestarted()
        }
        observe(UIApplication.didBecomeActiveNotification) { [weak self] _ in
            guard let self, self.interruption.returned() else { return }
            self.model?.resume()
        }
        observe(UIApplication.didEnterBackgroundNotification) { [weak self] _ in
            self?.model?.left()
            self?.update()
        }
        observe(UIApplication.willEnterForegroundNotification) { [weak self] _ in
            self?.model?.returned()
            self?.update()
        }
        #endif
        addCommands()
        update()
    }

    func stop() {
        observers.forEach { $0.0.removeObserver($0.1) }
        observers = []
        commands.forEach { $0.0.removeTarget($0.1) }
        commands = []
        #if os(macOS)
        output?()
        output = nil
        #else
        fetching?.task.cancel()
        #endif
        let left = Self.hold.closes(self)
        // All this belongs to the next film, if that is there already.
        guard left != .nextHasIt else { return }
        MPRemoteCommandCenter.shared().nextTrackCommand.isEnabled = false
        guard left == .held else { return Self.giveBack() }
        #if os(macOS)
        MPNowPlayingInfoCenter.default().playbackState = .paused
        #else
        MPNowPlayingInfoCenter.default().nowPlayingInfo?[MPNowPlayingInfoPropertyPlaybackRate] = 0.0
        #endif
    }

    func chosenByViewer() { interruption.cancel() }

    /// Another app may have taken the sound while the film was paused.
    func activate() {
        #if os(iOS)
        Self.sessionQueue.async { try? AVAudioSession.sharedInstance().setActive(true) }
        #endif
    }

    /// Call whenever the film moved. The lock screen hears of it only if it has counted to somewhere else, such as after a
    /// skip in the small window or a wait for more of the film.
    func follow() {
        guard let model, let told else { return }
        if abs(told.time + told.speed * (Self.now - told.at) - model.time) > 1 { update() }
    }

    private static var now: TimeInterval { ProcessInfo.processInfo.systemUptime }

    /// The lock screen counts on by itself, so it only hears about changes.
    func update() {
        guard let model else { return }
        let moving = !model.paused && model.phase == .ready
        let around = model.lockScreen
        let next = MPRemoteCommandCenter.shared().nextTrackCommand, hasNext = around.onNext != nil && Self.canGoOn(model)
        if next.isEnabled != hasNext { next.isEnabled = hasNext }
        #if os(macOS)
        // Enough for the media keys. With the film's title or picture, macOS puts it into the menu bar of every space at once, and
        // for a quarter of a minute nothing on the screen moves smoothly, the film least of all.
        MPNowPlayingInfoCenter.default().playbackState = moving ? .playing : .paused
        #else
        told = (model.time, moving ? model.choices.speed : 0, Self.now)
        fetchArt(around.art)
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: model.item.title,
            MPMediaItemPropertyPlaybackDuration: model.duration,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: model.time,
            MPNowPlayingInfoPropertyPlaybackRate: moving ? model.choices.speed : 0,
            MPNowPlayingInfoPropertyDefaultPlaybackRate: model.choices.speed,
            MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.video.rawValue,
        ]
        if let detail = around.detail { info[MPMediaItemPropertyArtist] = detail }
        if let art, art.url == around.art { info[MPMediaItemPropertyArtwork] = art.picture }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
        #endif
    }

    #if os(iOS)
    private func fetchArt(_ url: URL?) {
        guard let url, art?.url != url, fetching?.url != url else { return }
        fetching?.task.cancel()
        fetching = (url, Task { @MainActor [weak self] in
            guard let picture = await Pictures.shared.picture(url, Cut(size: CGSize(width: 960, height: 540), scale: 1)), let self, !Task.isCancelled else { return }
            let image = UIImage(cgImage: picture)
            // The system asks for it on a thread of its own.
            self.art = (url, MPMediaItemArtwork(boundsSize: image.size) { @Sendable _ in image })
            self.update()
        })
    }
    #endif

    private func observe(_ name: Notification.Name, from center: NotificationCenter = .default, _ action: @escaping (Notification) -> Void) {
        observers.append((center, center.addObserver(forName: name, object: nil, queue: .main, using: action)))
    }

    #if os(iOS)
    private func setUpSound() {
        Self.sessionQueue.async {
            let session = AVAudioSession.sharedInstance()
            // As a film, so that iOS offers televisions for it.
            try? session.setCategory(.playback, mode: .moviePlayback, policy: .longFormVideo)
            try? session.setActive(true)
        }
    }

    private func interrupted(_ note: Notification) {
        guard let model, let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
              let type = AVAudioSession.InterruptionType(rawValue: raw) else { return }
        if type == .began {
            interruption.began(playing: !model.paused)
            model.hold()
        } else {
            let raw = note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
            let resumes = interruption.ended(shouldResume: AVAudioSession.InterruptionOptions(rawValue: raw).contains(.shouldResume),
                                             outOfSight: Device.appIsAway && model.smallWindow != .open && !model.onTelevision)
            Self.sessionQueue.async {
                try? AVAudioSession.sharedInstance().setActive(true)
                if resumes { DispatchQueue.main.async { model.resume() } }
            }
        }
    }

    private func lookForAirPlay() {
        // Tests say themselves where a film goes, and the answer would come some time later.
        guard !Device.isTesting else { return }
        Self.sessionQueue.async {
            let output = AVAudioSession.sharedInstance().currentRoute.outputs.first { $0.portType == .airPlay }
            let name = output?.portName, id = output?.uid
            DispatchQueue.main.async { [weak self] in
                Self.television = id
                Self.lastAirPlay = name.map { ($0, ProcessInfo.processInfo.systemUptime) }
                self?.model?.setAirPlay(name)
            }
        }
    }

    private static var lastAirPlay: (name: String, at: TimeInterval)?

    /// Where the film before went a moment ago, or still goes. The system takes a moment to say it, and by then the next one is open.
    static var recentAirPlay: String? { lastAirPlay.flatMap { ProcessInfo.processInfo.systemUptime - $0.at < 600 ? $0.name : nil } }

    /// It is still there.
    static func keepsAirPlay(_ name: String) { if lastAirPlay?.name == name { lastAirPlay?.at = ProcessInfo.processInfo.systemUptime } }

    private func routeChanged(_ note: Notification) {
        lookForAirPlay()
        model?.lookAtOutput()
        guard let raw = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt,
              let reason = AVAudioSession.RouteChangeReason(rawValue: raw),
              reason == .oldDeviceUnavailable || reason == .newDeviceAvailable else { return }
        model?.soundMoved()
        if reason == .oldDeviceUnavailable { model?.pause() }
    }
    #endif

    private func addCommands() {
        let center = MPRemoteCommandCenter.shared()
        let step = PlaybackSettings.skipStep
        center.skipForwardCommand.preferredIntervals = [step as NSNumber]
        center.skipBackwardCommand.preferredIntervals = [step as NSNumber]
        add(center.playCommand) { model, _ in model.play() }
        add(center.pauseCommand) { model, _ in model.pause() }
        add(center.togglePlayPauseCommand) { model, _ in model.togglePlay() }
        add(center.skipForwardCommand) { model, _ in model.skip(TimeInterval(step)) }
        add(center.skipBackwardCommand) { model, _ in model.skip(-TimeInterval(step)) }
        add(center.nextTrackCommand, when: Self.canGoOn) { model, _ in model.lockScreen.onNext?() }
        add(center.changePlaybackPositionCommand) { model, event in
            if let event = event as? MPChangePlaybackPositionCommandEvent { model.drag(to: event.positionTime) }
        }
    }

    /// Out of sight no film can start, so the one that plays would only end. On a television the next one is in sight.
    static func canGoOn(_ model: PlayerModel) -> Bool { !model.away || model.onTelevision }

    private func add(_ command: MPRemoteCommand, when isPossible: @escaping (PlayerModel) -> Bool = { _ in true },
                     _ action: @escaping (PlayerModel, MPRemoteCommandEvent) -> Void) {
        let token = command.addTarget { [weak self] event in
            guard let model = self?.model, isPossible(model) else { return .commandFailed }
            DispatchQueue.main.async {
                model.onTouch?()
                action(model, event)
            }
            return .success
        }
        commands.append((command, token))
    }
}
