import Foundation

/// The sums behind the timeline.
enum TimelinePlace {
    /// From 0 to 1.
    static func part(_ time: TimeInterval, of duration: TimeInterval) -> Double {
        duration > 0 && time.isFinite ? min(1, max(0, time / duration)) : 0
    }

    static func time(at x: Double, width: Double, duration: TimeInterval) -> TimeInterval {
        width > 0 ? max(0, duration) * min(1, max(0, x / width)) : 0
    }

    /// Letting go this close to where the drag began leaves the film where it is.
    static func stays(from: TimeInterval, to: TimeInterval, duration: TimeInterval) -> Bool {
        abs(part(to, of: duration) - part(from, of: duration)) < 0.015
    }

    /// Where chapters begin, from 0 to 1. Not at the ends, and not so many that nothing of the line is left.
    static func gaps(_ chapters: [Chapter], duration: TimeInterval) -> [Double] {
        guard duration > 0, chapters.count <= 60 else { return [] }
        var places: [Double] = []
        for chapter in chapters {
            let place = part(chapter.start, of: duration)
            if place > 0.004, place < 0.996, place - (places.last ?? 0) > 0.004 { places.append(place) }
        }
        return places
    }

    /// When the film is over, if nobody touches it.
    static func end(from now: Date, time: TimeInterval, duration: TimeInterval, speed: Double) -> Date? {
        guard duration > 0, speed > 0, time.isFinite else { return nil }
        return now.addingTimeInterval(max(0, duration - time) / speed)
    }

    /// For VoiceOver, which reads "18:24" as a time of day.
    static func spoken(_ time: TimeInterval) -> String {
        guard time.isFinite else { return spoken(0) }
        return Duration.seconds(Int(max(0, time))).formatted(.units(allowed: [.hours, .minutes, .seconds], width: .wide))
    }
}
