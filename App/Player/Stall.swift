import Foundation

/// What to do about a film that waits for more of itself. It only counts, in seconds of a clock that never jumps.
struct Stall {
    enum Advice: Equatable {
        case wait
        /// Open the film again at the same place, because the connection may be dead.
        case reconnect
        /// That didn't help.
        case otherSource
    }

    /// Nothing came in for this long. A skip can take a slow server a while.
    static let patience: TimeInterval = 8, afterSkip: TimeInterval = 20
    /// So long after a reconnection, the next one gets a try of its own again.
    static let forgets: TimeInterval = 180
    /// A film that ran dry this often within five minutes comes too slowly for its size.
    static let most = 4, within: TimeInterval = 300

    private var reconnected: TimeInterval?
    private var dry: [TimeInterval] = []

    /// - Parameter quiet: for how long nothing has come in.
    mutating func waits(quiet: TimeInterval, isAfterSkip: Bool, at now: TimeInterval) -> Advice {
        guard quiet >= (isAfterSkip ? Self.afterSkip : Self.patience) else { return .wait }
        if let reconnected, now - reconnected < Self.forgets { return .otherSource }
        reconnected = now
        return .reconnect
    }

    /// The film had to stop in the middle.
    mutating func ranDry(at now: TimeInterval) -> Advice {
        dry = dry.filter { now - $0 < Self.within } + [now]
        guard dry.count >= Self.most else { return .wait }
        dry = []
        return .otherSource
    }
}
