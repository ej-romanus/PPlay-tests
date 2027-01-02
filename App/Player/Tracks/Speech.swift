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

/// What a player has heard of a film, 50 times a second from its start, and NaN where nobody listened.
struct Heard: Equatable, Sendable {
    /// How loud voices were, in decibels.
    var levels: [Float] = []
    /// How likely a neural network thinks it that somebody spoke, from 0 to 1.
    var voices: [Float] = []

    /// How many seconds there are of it.
    var seconds: Double { Double(zip(levels, voices).count { !$0.isNaN && !$1.isNaN }) / 50 }
}

/// When people talk in a part of a film, and which places for lines go with that. Who talks, and in which language, makes no
/// difference.
struct Speech: Sendable {
    /// Moments a second.
    static let pace = 25.0
    /// No line stays longer, in seconds.
    private static let longest = 20.0
    /// The furthest a file is looked for, in moments.
    private static let reach = Int(SubtitleFit.furthest * pace)
    /// So much lies before and after the part in each of the lists, so that no line falls out of them.
    private static let margin = 2 * reach + Int(longest * pace) + 10

    /// The first moment of the part.
    private let first: Int
    private let count: Int
    /// How likely it is that someone speaks, and NaN where nobody listened.
    private let voice: [Float]
    /// How much speaks for a line that is there from one place to another: the difference of these two.
    private let shown: [Float]
    /// The same for beginning and for ending somewhere.
    private let begins: [Float], ends: [Float]
    private let doubt: Double

    /// - Returns: nil when there is too little to say anything.
    init?(_ heard: Heard, in part: Range<Double>, net: LineNet? = .shared) {
        let all = min(heard.levels.count, heard.voices.count) / 2
        let first = min(all, max(0, Int(part.lowerBound * Self.pace))), count = min(all, max(0, Int(part.upperBound * Self.pace))) - first
        guard let net, count >= 100 else { return nil }
        let levels = Array(heard.levels[2 * first..<2 * (first + count)]), voices = Array(heard.voices[2 * first..<2 * (first + count)])
        let loud = levels.filter { !$0.isNaN }.sorted()
        guard loud.count >= 200 else { return nil }
        let middle = loud[loud.count / 2], rhythm = Self.rhythm(of: levels)
        var told = [Float](repeating: 0, count: count * LineNet.told), voice = [Float](repeating: .nan, count: count), known = 0
        for place in 0..<count {
            let level = (levels[2 * place] + levels[2 * place + 1]) / 2, likely = (voices[2 * place] + voices[2 * place + 1]) / 2
            let pace = (rhythm[2 * place] + rhythm[2 * place + 1]) / 2
            guard !level.isNaN, !likely.isNaN, !pace.isNaN else { continue }
            let some = min(0.997, max(0.003, likely)), at = place * LineNet.told
            told[at] = likely
            told[at + 1] = log(some / (1 - some)) / 4
            told[at + 2] = pace / 3
            told[at + 3] = min(3, max(-3, (level - middle) / 15))
            voice[place] = likely
            known += 1
        }
        guard known >= 100 else { return nil }
        let worth = net.worth(told), whole = count + 2 * Self.margin
        var shown = [Float](repeating: 0, count: whole + 1), edges = [[Float]](repeating: [Float](repeating: 0, count: whole), count: 2), sum: Float = 0
        // A line begins at a moment, give or take a tenth of a second.
        let near = (-6...6).map { Float(exp(-0.125 * Double($0 * $0))) }
        for place in 0..<whole {
            let at = place - Self.margin
            if at >= 0, at < count, !voice[at].isNaN {
                sum += worth[3 * at]
                for off in -6...6 { for edge in 0..<2 { edges[edge][place + off] += worth[3 * at + 1 + edge] * near[off + 6] } }
            }
            shown[place + 1] = sum
        }
        (self.first, self.count, self.voice, self.shown, begins, ends) = (first, count, voice, shown, edges[0], edges[1])
        doubt = net.doubt(after: Double(known) / Self.pace)
    }

