import Foundation

enum LinkParser {
    /// A playable web address from what someone typed or pasted, or nil.
    static func url(from text: String) -> URL? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !trimmed.contains(where: \.isWhitespace) else { return nil }
        let full = trimmed.contains("://") ? trimmed : "https://" + trimmed
        guard let url = URL(address: full), let scheme = url.scheme?.lowercased(),
              ["http", "https"].contains(scheme), let host = url.host(), !host.isEmpty,
              // A server at home can have a name without a dot, or only an IPv6 address. A bare word is no link, though.
              trimmed.contains("://") || host.contains(".") || host == "localhost"
        else { return nil }
        return url
    }

    /// "Big Buck Bunny" from ".../Big.Buck.Bunny.mkv", or the host when the link has no file name.
    static func title(for url: URL) -> String {
        let name = url.deletingPathExtension().lastPathComponent
        guard !name.isEmpty, name != "/" else { return url.host() ?? url.absoluteString }
        return tidy(name)
    }

    static func title(ofFile name: String) -> String { tidy((name as NSString).deletingPathExtension) }

    /// Many names have dots where the spaces should be.
    static func tidy(_ name: String) -> String {
        let words = name.replacingOccurrences(of: "[._]+", with: " ", options: .regularExpression)
            .trimmingCharacters(in: .whitespaces)
        return words.isEmpty ? name : words
    }
}

enum Clock {
    static func text(_ seconds: TimeInterval) -> String {
        guard seconds.isFinite, seconds < 1e9 else { return "0:00" }
        let whole = Int(max(0, seconds))
        let (hours, minutes, rest) = (whole / 3600, whole / 60 % 60, whole % 60)
        return hours > 0 ? String(format: "%d:%02d:%02d", hours, minutes, rest) : String(format: "%d:%02d", minutes, rest)
    }
}

enum Resume {
    /// Where to start again. The first seconds and the credits both start from the beginning.
    static func start(position: TimeInterval, duration: TimeInterval) -> TimeInterval {
        guard position.isFinite, duration.isFinite, position >= 10, duration > 0 else { return 0 }
        return position >= duration * 0.95 ? 0 : position
    }

    /// A few seconds back, to find the way into the story again.
    static func earlier(_ start: TimeInterval, by seconds: Int) -> TimeInterval { max(0, start - TimeInterval(seconds)) }

    /// A player takes a lost connection for the end of the film. The real one is near the length it was said to have.
    static func isEnd(position: TimeInterval, duration: TimeInterval) -> Bool {
        duration <= 0 || position >= duration * 0.95 || duration - position < 5
    }

    /// mpv goes to the end of a film when its link is dead by the time of a skip. The film can't have played that far.
    static func leapsToEnd(from place: TimeInterval, to position: TimeInterval, duration: TimeInterval) -> Bool {
        duration > 0 && duration - position < 5 && position - place > 60
    }
}

enum Dragging {
    /// On a short video a keyframe can be far from where the finger let go. On a film the finger is less precise than that, unless it only
    /// goes a little way, for something that was just said.
    static func needsExactPlace(duration: TimeInterval, way: TimeInterval) -> Bool { duration < 20 * 60 || abs(way) < 180 }
}

/// Times one thing from start to stop, and keeps the answer.
struct Stopwatch {
    private var started: TimeInterval?
    private(set) var seconds: TimeInterval?

    mutating func start(at now: TimeInterval = ProcessInfo.processInfo.systemUptime) {
        started = now
        seconds = nil
    }

    mutating func stop(at now: TimeInterval = ProcessInfo.processInfo.systemUptime) {
        guard let started else { return }
        seconds = now - started
        self.started = nil
    }
}

/// When each step of something was done, counted from its start.
struct StepWatch {
    private var started: TimeInterval?
    private var steps: [(name: String, at: TimeInterval)] = []

    mutating func start(at now: TimeInterval = ProcessInfo.processInfo.systemUptime) { (started, steps) = (now, []) }

    mutating func note(_ name: String, at now: TimeInterval = ProcessInfo.processInfo.systemUptime) {
        if let started { steps.append((name, now - started)) }
    }

    /// As in "given 0.4 s, ready 1.1 s".
    var words: String {
        steps.isEmpty ? "nothing done" : steps.map { "\($0.name) \($0.at.formatted(.number.precision(.fractionLength(1)).locale(Locale(identifier: "en")))) s" }.joined(separator: ", ")
    }
}

/// How many seconds of the film were in hand a while after it began, or was moved. For PlayerLog: a film that stands still soon after may have
/// begun with too little.
struct InHand {
    static let looks: [TimeInterval] = [5, 10, 20]
    private var began: TimeInterval?
    private var seconds: [TimeInterval] = []
    private var atStop: TimeInterval?

