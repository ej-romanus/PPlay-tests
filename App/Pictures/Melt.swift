import SwiftUI

/// How large artwork goes over into the page below its words and buttons: at its lower edge, and on the side where the words are. The store
/// makes this once as a part of the picture, so the page has nothing to lay over it or cut while it moves.
enum Melt {
    typealias Step = (alpha: Double, at: Double)
    static let down: [Step] = [(1, 0), (1, 0.46), (0.62, 0.73), (0.2, 0.9), (0, 1)]
    static let across: [Step] = [(0.05, 0), (0.17, 0.2), (0.34, 0.38), (0.6, 0.52), (0.85, 0.64), (1, 0.78)]

    /// Takes away of what is drawn there.
    static func melt(_ canvas: CGContext, _ width: Int, _ height: Int) {
        canvas.saveGState()
        canvas.setBlendMode(.destinationIn)
        // CoreGraphics counts from below.
        for (steps, start, end) in [(down, CGPoint(x: 0, y: height), CGPoint.zero), (across, CGPoint.zero, CGPoint(x: width, y: 0))] {
            let colours = steps.map { CGColor(srgbRed: 0, green: 0, blue: 0, alpha: $0.alpha) }
            guard let fade = CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB), colors: colours as CFArray, locations: steps.map { CGFloat($0.at) }) else { continue }
            canvas.drawLinearGradient(fade, start: start, end: end, options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
        }
        canvas.restoreGState()
    }

    /// The same for what isn't a finished picture yet, or is drawn because there is none.
    struct Shade: View {
        var body: some View { Melt.gradient(down, .top, .bottom).mask { Melt.gradient(across, .leading, .trailing) } }
    }

    private static func gradient(_ steps: [Step], _ start: UnitPoint, _ end: UnitPoint) -> LinearGradient {
        LinearGradient(stops: steps.map { Gradient.Stop(color: .black.opacity($0.alpha), location: $0.at) }, startPoint: start, endPoint: end)
    }
}

extension View {
    /// Goes over between a whole picture and one that melts, for a picture that is on its way to where the page has a melted one.
    @ViewBuilder func melts(_ isMelted: Bool, if isWanted: Bool) -> some View {
        if isWanted { mask { ZStack { Melt.Shade(); Color.black.opacity(isMelted ? 0 : 1) } } } else { self }
    }
}
