import Foundation

/// How many posters stand beside each other, and how large they are.
struct PosterGrid: Equatable {
    var columns: Int
    var poster: CGSize
    /// Between the columns. What is left over from whole points goes in there, so that the last one ends at the margin.
    var gap: Double

    /// - Parameters:
    ///   - width: between the margins.
    ///   - scale: how large the viewer wants them.
    init(width: Double, gap: Double, isPhone: Bool, scale: Double = 1) {
        columns = max(scale > 1 ? 2 : 3, Int((width + gap) / ((isPhone ? 100 : 160) * scale + gap)))
        let side = max(1, ((width - gap * Double(columns - 1)) / Double(columns)).rounded(.down))
        poster = CGSize(width: side, height: (side * 1.5).rounded())
        self.gap = max(gap, (width - side * Double(columns)) / Double(columns - 1))
    }
}

extension PosterGrid {
    /// Of a page full of them, such as the library. It is no wider than this.
    init(_ measures: Measures, _ theme: Theme) {
        self.init(width: measures.grid - 2 * measures.margin, gap: theme.gap, isPhone: measures.kind == .phone, scale: measures.posterScale)
    }
}

extension PosterGrid {
    /// Of a page full of them, such as the library. It is no wider than this.
    init(_ measures: Measures, _ theme: Theme) {
        self.init(width: measures.grid - 2 * measures.margin, gap: theme.gap, isPhone: measures.kind == .phone, scale: measures.posterScale)
    }
}