    /// How much the loudness changes at the pace of syllables, in decibels, over about a second. NaN where nobody listened.
    private static func rhythm(of levels: [Float]) -> [Float] {
        var each = [Float](repeating: .nan, count: levels.count), from = 0
        while from < levels.count {
            guard !levels[from].isNaN else { from += 1; continue }
            // A moment can be missing where two parts of the film join.
            var end = from, gap = 0
            while end + gap < levels.count, gap <= 5 {
                if levels[end + gap].isNaN { gap += 1 } else { end += gap + 1; gap = 0 }
            }
            if end - from >= 150 {
                var line = levels[from..<end].map(Double.init)
                for place in line.indices where line[place].isNaN { line[place] = line[place - 1] }
                let quick = smooth(line, 3), slow = smooth(line, 25)
                let changes = smooth(zip(quick, slow).map { ($0 - $1) * ($0 - $1) }, 51)
                // A bang isn't more of a word than a word.
                for place in changes.indices { each[from + place] = Float(min(6, max(0, changes[place]).squareRoot())) }
            }
            from = end
        }
        return each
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

    // MARK: Where a file belongs

    struct Fit {
        var timing: SubtitleTiming
        /// How sure that is, from 0 to 1, with the chance that the file belongs to another film.
        var likely: Double
    }

    /// How likely each of the usual rates is before anything was heard.
    private static let usual = [0.9, 0.03, 0.03, 0.02, 0.02]
    /// How likely the film goes on elsewhere in the file after a line, because one of them has a part that the other lacks, and
    /// how likely the two drift apart by a moment.
    private static let jumps: Float = 2e-5, drifts: Float = 0.01

    /// Follows the lines of a file through the part, for every place that they could have.
    /// - Parameters:
    ///   - lines: when they are shown, as their file says, in order.
    ///   - now: the moment of the film that counts.
    func fit(_ lines: [Range<Double>], at now: Double) -> Fit? {
        let places = 2 * Self.reach + 1
        var found: [(rate: Double, height: Double, likely: [Float])] = []
        for (rate, usual) in zip(SubtitleTiming.rates, Self.usual) {
            var likely = [Float](repeating: 1, count: places), height = log(usual / Double(places)), last = -Int.max, seen = (-1, -1), before = likely
            for line in lines {
                let from = Int((line.lowerBound * rate * Self.pace).rounded()) - first
                let to = min(from + Int(Self.longest * Self.pace), Int((line.upperBound * rate * Self.pace).rounded()) - first)
                guard to > from, to + Self.reach > 0, from - Self.reach < count, (from, to) != seen else { continue }
                seen = (from, to)
                // Where two lines are there together, that counts once.
                let fresh = min(to, max(from, last))
                last = max(last, to)
                var worth = [Float](repeating: 0, count: places)
                let start = Self.margin - Self.reach
                shown.withUnsafeBufferPointer { shown in begins.withUnsafeBufferPointer { begins in ends.withUnsafeBufferPointer { ends in
                    guard let shown = shown.baseAddress, let begins = begins.baseAddress, let ends = ends.baseAddress else { return }
                    Many.add(shown + start + to, times: 1, to: &worth)
                    Many.add(shown + start + fresh, times: -1, to: &worth)
                    Many.add(begins + start + from, times: 1, to: &worth)
                    Many.add(ends + start + to, times: 1, to: &worth)
                } } }
                let sum = Many.sum(likely)
                before = likely
                Many.scale(&likely, by: 1 - Self.jumps - 2 * Self.drifts, plus: Self.jumps * sum / Float(places))
                before.withUnsafeBufferPointer { before in
                    guard let before = before.baseAddress else { return }
                    likely.withUnsafeMutableBufferPointer { likely in
                        guard let likely = likely.baseAddress else { return }
                        Many.shift(before, times: Self.drifts, to: likely, count: places)
                    }
                }
                let most = Many.most(worth)
                Many.raise(&likely, by: &worth, less: most)
                let top = Many.most(likely)
                guard top > 0 else { return nil }
                Many.scale(&likely, by: 1 / top, plus: 0)
                height += Double(most) + log(Double(top))
            }
            found.append((rate, height, likely))
        }
        let chance = doubt - log(Double(places)) + log(0.3), highest = max(chance, found.map(\.height).max() ?? chance)
        let all = found.reduce(exp(chance - highest)) { $0 + exp($1.height - highest) * Double(Many.sum($1.likely)) }
        guard let best = found.max(by: { $0.height < $1.height }), let top = best.likely.indices.max(by: { best.likely[$0] < best.likely[$1] }) else { return nil }
        // Between two moments, where most of it lies.
        var weight = 0.0, sum = 0.0
        for place in max(0, top - 5)...min(places - 1, top + 5) {
            weight += Double(best.likely[place])
            sum += Double(best.likely[place]) * Double(place)
        }
        let timing = SubtitleTiming(delay: (sum / weight - Double(Self.reach)) / Self.pace, rate: best.rate)
        // Some rates are so close that both can be right for a while. What counts is where the film is now.
        let moment = timing.moment(at: now)
        let same = found.reduce(0.0) { sum, each in
            let middle = (now - moment * each.rate) * Self.pace + Double(Self.reach)
            let from = max(0, Int((middle - 10).rounded())), to = min(places - 1, Int((middle + 10).rounded()))
            guard from <= to else { return sum }
            return sum + exp(each.height - highest) * Double(each.likely[from...to].reduce(0, +))
        }
        return Fit(timing: timing, likely: min(1, same / all))
    }

    // MARK: Where each line belongs

    /// Where somebody begins to speak, closest to a moment of the film. Nil when nobody does within a second of it.
    func beginning(near moment: Double) -> Double? {
        let middle = Int((moment * Self.pace).rounded()) - first, reach = Int(Self.pace)
        var best: (worth: Float, place: Int)?
        let from = max(6, middle - reach), to = min(count - 13, middle + reach + 1)
        guard from < to else { return nil }
        for place in from..<to {
            // Someone speaks for the next half of a second, and nobody did in the quarter before.
            let clear = voice[place..<place + 13].reduce(0, +) / 13 - voice[place - 6..<place].reduce(0, +) / 6
            let worth = clear - 0.6 * Float(abs(place - middle)) / Float(reach)
            if clear > 0.6, worth > best?.worth ?? -.infinity { best = (worth, place) }
        }
        return best.map { Double(first + $0.place) / Self.pace }
    }
}

/// Where a file's lines were put one by one: pairs of a moment of the film and the moment of the file that is shown then, both
/// in order. Between two of them everything goes evenly.
struct SubtitlePlaces: Equatable, Sendable {
    struct Pair: Equatable, Sendable { var film: Double, file: Double }
    private(set) var pairs: [Pair] = []

