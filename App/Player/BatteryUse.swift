import Foundation

/// How much of its battery the device used while a film played. iOS tells the level in steps, often of five hundredths, so the time
/// counts from one step to another. What came before the first is unknown.
struct BatteryUse {
    /// From 0 to 1, and when it came to that.
    private var first: (level: Double, played: TimeInterval)?
    private var last: (level: Double, played: TimeInterval)?
    private var level: Double?
    /// How long the film has played without power.
    private(set) var played: TimeInterval = 0
    private var seen: TimeInterval?
    private(set) var hottest = ProcessInfo.ThermalState.nominal

    /// Call now and then. While the film stands still, or gets its power from elsewhere, nothing counts.
    /// - Parameter level: from 0 to 1, or less than 0 where the system doesn't say.
    mutating func note(level now: Double, isCharging: Bool, isPlaying: Bool, heat: ProcessInfo.ThermalState, at time: TimeInterval) {
        defer { seen = isPlaying && !isCharging ? time : nil }
        if isPlaying, heat.rawValue > hottest.rawValue { hottest = heat }
        // Whoever plugs it in begins again.
        if isCharging || now < 0 || now > (level ?? 1) { (first, last, level) = (nil, nil, nil) }
        guard !isCharging, now >= 0 else { return }
        if let seen { played += max(0, time - seen) }
        if let level, now < level {
            if first == nil { first = (now, played) }
            last = (now, played)
        }
        level = now
    }

    /// The part of a full battery that an hour of film takes. `nil` until the level has gone down twice.
    var anHour: Double? {
        guard let first, let last, last.level < first.level, last.played - first.played > 60 else { return nil }
        return (first.level - last.level) / (last.played - first.played) * 3600
    }

    /// For the statistics.
    var words: String? { anHour.map { tr("\(Int(($0 * 100).rounded()))% an hour, lasts \((1 / $0).formatted(.number.precision(.fractionLength(0...1)))) hours") } }

    /// For the log, once the film closes. In English, as all of the log.
    var summary: String? {
        guard played >= 600 else { return nil }
        let use = anHour.map { "\(Int(($0 * 100).rounded()))% an hour" } ?? "not known yet"
        let heat = ["cool", "warm", "hot", "too hot"][min(hottest.rawValue, 3)]
        return "Battery: \(use), after \(Int(played / 60)) minutes without power, at most \(heat)"
    }
}
