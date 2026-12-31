import Foundation

/// Finds out how much too soon or too late a subtitle file is, from when lines begin in the film's own subtitles, or from
/// when people talk. The film's own may be in another language, because people pause at the same places in all of them.
enum SubtitleFit {
    /// What is known of the film so far.
    struct Clues {
        /// When lines of its own subtitles begin, in any order.
        var lines: [Double] = []
        /// What was heard of it.
        var heard = Heard()
        /// Where the film is.
        var now = 0.0
    }

    struct Answer: Equatable {
        var timing: SubtitleTiming
        /// From the sound it is a little less exact, and has to be found twice.
        var isHeard: Bool
        /// How likely it is right.
        var likely = 1.0
        /// Closer than this isn't worth a change.
        var tolerance: Double { isHeard ? 0.2 : 0.15 }
    }

    /// Less than this is no answer from the sound, and one that nobody asked for has to be surer.
    static let likelyEnough = 0.95, sure = 0.99
    /// The sound of so many seconds before now counts, and all that is known of what comes.
    static let memory = 600.0

    /// When people talk around now, if there is enough of it.
    static func speech(in clues: Clues, net: LineNet? = .shared) -> Speech? {
        clues.heard.voices.isEmpty ? nil : Speech(clues.heard, in: max(0, clues.now - memory)..<(clues.now + memory), net: net)
    }

    /// Some versions of a film have parts that others don't, so what is near counts first. More of the film makes it more exact.
    static func answer(for file: [Range<Double>], from clues: Clues, speech: Speech?) -> Answer? {
        let film = inOrder(clues.lines), starts = inOrder(file.map(\.lowerBound))
        if let near = timing(of: starts, to: film.filter { abs($0 - clues.now) < 600 }) {
            let whole = timing(of: starts, to: film).flatMap { $0.distance(to: near, at: clues.now) < 0.15 ? $0 : nil }
            return Answer(timing: whole ?? near, isHeard: false)
        }
        guard let fit = speech?.fit(file, at: clues.now), fit.likely >= likelyEnough else { return nil }
        return Answer(timing: fit.timing, isHeard: true, likely: fit.likely)
    }

    /// Puts each line where somebody begins to speak, a little before now and as far ahead as the sound is known.
    static func places(for file: [Range<Double>], timing: SubtitleTiming, at now: Double, speech: Speech) -> SubtitlePlaces {
        SubtitlePlaces(file, timing: timing, in: max(0, now - 60)..<(now + memory), beginning: speech.beginning)
    }

    /// The same as `delay(of:to:)`, for files that were made for another frame rate too.
    static func timing(of file: [Double], to film: [Double]) -> SubtitleTiming? {
        let rates = SubtitleTiming.rates
        // Those of a group are so close that all of them can fit for a while. Then the lines say which is the most exact.
        for group in [[rates[0]] + SubtitleTiming.nearRates, [rates[1], rates[3]], [rates[2], rates[4]]] {
            let found = group.compactMap { rate in place(of: rate == 1 ? file : file.map { $0 * rate }, in: film).map { (rate: rate, delay: $0.delay, spread: $0.spread) } }
            guard let first = found.first, let best = found.min(by: { $0.spread < $1.spread }) else { continue }
            let right = best.spread < first.spread - 0.01 ? best : first
            return SubtitleTiming(delay: right.delay, rate: right.rate)
        }
        return nil
    }

    /// The furthest a file is looked for, in seconds. Some are made for a version with other titles before the film.
    static let furthest = 90.0
    /// How many seconds apart two lines may begin and still be the same one.
    private static let close = 0.2
    /// Fewer lines in common can be chance.
    private static let fewest = 10

    /// - Parameters:
    ///   - file: when the file's lines begin, in order.
    ///   - film: the same for what is known of the film's own, in order. A part of them is enough.
    /// - Returns: how much later the file has to be shown, or `nil` as long as that isn't sure.
    static func delay(of file: [Double], to film: [Double]) -> Double? { place(of: file, in: film)?.delay }