    /// None, so the file as a whole counts.
    init() {}

    /// - Parameters:
    ///   - lines: when they are shown, as their file says, in order.
    ///   - timing: where they belong as a whole.
    ///   - part: the part of the film where it is known who speaks when.
    init(_ lines: [Range<Double>], timing: SubtitleTiming, in part: Range<Double>, beginning: (Double) -> Double?) {
        var each: [Range<Double>] = [], together = 0
        for line in lines where part.contains(timing.place(of: line.lowerBound)) {
            // Two people at once, or a sign beside them.
            if let last = each.last, line.lowerBound < last.upperBound - 0.05 {
                together += 1
                each[each.count - 1] = last.lowerBound..<max(last.upperBound, line.upperBound)
            } else { each.append(line) }
        }
        // Where many lie over each other, most are signs, which belong to the picture.
        guard Double(together) <= 0.25 * Double(each.count + together) else { return }
        for (place, line) in each.enumerated() {
            let usual = timing.place(of: line.lowerBound), end = timing.place(of: line.upperBound)
            let next = place + 1 < each.count ? timing.place(of: each[place + 1].lowerBound) : .infinity
            var film = beginning(usual) ?? usual
            if let last = pairs.last { film = max(film, last.film + min(0.3, max(0.01, (line.lowerBound - last.file) * timing.rate * 0.5))) }
            // It mustn't take the place of the next one, which can come sooner too.
            film = min(film, max(usual, next - 0.5))
            if let last = pairs.last, film <= last.film { continue }
            let step = film - usual
            // Nothing moves before or after a line on its own.
            let rest = max(0.5, 2 * abs(step)), quiet = pairs.last.map { film - $0.film > 2 * rest } ?? true
            if quiet, step != 0 {
                let from = min(usual, film) - rest
                if pairs.last.map({ from > $0.film && timing.moment(at: from) > $0.file }) ?? true { add(from, timing.moment(at: from)) }
            }
            add(film, line.lowerBound)
            let stays = min(end + step, next - 0.6)
            if stays > film + 0.3, line.upperBound < (place + 1 < each.count ? each[place + 1].lowerBound - 0.02 : .infinity) { add(stays, line.upperBound) }
            if next - max(end, stays) > 2 * rest {
                let from = max(end, stays) + rest
                add(from, timing.moment(at: from))
            }
        }
    }

    /// As the player's drawing takes them, one after the other, or nil without any.
    var data: Data? { pairs.isEmpty ? nil : pairs.flatMap { [$0.film, $0.file] }.withUnsafeBytes { Data($0) } }

    private mutating func add(_ film: Double, _ file: Double) {
        if let last = pairs.last, film <= last.film || file <= last.file { return }
        pairs.append(Pair(film: film, file: file))
    }
}
