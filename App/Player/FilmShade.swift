import QuartzCore

/// What darkens the film behind the controls. The picture's own view draws it, so that it lies between the film and its subtitles.
struct FilmShade: Equatable {
    var stops: [Theme.Stop]
    /// How often the picture was turned a quarter to the left. The shade stays upright.
    var turns = 0
    /// How wide the picture is for its height, as it is on the screen, and whether it fills that.
    var shape: Double
    var fills = false

    /// Only behind the bars at both ends, for whoever has to see the film itself.
    var atEnds: FilmShade {
        var shade = self
        shade.stops = stops.map { Theme.Stop(tone: $0.at > 0 && $0.at < 1 ? $0.tone.opacity(0) : $0.tone, at: $0.at) }
        return shade
    }

    /// Where it is in the picture's view, and where its colours start and end there, in parts of it.
    func place(in bounds: CGRect) -> (frame: CGRect, start: CGPoint, end: CGPoint) {
        let turns = (turns % 4 + 4) % 4, isAcross = turns % 2 == 1
        let size = isAcross ? CGSize(width: bounds.height, height: bounds.width) : bounds.size
        guard size.width > 0, size.height > 0 else { return (bounds, .zero, .zero) }
        let whole = Double(size.height), height = min(whole, SubtitleArea.shade(shape: shape, in: size, fills: fills)), rest = (whole - height) / 2
        let frame = isAcross ? bounds.insetBy(dx: rest, dy: 0) : bounds.insetBy(dx: 0, dy: rest)
        // The colours are those of the whole screen, although only a part of it shows them.
        let first = -rest / height, last = 1 + rest / height
        return switch turns {
        case 1: (frame, CGPoint(x: last, y: 0.5), CGPoint(x: first, y: 0.5))
        case 2: (frame, CGPoint(x: 0.5, y: last), CGPoint(x: 0.5, y: first))
        case 3: (frame, CGPoint(x: first, y: 0.5), CGPoint(x: last, y: 0.5))
        default: (frame, CGPoint(x: 0.5, y: first), CGPoint(x: 0.5, y: last))
        }
    }
}

/// In a view with a film. What it is above has a lower `zPosition`, and subtitles have a higher one.
final class FilmShadeLayer: CAGradientLayer {
    static let height = 1.0, aboveIt = 2.0
    private(set) var shade: FilmShade?

    /// `nil` takes it away.
    /// - Parameter fade: how long that takes. As long as for the controls, which come and go with it.
    func show(_ shade: FilmShade?, in canvas: CALayer, animated: Bool, fade: TimeInterval = 0.18) {
        guard shade != self.shade else { return }
        let isNew = self.shade == nil
        self.shade = shade
        if isNew, let shade {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            if superlayer !== canvas {
                zPosition = Self.height
                opacity = 0
                canvas.addSublayer(self)
            }
            isHidden = false
            fill(with: shade)
            CATransaction.commit()
        }
        CATransaction.begin()
        CATransaction.setDisableActions(!animated)
        CATransaction.setAnimationDuration(fade)
        CATransaction.setAnimationTimingFunction(CAMediaTimingFunction(name: .easeOut))
        // Nothing lies over the film once the controls are gone.
        CATransaction.setCompletionBlock { [weak self] in if let self, self.shade == nil { self.isHidden = true } }
        if !isNew, let shade { fill(with: shade) }
        opacity = shade == nil ? 0 : 1
        CATransaction.commit()
    }

    private func fill(with shade: FilmShade) {
        colors = shade.stops.map { CGColor(srgbRed: Double($0.tone.red) / 255, green: Double($0.tone.green) / 255, blue: Double($0.tone.blue) / 255,
                                           alpha: $0.tone.opacity) }
        locations = shade.stops.map { NSNumber(value: $0.at) }
        place()
    }

    /// Whenever its view has another size.
    func place() {
        guard let shade, let superlayer else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        (frame, startPoint, endPoint) = shade.place(in: superlayer.bounds)
        CATransaction.commit()
    }
}
