import Foundation

/// Turns what the player reports into what the core wants to know. The core counts everything between two `played` as
/// watched, so a skip has to be told apart from playing. Players don't say which it was: the small window skips by itself.
struct WatchLog {
    /// Seldom enough to cost nothing. The core sends the place to the account when the film pauses, and every few minutes.
    private static let interval: TimeInterval = 5
    private static let topSpeed = 2.0
    /// Players report several times a second. A longer silence is a stall, in which nothing plays.
    private static let longestSilence = 2.0

    private let start: TimeInterval
    private var paused: Bool
    /// The core hasn't heard yet that the film plays, or plays again.
    private var silent = true
    private var last: (place: TimeInterval, length: TimeInterval, at: ContinuousClock.Instant)?
    private var told: TimeInterval
    /// Where the credits begin, if that is known for certain.
    private var credits: TimeInterval?

    /// From where the core said that the viewer had stopped.
    init(start: TimeInterval, paused: Bool = false) {
        self.start = start
        self.paused = paused
        told = start
    }

    var isInCredits: Bool { last.map { Self.isInCredits($0.place, of: $0.length, credits) } ?? false }

    /// Whoever stops there has seen the film. A long one still tells something in its last tenth, and an episode can end before it.
    static func isInCredits(_ place: TimeInterval, of length: TimeInterval, _ credits: TimeInterval? = nil) -> Bool {
        credits.map { place >= $0 + 5 } ?? isLate(place, length)
    }

    /// The core takes a film that is closed there for finished.
    private static func isLate(_ place: TimeInterval, _ length: TimeInterval) -> Bool { place > length * 0.9 }

    mutating func commands(for report: PlayerReport, at now: ContinuousClock.Instant = .now) -> [CoreCommand] {
        switch report {
        case .moved(let place, let length): moved(to: place, of: length, at: now)
        case .paused(let paused): pause(paused, at: now)
        case .ended: rest() + [.ended]
        case .failed: failed()
        case .learned: []
        case .credits(let start): learn(start)
        }
    }

    private mutating func learn(_ credits: TimeInterval?) -> [CoreCommand] {
        self.credits = credits
        return []
    }

    /// The player closed.
    mutating func close() -> [CoreCommand] { rest() + corrected() + [.closePlayer] }

    /// The core only knows its last tenth. It hears of a place that makes it do what is right for these credits.
    private func corrected() -> [CoreCommand] {
        guard let last, credits != nil, isInCredits != Self.isLate(last.place, last.length) else { return [] }
        return [.skipped(position: isInCredits ? last.length - 1 : last.length * 0.895, length: last.length)]
    }

    private mutating func moved(to place: TimeInterval, of length: TimeInterval, at now: ContinuousClock.Instant) -> [CoreCommand] {
        // Live channels have no length, and no place to keep.
        guard length > 0, place.isFinite else { return [] }
        var commands: [CoreCommand] = []
        if last == nil {
            // This also tells the core which episode it is, and has to come before anything that makes it save.
            commands.append(.played(position: start, length: length))
            last = (start, length, now)
        }
        if silent {
            silent = false
            commands.append(.paused(paused: paused))
        }
        guard let before = last else { return commands }
        last = (place, length, now)
        let moved = place - before.place
        let possible = paused ? 0.5 : min((now - before.at) / .seconds(1), Self.longestSilence) * Self.topSpeed + 1.5
        if moved < -0.5 || moved > possible {
            if told != before.place { commands.append(.played(position: before.place, length: length)) }
            commands.append(.skipped(position: place, length: length))
            told = place
        } else if place - told >= Self.interval {
            commands.append(.played(position: place, length: length))
            told = place
        }
        return commands
    }

    private mutating func pause(_ paused: Bool, at now: ContinuousClock.Instant) -> [CoreCommand] {
        guard paused != self.paused else { return [] }
        self.paused = paused
        last?.at = now
        guard !silent else { return [] }
        return (paused ? rest() : []) + [.paused(paused: paused)]
    }

    private mutating func failed() -> [CoreCommand] {
        silent = true
        return rest() + [.failed]
    }

    /// What was watched since the core last heard.
    private mutating func rest() -> [CoreCommand] {
        guard let last, last.place > told else { return [] }
        told = last.place
        return [.played(position: last.place, length: last.length)]
    }
}