    /// The same, with how far from it half of the lines are.
    private static func place(of file: [Double], in film: [Double]) -> (delay: Double, spread: Double)? {
        guard film.count >= fewest, let first = film.first, let last = film.last else { return nil }
        let near = file.filter { $0 > first - furthest && $0 < last + furthest }
        guard near.count >= fewest else { return nil }

        // Every pair of lines says one delay. The right one is said again and again.
        var said: [Double] = []
        for own in film { for line in near where abs(own - line) < furthest { said.append(own - line) } }
        said.sort()
        var crowds: [(size: Int, delay: Double)] = [], from = 0
        for place in said.indices {
            while said[place] - said[from] > close { from += 1 }
            crowds.append((place - from + 1, (said[place] + said[from]) / 2))
        }
        crowds.sort { $0.size > $1.size }

        var tried: [Double] = [], best: [Double] = [], place = 0.0, second = 0
        for (_, delay) in crowds where !tried.contains(where: { abs($0 - delay) < 0.1 }) {
            tried.append(delay)
            if tried.count > 40 { break }
            let found = matches(near, film, delay)
            let isElsewhere = abs(delay - place) > 0.6
            if found.count > best.count {
                if isElsewhere { second = max(second, best.count) }
                (best, place) = (found, delay)
            } else if isElsewhere {
                second = max(second, found.count)
            }
        }
        guard best.count >= fewest else { return nil }
        let delay = best.sorted()[best.count / 2]
        let inside = near.filter { $0 + delay >= first - close && $0 + delay <= last + close }.count
        // Most of the lines have to fit, and nowhere else nearly as many.
        guard Double(best.count) >= 0.55 * Double(min(film.count, inside)), Double(best.count) >= 1.5 * Double(second) else { return nil }
        return (delay, best.map { abs($0 - delay) }.sorted()[best.count / 2])
    }

    /// The exact delay for each line that has one of the film's own beside it. None counts twice.
    private static func matches(_ file: [Double], _ film: [Double], _ delay: Double) -> [Double] {
        var found: [Double] = [], next = 0
        for line in file {
            let place = line + delay
            while next < film.count, film[next] < place - close { next += 1 }
            guard next < film.count else { break }
            if abs(film[next] - place) <= close {
                found.append(film[next] - line)
                next += 1
            }
        }
        return found
    }

    /// When the lines of an SRT, VTT, ASS or SSA file are shown, in order.
    static func lines(in data: Data) -> [Range<Double>] {
        // Only the numbers matter, and those are the same in every alphabet.
        let isMarked = data.starts(with: [0xFF, 0xFE]) || data.starts(with: [0xFE, 0xFF])
        guard let text = String(data: data, encoding: isMarked ? .utf16 : wide(data) ?? .isoLatin1) else { return [] }
        let whole = NSRange(text.startIndex..., in: text), clock = #"(?:(\d+):)?(\d{1,2}):(\d{1,2})[.,:](\d{1,3})"#
        var lines: [Range<Double>] = []
        for pattern in [clock + #"[ \t]*-->[ \t]*"# + clock, #"(?m)^Dialogue:[^,]*,[ \t]*"# + clock + #"[ \t]*,[ \t]*"# + clock] {
            guard let each = try? NSRegularExpression(pattern: pattern) else { continue }
            each.enumerateMatches(in: text, range: whole) { match, _, _ in
                guard let match else { return }
                let parts = (1...8).map { Range(match.range(at: $0), in: text).map { String(text[$0]) } ?? "0" }
                let begins = seconds(parts.prefix(4)), ends = seconds(parts.suffix(4))
                // A damaged file can say anything, and no film is longer than 100 hours.
                if max(begins, ends) < 360_000 { lines.append(begins..<max(begins, ends)) }
            }
            if !lines.isEmpty { break }
        }
        return lines.sorted { $0.lowerBound < $1.lowerBound }
    }

    /// Some programs write UTF-16 without the mark at its beginning. Its digits and spaces are half zeros, as `wide_order` in MediaBridge.c knows too.
    private static func wide(_ data: Data) -> String.Encoding? {
        let start = data.prefix(4096)
        guard start.count >= 16 else { return nil }
        var zeros = [0, 0]
        for (place, byte) in start.enumerated() where byte == 0 { zeros[place & 1] += 1 }
        if zeros[0] > start.count / 8, zeros[0] > 4 * zeros[1] { return .utf16BigEndian }
        return zeros[1] > start.count / 8 && zeros[1] > 4 * zeros[0] ? .utf16LittleEndian : nil
    }

    /// Hours, minutes, seconds and what comes after the point.
    private static func seconds(_ parts: ArraySlice<String>) -> Double {
        parts.dropLast().reduce(0) { $0 * 60 + (Double($1) ?? 0) } + (Double("0." + (parts.last ?? "")) ?? 0)
    }

    /// Lines that begin together, such as two people at once, count as one.
    static func inOrder(_ starts: [Double]) -> [Double] {
        starts.sorted().reduce(into: []) { all, next in if all.last.map({ next - $0 > 0.05 }) ?? true { all.append(next) } }
    }
}

/// Moves a subtitle file to where it belongs in the film. Used on the main thread.
@Observable final class SubtitleFitter {
    enum State: Equatable {
        case off, looking
        /// It is where it belongs now.
        case fits
        /// Too little was alike.
        case unsure
        case unreadable
    }

    private(set) var state = State.off
    /// How it moved the shown file, unless the viewer has changed that since.
    @ObservationIgnored private(set) var moved: SubtitleTiming?
    @ObservationIgnored private var shown: URL?
    @ObservationIgnored private var work: Task<Void, Never>?

