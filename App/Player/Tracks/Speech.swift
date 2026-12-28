import Foundation

/// Where the lines of a subtitle file belong in the film.
struct SubtitleTiming: Equatable {
    /// How much later they are shown, in seconds.
    var delay = 0.0
    /// How much longer than in the file everything takes. A file made for another frame rate drifts away from the film without it.
    var rate = 1.0

    func place(of moment: Double) -> Double { moment * rate + delay }
    /// What the file says about a moment of the film.
    func moment(at place: Double) -> Double { (place - delay) / rate }

    /// How far apart the two are at a moment of the film.
    func distance(to other: SubtitleTiming, at moment: Double) -> Double { abs(place(of: other.moment(at: moment)) - moment) }

    /// From one of the usual frame rates to another: cinema, its NTSC version, and PAL.
    static let rates = [1, 25 / 23.976, 23.976 / 25, 25.0 / 24, 24.0 / 25]
    /// These two are so close that only a longer part of the film can tell.
    static let nearRates = [24 / 23.976, 23.976 / 24]
}

/// When people talk in a film, told from its sound. The loudness of voices goes up and down with every syllable, a few times
/// a second. Music, steps and engines hardly do that. Who talks, and in which language, makes no difference.
struct Speech {
    /// Moments a second.
    static let pace = 25.0
    /// Less than this many seconds of a film can fit in the wrong place too.
    static let least = 120.0
    /// How much each moment sounds like talk, added up from the start. Nothing is added where nothing was heard.
    private let talk: [Double]
    /// How many moments were heard, added up too.
    private let heard: [Int32]
    /// The squares of `talk`, added up.
    private let squares: [Double]

    /// - Parameter levels: how loud voices were in decibels, 50 times a second from the film's start, and NaN where nobody listened.
    init(levels: [Float]) {
        let count = levels.count / 2
        var talk = [Double](repeating: 0, count: count + 1), heard = [Int32](repeating: 0, count: count + 1), squares = talk
        var each = [Float](repeating: .nan, count: levels.count), from = 0
        while from < levels.count {
            guard !levels[from].isNaN else { from += 1; continue }
            // A moment can be missing where two parts of the film join.
            var end = from, gap = 0
            while end + gap < levels.count, gap <= 5 {
                if levels[end + gap].isNaN { gap += 1 } else { end += gap + 1; gap = 0 }
            }
            if end - from >= 150 { Self.rhythm(of: levels, from: from, to: end, into: &each) }
            from = end
        }
        for place in 0..<count {
            let value = (each[2 * place] + each[2 * place + 1]) / 2, isThere = !value.isNaN
            talk[place + 1] = talk[place] + (isThere ? Double(value) : 0)
            squares[place + 1] = squares[place] + (isThere ? Double(value * value) : 0)
            heard[place + 1] = heard[place] + (isThere ? 1 : 0)
        }
        (self.talk, self.heard, self.squares) = (talk, heard, squares)
    }

    /// How much the loudness changes at the pace of syllables, in decibels, over about a second.
    private static func rhythm(of levels: [Float], from: Int, to end: Int, into result: inout [Float]) {
        var line = levels[from..<end].map(Double.init)
        for place in line.indices where line[place].isNaN { line[place] = line[place - 1] }
        let quick = smooth(line, 3), slow = smooth(line, 25)
        let changes = smooth(zip(quick, slow).map { ($0 - $1) * ($0 - $1) }, 51)
        // A bang isn't more of a word than a word.
        for place in changes.indices { result[from + place] = Float(min(6, max(0, changes[place]).squareRoot())) }
    }

    /// The average over an odd number of moments around each one.
    private static func smooth(_ line: [Double], _ width: Int) -> [Double] {
        var sums = [0.0]
        sums.reserveCapacity(line.count + 1)
        for value in line { sums.append(sums[sums.count - 1] + value) }
        return line.indices.map { place in
            let from = max(0, place - width / 2), to = min(line.count, place + width / 2 + 1)
            return (sums[to] - sums[from]) / Double(to - from)
        }
    }

    /// How many seconds of a part of the film were heard.
    func heard(in part: Range<Double>) -> Double {
        let (from, to) = places(part)
        return Double(heard[to] - heard[from]) / Self.pace
    }

    var length: Double { Double(talk.count - 1) / Self.pace }