    mutating func starts(at now: TimeInterval) { (began, seconds, atStop) = (now, [], nil) }

    /// Whether the next look is due.
    func looks(at now: TimeInterval) -> Bool { began.map { seconds.count < Self.looks.count && now - $0 >= Self.looks[seconds.count] } ?? false }

    /// - Parameter left: from where the film is until where it can play on.
    mutating func has(_ left: TimeInterval, at now: TimeInterval) { while looks(at: now) { seconds.append(max(0, left)) } }

    mutating func stops(with left: TimeInterval) { atStop = max(0, left) }

    /// As in "in hand 6, 4 s after 5, 10 s and 0 s when it stopped".
    var words: String? {
        let after = seconds.isEmpty ? nil : seconds.map { "\(Int($0.rounded()))" }.joined(separator: ", ") + " s after "
            + Self.looks.prefix(seconds.count).map { "\(Int($0))" }.joined(separator: ", ") + " s"
        let found = [after, atStop.map { "\(Int($0.rounded())) s when it stopped" }].compactMap { $0 }
        return found.isEmpty ? nil : "in hand " + found.joined(separator: " and ")
    }
}

/// Who has the device's sound and the lock screen between two films. If they were given back there, the music from before the film would
/// start for a moment.
struct SoundHold {
    enum Left { case nextHasIt, held, free }

    /// Another film or source takes over in a moment.
    var expectsMore = false
    private var isHeld = false
    /// The one that opened last. It can come before the one before it is gone.
    private var last: ObjectIdentifier?

    mutating func opens(_ film: AnyObject) {
        last = ObjectIdentifier(film)
        (expectsMore, isHeld) = (false, false)
    }

    mutating func closes(_ film: AnyObject) -> Left {
        guard last == ObjectIdentifier(film) else { return .nextHasIt }
        last = nil
        isHeld = expectsMore
        return isHeld ? .held : .free
    }

    /// Nothing comes after all.
    /// - Returns: whether it has to be given back now. An open film does that when it closes.
    mutating func letGo() -> Bool {
        defer { (expectsMore, isHeld) = (false, false) }
        return isHeld
    }
}

/// Calls and alarms stop playback. It starts again only if they were what stopped it.
struct Interruption {
    /// Whoever comes back later than this doesn't expect a film to start by itself any more.
    private static let patience: TimeInterval = 30

    private var wasPlaying = false
    private var waitingSince: TimeInterval?

    mutating func began(playing: Bool) {
        wasPlaying = wasPlaying || playing
        waitingSince = nil
    }

    /// True to play now. Out of sight, it waits a while for the app to come back.
    mutating func ended(shouldResume: Bool, outOfSight: Bool, at now: TimeInterval = Date.timeIntervalSinceReferenceDate) -> Bool {
        let play = wasPlaying && shouldResume
        wasPlaying = false
        waitingSince = play && outOfSight ? now : nil
        return play && !outOfSight
    }

    /// Asks for the time of day, because the clocks that only count up stand still while the device sleeps.
    mutating func returned(at now: TimeInterval = Date.timeIntervalSinceReferenceDate) -> Bool {
        defer { waitingSince = nil }
        return waitingSince.map { now - $0 < Self.patience } ?? false
    }

    /// The viewer has since chosen for themselves.
    mutating func cancel() {
        wasPlaying = false
        waitingSince = nil
    }
}

enum PlaybackFailure {
    static let unknownServer = tr("This server couldn’t prove who it is. Play from it only if you know whose it is.")
    static let cutOff = tr("Playback stopped before the end. The connection may be down, or the file may not be complete.")

    static let silent = tr("The link didn’t answer. It may have expired, or its server may be down.")
    /// It waits for the connection and not for the viewer.
    static let offline = tr("Playback goes on by itself once you’re connected.")
    /// There is a network, and still nothing gets through.
    static let noInternet = tr("Nothing is coming from the internet right now. Playback goes on by itself as soon as something does.")
    static let notOpened = tr("The link couldn’t be opened. It may have expired, or the connection may be down.")

    static func message(for reason: String) -> String {
        let text = reason.lowercased()
        if text.contains("format") { return tr("This file isn’t a video PPlay can read.") }
        if text.contains("no audio or video") { return tr("There is no video or sound at this link.") }
        if text.contains("loading") { return notOpened }
        PlayerLog.note("Playback stopped: \(reason)")
        if text.contains("audio output") { return tr("The sound couldn’t start. Try again, or close other apps that play sound.") }
        return tr("Something went wrong while playing. Try again, or pick another source.")
    }
}
