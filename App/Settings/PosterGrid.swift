import Foundation

/// How many posters stand beside each other, and how large they are.
struct PosterGrid: Equatable {
    var columns: Int
    var poster: CGSize

    /// - Parameter width: between the margins.
    init(width: Double, gap: Double, isPhone: Bool) {
        columns = max(3, Int((width + gap) / ((isPhone ? 100 : 160) + gap)))
        let side = max(1, ((width - gap * Double(columns - 1)) / Double(columns)).rounded(.down))
        poster = CGSize(width: side, height: (side * 1.5).rounded())
    }
}
