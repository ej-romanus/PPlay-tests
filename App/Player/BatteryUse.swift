import Foundation

/// How much of its battery the device uses while films play, from one charge to the next. iOS tells the level in steps, often of five hundredths, so the time
/// counts from one step to another. What came before the first is unknown. One film is often shorter than two steps, so several in a row count together.
struct BatteryUse {
    /// From 0 to 1, and when it came to that.
    private var first: (level: Double, played: TimeInterval)?
    private var last: (level: Double, played: TimeInterval)?
    private var level: Double?
    /// From one step to another before the device did something else for a while.
    private var before = (used: 0.0, played: 0.0)
    /// How long films have played without power.
    private(set) var played: TimeInterval = 0
    private var seen: TimeInterval?
    /// Since when nothing plays.
    private var stood: TimeInterval?
    private(set) var hottest = ProcessInfo.ThermalState.nominal
    /// How much of the films went by in that time. At double speed the screen and the player do twice the pictures.
    private var film: TimeInterval = 0
    /// How they were drawn, and for how long.
    private var ways: [String: TimeInterval] = [:]
    /// How long they had played when that was last told.
    private var told: TimeInterval = 0

    /// A longer pause is time for something else, which may take more or less than a film.
    static let pause: TimeInterval = 300

    /// Call now and then. While the film stands still, or gets its power from elsewhere, nothing counts.
    /// - Parameter level: from 0 to 1, or less than 0 where the system doesn't say.
    /// - Parameter speed: of the film since the last time.
    /// - Parameter drawn: what the picture goes through now.
    mutating func note(level now: Double, isCharging: Bool, isPlaying: Bool, heat: ProcessInfo.ThermalState, speed: Double = 1, drawn: String? = nil, at time: TimeInterval) {
        // Whoever plugs it in begins again.
        if isCharging || now < 0 || now > (level ?? 1) { self = BatteryUse() }
        guard !isCharging, now >= 0 else { return }
        if isPlaying, heat.rawValue > hottest.rawValue { hottest = heat }
        if let seen {
            let passed = max(0, time - seen)
            played += passed
            film += passed * speed
            ways[drawn ?? "nothing", default: 0] += passed
        } else if let stood, now < level ?? now || time - stood > Self.pause { rest(at: now) }
        if let level, now < level {
            if first == nil { first = (now, played) }
            last = (now, played)
        }
        level = now
        if isPlaying { (seen, stood) = (time, nil) } else { stop(at: time) }
    }

    /// A film has closed, and the next may come much later.
    mutating func stop(at time: TimeInterval) { (seen, stood) = (nil, stood ?? time) }

    /// What was used meanwhile isn't a film's. The next step is the first again.
    private mutating func rest(at now: Double) {
        if let first, let last { before = (before.used + first.level - last.level, before.played + last.played - first.played) }
        (first, last, level) = (nil, nil, now)
    }

    /// The part of a full battery that an hour of film takes. `nil` until the level has gone down twice.
    var anHour: Double? {
        var (used, time) = before
        if let first, let last { (used, time) = (used + first.level - last.level, time + last.played - first.played) }
        return used > 0 && time > 60 ? used / time * 3600 : nil
    }

    /// For the statistics.
    var words: String? { anHour.map { tr("\(Int(($0 * 100).rounded()))% an hour, lasts \((1 / $0).formatted(.number.precision(.fractionLength(0...1)))) hours") } }

    /// For the log, once a film closes or power comes. In English, as all of the log.
    var summary: String? {
        guard played >= 600 else { return nil }
        let speed = film / played
        var use = anHour.map { "\(Int(($0 * 100).rounded()))% an hour" } ?? "not known yet"
        if let anHour, abs(speed - 1) > 0.05 {
            use += " (\(Int((anHour / speed * 100).rounded()))% for an hour of film, at \(speed.formatted(.number.precision(.fractionLength(0...2)).locale(Locale(identifier: "en_US")))) times its speed)"
        }
        let heat = ["cool", "warm", "hot", "too hot"][min(hottest.rawValue, 3)]
        let most = ways.filter { $0.value > played * 0.05 }.sorted { ($1.value, $0.key) < ($0.value, $1.key) }.prefix(3)
        let way = most.map { $0.key + ($0.value < played * 0.95 ? " for \(Int(($0.value / played * 100).rounded()))%" : "") }.joined(separator: ", ")
        return "Battery: \(use), after \(Int(played / 60)) minutes without power, at most \(heat), drawn: \(way.isEmpty ? "many ways" : way)"
    }

    /// The same, unless hardly anything came since it was told last.
    mutating func tell() -> String? {
        guard played - told >= 300, let summary else { return nil }
        told = played
        return summary
    }
}
