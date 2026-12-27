import Foundation

/// How many posters stand beside each other, and how large they are.
struct PosterGrid: Equatable {
    var columns: Int
    var poster: CGSize

    /// - Parameters:
    ///   - width: between the margins.
    ///   - scale: how large the viewer wants them.
    init(width: Double, gap: Double, isPhone: Bool, scale: Double = 1) {
        columns = max(scale > 1 ? 2 : 3, Int((width + gap) / ((isPhone ? 100 : 160) * scale + gap)))
        let side = max(1, ((width - gap * Double(columns - 1)) / Double(columns)).rounded(.down))
        poster = CGSize(width: side, height: (side * 1.5).rounded())
    }
}
