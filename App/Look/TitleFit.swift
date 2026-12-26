import Foundation

/// How a big title goes on at most two lines: the largest of four sizes that fits, broken where both lines are most alike.
struct TitleFit: Equatable {
    static let sizes = [1, 0.84, 0.7, 0.58]

    var size: Double
    /// How many words the first line has. `nil` for one line, or when not even the smallest size fits.
    var firstLine: Int?

    /// - Parameters:
    ///   - words: the width of each word at full size.
    init(words: [Double], space: Double, width: Double) {
        func line(_ part: ArraySlice<Double>) -> Double { part.reduce(0, +) + space * Double(max(0, part.count - 1)) }
        for size in Self.sizes {
            let room = width / size
            if line(words[...]) <= room {
                self.init(size: size, firstLine: nil)
                return
            }
            let breaks = (1..<max(1, words.count)).map { ($0, max(line(words[..<$0]), line(words[$0...]))) }
            if let best = breaks.min(by: { $0.1 < $1.1 }), best.1 <= room {
                self.init(size: size, firstLine: best.0)
                return
            }
        }
        self.init(size: Self.sizes.last!, firstLine: nil)
    }

    private init(size: Double, firstLine: Int?) { (self.size, self.firstLine) = (size, firstLine) }
}
