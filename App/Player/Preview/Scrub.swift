import Foundation

/// A finger on the timeline, and where that is in the film.
struct Scrub: Equatable {
    /// Where the film was when the finger came down.
    let from: TimeInterval
    let duration: TimeInterval
    /// How many pictures the strip has on each side of the one in the middle.
    var reach = 2
    private(set) var to: TimeInterval
    /// Well above the timeline it goes picture by picture, from this place on.
    private var fine: (x: Double, time: TimeInterval)?
    /// How far the finger came down beside the knob, or `nil` before that is known. Someone who takes hold of the knob doesn't
    /// want the film to jump to the middle of their finger.
    private var beside: Double?
    /// The finger is as good as where it came down, so the film stays there.
    private var isHome = true
    /// It has been somewhere else since.
    private(set) var hasLeft = false
    /// So many seconds lie between two pictures, without the strip.
    private let gap: Double

    init(from: TimeInterval, duration: TimeInterval, reach: Int = 2) {
        (self.from, self.duration, self.reach, to, gap) = (from, duration, reach, from, duration < 20 * 60 ? 5 : 10)
    }

    /// A finger that swipes across the film goes there. All the way is only two minutes, so its pictures are closer together.
    init(to: TimeInterval, duration: TimeInterval) { (from, self.duration, self.to, gap) = (to, duration, to, 5) }

    /// A pointer that only points there.
    init(at x: Double, width: Double, duration: TimeInterval) {
        let place = TimelinePlace.time(at: x, width: width, duration: duration)
        self.init(from: place, duration: duration)
    }

    /// So far above the timeline the strip comes, and goes again a little lower.
    static let up = 60.0, down = 40.0
    /// How far the finger moves for the next picture.
    static let grip = 40.0
    /// This close to the knob, the finger has it.
    static let hold = 26.0

    /// Within so many points of where it came down, letting go leaves the film alone. On a short line that would soon be minutes.
    static func home(on width: Double) -> Double { min(5, width / 100) }

    var isFine: Bool { fine != nil }
    /// Between two pictures of the strip.
    var step: TimeInterval { duration < 20 * 60 ? 5 : 15 }

    /// - Parameters:
    ///   - x: from the start of the timeline.
    ///   - lift: how far the finger is above it.
    mutating func move(x: Double, lift: Double, width: Double) {
        if beside == nil {
            let off = TimelinePlace.part(from, of: duration) * width - x
            beside = abs(off) <= Self.hold ? off : 0
        }
        let x = x + (beside ?? 0)
        if let fine {
            if lift > Self.down {
                let time = fine.time + ((x - fine.x) / Self.grip).rounded() * step
                if (0...duration).contains(time) { to = time }
                return
            }
            self.fine = nil
        } else if lift > Self.up {
            fine = (x, to)
            hasLeft = true
            return
        }
        isHome = abs(x - TimelinePlace.part(from, of: duration) * width) < Self.home(on: width)
        to = isHome ? from : TimelinePlace.time(at: x, width: width, duration: duration)
        if !isHome { hasLeft = true }
    }

    /// Letting go leaves the film where it was.
    var stays: Bool { isFine ? abs(to - from) < step / 2 : isHome }

    /// The places that pictures are wanted of, the most urgent first. Without the strip they are some seconds apart, so that a
    /// small move finds the same picture.
    var places: [Int] {
        guard isFine else { return [Int(max(0, min((to / gap).rounded() * gap, duration - 1)))] }
        return ([0] + (1...max(1, reach)).flatMap { [$0, -$0] }).map { Int((to + Double($0) * step).rounded()) }.filter { $0 >= 0 && Double($0) < duration }
    }

    static func == (one: Scrub, other: Scrub) -> Bool {
        one.from == other.from && one.to == other.to && one.isFine == other.isFine && one.duration == other.duration && one.reach == other.reach
            && one.isHome == other.isHome && one.hasLeft == other.hasLeft && one.gap == other.gap
    }
}
