import Foundation
import Observation

/// Stops the film for someone who falls asleep. It goes on through every episode, and counts while a film is paused too.
@MainActor @Observable
final class SleepTimer {
    enum Choice: Hashable {
        case minutes(Int)
        /// When the film or episode is over. Nothing starts after it.
        case atEnd
    }

    static let choices: [Choice] = [.minutes(10), .minutes(20), .minutes(30), .minutes(45), .minutes(60), .atEnd]

    private(set) var choice: Choice?
    /// Whole minutes until the film stops.
    private(set) var left: Int?
    /// The sound goes away. A touch gives ten more minutes.
    private(set) var isFading = false
    /// It has stopped the film, so nothing lights up the room until someone touches the screen.
    private(set) var isAsleep = false

    /// What plays now, and nothing between two episodes.
    @ObservationIgnored weak var model: PlayerModel?
    @ObservationIgnored private var counting: Task<Void, Never>?
    @ObservationIgnored private let minute: Duration
    @ObservationIgnored private let fade: Duration

    init(minute: Duration = .seconds(60), fade: Duration = .seconds(10)) { (self.minute, self.fade) = (minute, fade) }

    /// `nil` turns it off.
    func set(_ choice: Choice?) {
        counting?.cancel()
        if isFading { model?.fade(to: 1) }
        (self.choice, left, isFading) = (choice, nil, false)
        if choice != nil { isAsleep = false }
        guard case .minutes(let minutes) = choice else { return }
        left = minutes
        counting = Task { await count(to: .now + minute * minutes) }
    }

    /// Someone is awake.
    func touched() {
        if isFading { set(.minutes(10)) }
        if isAsleep { isAsleep = false }
    }

    /// The film was the last one for tonight.
    func fallsAsleep() {
        set(nil)
        isAsleep = true
    }

    /// What the menu says about it.
    var words: String {
        switch choice {
        case nil: tr("Off")
        case .atEnd: tr("At the end")
        case .minutes: tr("\(left ?? 0) min")
        }
    }

    /// Between two episodes there is nothing to stop yet.
    /// - Returns: false if the timer was turned off meanwhile.
    private func hasFilm() async -> Bool {
        while model == nil {
            try? await Task.sleep(for: .milliseconds(200))
            guard !Task.isCancelled else { return false }
        }
        return true
    }

    private func count(to end: ContinuousClock.Instant) async {
        while true {
            let rest = ContinuousClock.now.duration(to: end) - fade
            guard rest > .zero else { break }
            let minutes = Int((ContinuousClock.now.duration(to: end) / minute).rounded(.up))
            if minutes != left { left = minutes }
            // Until the next whole minute.
            try? await Task.sleep(for: min(rest, ContinuousClock.now.duration(to: end - minute * (minutes - 1)) + .milliseconds(5)))
            guard !Task.isCancelled else { return }
        }
        guard await hasFilm() else { return }
        if model?.paused == false {
            isFading = true
            for step in 1...50 {
                model?.fade(to: 1 - Double(step) / 50)
                try? await Task.sleep(for: fade / 50)
                guard !Task.isCancelled else { return }
            }
        }
        // The next one can have taken over meanwhile, or another source, and would play on for the whole night.
        guard await hasFilm() else { return }
        model?.pause()
        // The sound that was on its way is still quiet.
        try? await Task.sleep(for: .milliseconds(300))
        if !Task.isCancelled { fallsAsleep() }
    }
}
