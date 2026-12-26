import Foundation

/// Finds out how much too soon or too late a subtitle file is, from when lines begin in the film's own subtitles.
/// Those may be in another language, because people pause at the same places in all of them.
enum SubtitleFit {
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
    static func delay(of file: [Double], to film: [Double]) -> Double? {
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
        return delay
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

    /// When the lines of an SRT, VTT, ASS or SSA file begin, in order.
    static func starts(in data: Data) -> [Double] {
        // Only the numbers matter, and those are the same in every alphabet.
        let isWide = data.starts(with: [0xFF, 0xFE]) || data.starts(with: [0xFE, 0xFF])
        guard let text = String(data: data, encoding: isWide ? .utf16 : .isoLatin1) else { return [] }
        let whole = NSRange(text.startIndex..., in: text)
        var starts: [Double] = []
        for pattern in [#"(?:(\d+):)?(\d{1,2}):(\d{1,2})[.,](\d{1,3})[ \t]*-->"#, #"(?m)^Dialogue:[^,]*,[ \t]*(\d+):(\d{1,2}):(\d{1,2})[.:](\d{1,3})"#] {
            guard let lines = try? NSRegularExpression(pattern: pattern) else { continue }
            lines.enumerateMatches(in: text, range: whole) { match, _, _ in
                guard let match else { return }
                let parts = (1...4).map { Range(match.range(at: $0), in: text).map { String(text[$0]) } ?? "0" }
                let seconds = (Double(parts[0]) ?? 0) * 3600 + (Double(parts[1]) ?? 0) * 60 + (Double(parts[2]) ?? 0)
                starts.append(seconds + (Double("0." + parts[3]) ?? 0))
            }
            if !starts.isEmpty { break }
        }
        return inOrder(starts)
    }

    /// Lines that begin together, such as two people at once, count as one.
    static func inOrder(_ starts: [Double]) -> [Double] {
        starts.sorted().reduce(into: []) { all, next in if all.last.map({ next - $0 > 0.05 }) ?? true { all.append(next) } }
    }
}

/// Moves a subtitle file to where the film's own subtitles are. Used on the main thread.
@Observable final class SubtitleFitter {
    enum State: Equatable {
        case off, looking
        /// It is moved by this much now.
        case fits(Double)
        /// Too few lines were alike.
        case unsure
        case unreadable
    }

    private(set) var state = State.off
    /// What it moved the shown file by, unless the viewer has changed that since.
    @ObservationIgnored private(set) var moved: Double?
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

    /// - Parameters:
    ///   - patience: how many seconds to look for.
    ///   - pause: how many seconds pass between two looks.
    ///   - learn: asks when the film's own lines begin, as far as that is known.
    ///   - done: gets the delay, or nil.
    func look(at file: URL, patience: Double, pause: Double, learn: @escaping (@escaping ([Double]) -> Void) -> Void, done: @escaping (Double?) -> Void) {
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
            var known = 0
            let end = ContinuousClock.now + .seconds(patience)
            while ContinuousClock.now < end {
                let film = await withCheckedContinuation { answer in learn { answer.resume(returning: $0) } }
                guard !Task.isCancelled else { return }
                if film.count > known {
                    known = film.count
                    let found = await Task.detached(priority: .utility) { SubtitleFit.delay(of: lines, to: SubtitleFit.inOrder(film)) }.value
                    guard !Task.isCancelled, let self else { return }
                    if let found {
                        let delay = (found * 10).rounded() / 10
                        self.state = .fits(delay)
                        self.moved = delay
                        return done(delay)
                    }
                }
                try? await Task.sleep(for: .seconds(pause))
                guard !Task.isCancelled else { return }
            }
            self?.state = .unsure
            done(nil)
        }
    }

    private static func read(_ file: URL) async -> [Double] {
        await Task.detached(priority: .utility) {
            let data = file.isFileURL ? try? Data(contentsOf: file) : try? await URLSession.shared.data(from: file).0
            return data.map(SubtitleFit.starts) ?? []
        }.value
    }
}
