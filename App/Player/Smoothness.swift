import Foundation

/// Whether a film played without a hitch, for the statistics and for PlayerLog. So nobody has to record the screen to find out.
struct Smoothness: Equatable {
    /// How many times it stood still by itself, and for how many seconds in all.
    private(set) var stops = 0, stood = 0.0
    /// Seconds of the film that were shown.
    private(set) var shown = 0.0
    private var stoppedAt: TimeInterval?
    private var movedAt = -TimeInterval.infinity
    private var place: TimeInterval?

    /// The viewer went somewhere else or let it play again. That it loads for a moment then is no hitch.
    mutating func went(at now: TimeInterval) {
        ends(at: now)
        (movedAt, place) = (now, nil)
    }

    mutating func waits(_ waits: Bool, at now: TimeInterval) {
        guard waits else { return ends(at: now) }
        if stoppedAt == nil, now - movedAt > 5 { stoppedAt = now }
    }

    mutating func plays(at place: TimeInterval) {
        if let last = self.place, place > last, place - last < 3 { shown += place - last }
        self.place = place
    }

    private mutating func ends(at now: TimeInterval) {
        guard let since = stoppedAt else { return }
        stoppedAt = nil
        stops += 1
        stood += max(0, now - since)
    }

    /// "2, 3.4 s in all"
    var stopWords: String { stops == 0 ? tr("None") : tr("\(stops), \(stood.formatted(.number.precision(.fractionLength(1)))) s in all") }

    /// `nil` for a film that nobody has watched for a minute.
    /// - Parameters:
    ///   - dropped: pictures that Apple's player left out.
    ///   - load: how the drawing over it went.
    func summary(dropped: Int, load: PictureLoad?) -> String? {
        guard shown >= 60 else { return nil }
        let drawn = load.map { ", \($0.skipped) skipped and \($0.late) late with shaders" } ?? ""
        return "Watched \(Int((shown / 60).rounded())) min: stopped \(stops) times for \(stood.formatted(.number.precision(.fractionLength(1)).locale(Locale(identifier: "en")))) s, \(dropped) dropped\(drawn)"
    }
}