    private func places(_ part: Range<Double>) -> (Int, Int) {
        let last = Double(talk.count - 1)
        return (Int(min(last, max(0, part.lowerBound * Self.pace))), Int(min(last, max(0, part.upperBound * Self.pace))))
    }

    /// How well lines fit, from 1 for always when there is talk and never otherwise, to -1 for the opposite.
    struct Fit {
        var timing: SubtitleTiming
        var score: Double
        /// The best score of all other places.
        var second: Double
        /// How many lines were there to compare.
        var lines: Int

        /// Whether that can't be chance.
        var isSure: Bool {
            let isUnusual = timing.rate != 1 || abs(timing.delay) > 10
            return lines >= (isUnusual ? 20 : 12) && score >= 0.4 && score * Double(lines).squareRoot() >= 2.2
                && score >= (isUnusual ? 1.6 : 1.45) * second
        }
    }

    /// Finds where lines fit best in a part of the film.
    /// - Parameters:
    ///   - lines: when they are shown, as their file says, in order.
    ///   - near: a timing to look around, a few seconds to both sides. Otherwise it is looked for as far as files are ever off.
    func fit(_ lines: [Range<Double>], in part: Range<Double>, rates: [Double] = SubtitleTiming.rates, near: SubtitleTiming? = nil) -> Fit? {
        let (from, to) = places(part), count = Double(heard[to] - heard[from])
        guard count >= Self.least * Self.pace else { return nil }
        let mean = (talk[to] - talk[from]) / count, spread = squares[to] - squares[from] - mean * mean * count
        guard spread > 0 else { return nil }

        var best: Fit?
        for rate in rates {
            // Looking around a timing means around where it puts the lines in the middle of that part.
            let middle = (part.lowerBound + min(part.upperBound, length)) / 2
            let around = near.map { middle - $0.moment(at: middle) * rate } ?? 0
            let reach = near == nil ? SubtitleFit.furthest : 6
            let first = Int(((around - reach) * Self.pace).rounded()), last = Int(((around + reach) * Self.pace).rounded())
            // In moments of the film, and each only once where two people talk together.
            var shown: [(from: Int, to: Int)] = []
            for line in lines {
                let begins = Int((line.lowerBound * rate * Self.pace).rounded()), ends = Int((line.upperBound * rate * Self.pace).rounded())
                guard ends + last > from, begins + first < to, ends > begins else { continue }
                if let before = shown.last, begins <= before.to { shown[shown.count - 1].to = max(before.to, ends) } else { shown.append((begins, ends)) }
            }
            guard shown.count >= 8 else { continue }

            func score(_ delay: Int) -> Double {
                var talked = 0.0, covered = 0.0
                shown.withUnsafeBufferPointer { shown in talk.withUnsafeBufferPointer { talk in heard.withUnsafeBufferPointer { heard in
                    for line in shown {
                        let begins = max(from, line.from + delay), ends = min(to, line.to + delay)
                        guard ends > begins else { continue }
                        talked += talk[ends] - talk[begins]
                        covered += Double(heard[ends] - heard[begins])
                    }
                } } }
                // With next to no lines, or hardly a break between them, nothing can be told.
                guard covered > 0.05 * count, covered < 0.95 * count else { return 0 }
                return (talked - mean * covered) / (spread * covered * (1 - covered / count)).squareRoot()
            }
            let coarse = stride(from: first, through: last, by: 5).map { (delay: $0, score: score($0)) }
            guard let peak = coarse.max(by: { $0.score < $1.score }) else { continue }
            let second = coarse.lazy.filter { abs($0.delay - peak.delay) > Int(2.5 * Self.pace) }.map(\.score).max() ?? 0
            let fine = (peak.delay - 5...peak.delay + 5).map { (delay: $0, score: score($0)) }.max { $0.score < $1.score } ?? peak
            let inside = shown.count { $0.from + fine.delay >= from && $0.to + fine.delay <= to }
            let found = Fit(timing: SubtitleTiming(delay: Double(fine.delay) / Self.pace, rate: rate), score: fine.score, second: max(0, second), lines: inside)
            // The first rate is the likeliest, so another has to be clearly better.
            if best.map({ found.score > $0.score + ($0.timing.rate == rates[0] ? 0.03 : 0) }) ?? true { best = found }
        }
        return best
    }
}
