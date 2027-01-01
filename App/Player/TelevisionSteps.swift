import CryptoKit
import Foundation

/// What a television is given of a film: everything first, and less when it doesn't take that. Nothing tells beforehand what one can play.
enum TelevisionStep: Int, Comparable {
    // As PPRemux.receiver counts them.
    case full = 1
    /// The picture as it is, with one sound in stereo and nothing else.
    case plain = 2
    /// H.264 in 1080p without HDR, also in stereo.
    case simple = 3

    static func < (one: Self, other: Self) -> Bool { one.rawValue < other.rawValue }

    /// - Parameter canSimplify: whether the converter can make the last one of this film.
    func next(canSimplify: Bool) -> Self? {
        switch self {
        case .full: .plain
        case .plain: canSimplify ? .simple : nil
        case .simple: nil
        }
    }
}

/// What the viewer can do about a television without a picture or sound. No program sees that.
struct TelevisionWays: Equatable {
    /// There is a version that asks less of the television.
    var simpler = false
    /// It has one of those already, so there is the full one to go back to.
    var full = false
}

/// Why a film leaves a television again.
enum TelevisionProblem {
    /// It never came for the film.
    case unreachable
    /// It came, and can't play any version of it.
    case refused
}

/// What there is to know about a film that was sent to a television and hasn't begun to move there.
struct TelevisionSight: Equatable {
    enum Verdict { case wait, unreachable, refused }

    /// How long the television has had it.
    var seconds: TimeInterval
    /// It has to come through a door, so what it asks for is known.
    var hasDoor: Bool
    var visits = 0
    var askedForPicture = false
    /// Since it last asked for something.
    var quiet: TimeInterval = .infinity
    /// Apple's player said that something went wrong.
    var hasError = false
    /// The film's own server says nothing, or the network is gone. That is nobody's fault here.
    var isStuck = false
    /// Parts that were asked for are still on their way to this device.
    var isLoading = false

    static let comes: TimeInterval = 10, decides: TimeInterval = 6, begins: TimeInterval = 30

    var verdict: Verdict {
        if isStuck { return .wait }
        guard hasDoor else { return hasError || seconds > Self.begins ? .refused : .wait }
        if visits == 0 { return hasError || seconds > Self.comes ? .unreachable : .wait }
        if hasError { return .refused }
        // It read what the film is, and wanted none of it.
        if !askedForPicture { return seconds > Self.decides && quiet > Self.decides ? .refused : .wait }
        // It has some of the picture. Now it may take its time.
        return !isLoading && seconds > Self.begins && quiet > Self.begins / 2 ? .refused : .wait
    }
}

/// Whether something that went wrong is about the television, which then gets less, or about the film and the network.
struct TelevisionTrouble {
    /// The film has played there, so the television can play it.
    var hasMoved: Bool
    /// An MP4 that it fetches by itself. The converter can still bring it another way.
    var isItsOwnFile = false
    var hasError = false, isStuck = false
    /// An error that only the way to a television has.
    var isRefusal = false
    var isConnection = false

    var isTelevisions: Bool {
        if isRefusal { return true }
        return hasMoved ? isItsOwnFile && hasError && !isConnection : hasError || isStuck
    }
}

/// Which step worked for a television, so the next film of that kind begins with it. Another kind still gets the full version first, because a
/// television without HDR can play everything else.
struct TelevisionMemory {
    static let key = "TelevisionSteps", most = 20, lasts: TimeInterval = 30 * 24 * 3600
    var store = UserDefaults.standard

    /// What decides whether a television can play it.
    static func kind(of film: Film) -> String {
        ["\(film.codec)", film.bits > 8 ? "deep" : "", film.dolbyProfile > 0 ? "dolby" : film.isHDR ? "hdr" : "", max(film.width, film.height * 16 / 9) > 1920 ? "4k" : ""]
            .filter { !$0.isEmpty }.joined(separator: " ")
    }

    func step(for route: String?, _ kind: String, at now: Date = .now) -> TelevisionStep {
        guard let route, let kept = all[Self.name(route, kind)], kept.count == 2, let step = TelevisionStep(rawValue: Int(kept[0])),
              now.timeIntervalSince1970 - kept[1] < Self.lasts else { return .full }
        return step
    }

    func keep(_ step: TelevisionStep, for route: String?, _ kind: String, at now: Date = .now) {
        guard let route else { return }
        var all = self.all
        let name = Self.name(route, kind)
        if step == .full { all[name] = nil } else {
            // The month counts from when it was found out.
            if self.step(for: route, kind, at: now) == step { return }
            all[name] = [Double(step.rawValue), now.timeIntervalSince1970]
        }
        for (name, _) in all.sorted(by: { ($0.value.last ?? 0) > ($1.value.last ?? 0) }).dropFirst(Self.most) { all[name] = nil }
        store.set(all, forKey: Self.key)
    }

    /// Whether it wouldn't play an MP4 of that kind as it is, though it did from the converter.
    func refusesFile(for route: String?, _ kind: String, at now: Date = .now) -> Bool { step(for: route, kind + " file", at: now) != .full }
    func keepRefusedFile(for route: String?, _ kind: String, at now: Date = .now) { keep(.plain, for: route, kind + " file", at: now) }

    private var all: [String: [Double]] { store.dictionary(forKey: Self.key) as? [String: [Double]] ?? [:] }

    /// Nobody can read from it which television it was.
    private static func name(_ route: String, _ kind: String) -> String {
        SHA256.hash(data: Data(route.utf8)).prefix(8).map { String(format: "%02x", $0) }.joined() + " " + kind
    }
}