    /// - Returns: whether other subtitles are shown than before.
    func shows(_ file: URL?) -> Bool {
        guard file != shown else { return false }
        stop()
        shown = file
        return true
    }

    func stop() {
        work?.cancel()
        work = nil
        state = .off
        moved = nil
    }

    /// The viewer moved them by hand, which counts more.
    func leaveAlone() { stop() }

    /// How it goes about it.
    struct Plan {
        /// Someone waits for an answer, and hears after this many seconds that there is none.
        var patience: Double?
        /// Goes on for as long as the file is shown. A film can turn out to be another version later on.
        var stays = true
        /// How many seconds pass between two looks.
        var pause = 3.0
        /// The same once the file fits.
        var rest = 5.0
        /// How many seconds more of the film's sound have to say the same.
        var proof = 10.0
    }

    /// - Parameters:
    ///   - learn: asks what is known of the film.
    ///   - current: the timing that the file has now.
    ///   - placed: gets where each line belongs once the file as a whole fits, and again when more was heard.
    ///   - done: gets each timing that is another, and answers someone who asked, with `nil` if none was found.
    func look(at file: URL, plan: Plan, learn: @escaping (@escaping (SubtitleFit.Clues) -> Void) -> Void,
              current: @escaping () -> SubtitleTiming, placed: @escaping (SubtitlePlaces) -> Void = { _ in }, done: @escaping (SubtitleFit.Answer?) -> Void) {
        work?.cancel()
        state = .looking
        moved = nil
        work = Task { @MainActor [weak self] in
            let lines = await Self.read(file)
            guard !Task.isCancelled else { return }
            guard !lines.isEmpty else {
                self?.state = .unreadable
                return done(nil)
            }
            var known = Known(), first: (answer: SubtitleFit.Answer, heard: Double)?
            var end = plan.patience.map { ContinuousClock.now + .seconds($0) }
            while true {
                let clues = await withCheckedContinuation { answer in learn { answer.resume(returning: $0) } }
                guard !Task.isCancelled else { return }
                let before = known
                let (answer, speech, now) = await Task.detached(priority: .utility) { Self.weigh(clues, for: lines, after: before) }.value
                guard !Task.isCancelled, let self else { return }
                known = now
                if let answer {
                    // Someone who asked sees what comes of it. Otherwise chance must not move anything.
                    let isSure = !answer.isHeard || end != nil || answer.likely >= SubtitleFit.sure && first.map {
                        now.heard >= $0.heard + plan.proof && $0.answer.timing.distance(to: answer.timing, at: clues.now) < 0.4
                    } ?? false
                    if isSure {
                        let wasAsked = end != nil, isOff = current().distance(to: answer.timing, at: clues.now) > answer.tolerance
                        first = nil
                        end = nil
                        self.state = .fits
                        if isOff { self.moved = answer.timing }
                        if isOff || wasAsked { done(answer) }
                        guard !Task.isCancelled else { return }
                    } else if first.map({ $0.answer.timing.distance(to: answer.timing, at: clues.now) >= 0.4 }) ?? true {
                        first = (answer, now.heard)
                    }
                }
                if self.state == .fits {
                    if let speech {
                        let timing = current()
                        let places = await Task.detached(priority: .utility) { SubtitleFit.places(for: lines, timing: timing, at: clues.now, speech: speech) }.value
                        // The viewer may have moved them meanwhile.
                        guard !Task.isCancelled else { return }
                        if current() == timing { placed(places) }
                    }
                    guard plan.stays else { return }
                }
                if let last = end, ContinuousClock.now >= last {
                    end = nil
                    self.state = .unsure
                    done(nil)
                    guard !Task.isCancelled, plan.stays else { return }
                }
                try? await Task.sleep(for: .seconds(self.state == .looking ? plan.pause : plan.rest))
                guard !Task.isCancelled else { return }
            }
        }
    }

    /// How much was there at the last look.
    private struct Known: Sendable {
        var lines = 0, heard = 0.0
    }

    /// Looks again only when there is more to see.
    private static func weigh(_ clues: SubtitleFit.Clues, for file: [Range<Double>], after before: Known) -> (SubtitleFit.Answer?, Speech?, Known) {
        let heard = clues.heard.seconds
        // After a change of player it starts anew.
        let isNews = clues.lines.count != before.lines || abs(heard - before.heard) >= 5
        guard isNews else { return (nil, nil, before) }
        let speech = SubtitleFit.speech(in: clues)
        return (SubtitleFit.answer(for: file, from: clues, speech: speech), speech, Known(lines: clues.lines.count, heard: heard))
    }

    private static func read(_ file: URL) async -> [Range<Double>] {
        await Task.detached(priority: .utility) {
            let data = file.isFileURL ? try? Data(contentsOf: file) : try? await URLSession.unkept.data(from: file).0
            return data.map(SubtitleFit.lines) ?? []
        }.value
    }
}
