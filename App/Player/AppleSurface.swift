import AVFoundation

/// The view Apple's player draws in, with room above the picture for what is drawn over it and for subtitles.
final class AppleSurface: LayerView {
    let video = AVPlayerLayer()
    /// Called with where the picture's layer was before.
    var onLayout: ((CGRect) -> Void)?
    /// How wide the viewer wants the picture to be for its height, or `nil` for the film's own.
    var shape: Double? { didSet { if shape != oldValue { place() } } }
    var fills = false { didSet { if fills != oldValue { place() } } }
    /// How large the film's pictures are, and the black in them that the film is better off without.
    var film = CGSize.zero { didSet { if film != oldValue, bars != .nothing { place() } } }
    var bars = BlackBars.nothing { didSet { if bars != oldValue { place() } } }

    /// Whether the film is larger on this view without its bars. Those on the sides where there is room anyway make no difference.
    func isLarger(without bars: BlackBars) -> Bool {
        guard shape == nil, film.width > 0, film.height > 0, bars != .nothing else { return false }
        return scale(of: bars.film(in: film).size) > scale(of: film) * 1.005
    }

    private func scale(of size: CGSize) -> Double { scale(of: size, fills: fills) }

    private func scale(of size: CGSize, fills: Bool) -> Double {
        let across = bounds.width / size.width, down = bounds.height / size.height
        return fills ? max(across, down) : min(across, down)
    }

    /// Fingers move the view as a whole. iOS then asks for its layout again and again, although nothing in it goes anywhere.
    var isHeld = false { didSet { if !isHeld, hasWaited { place() } } }
    private var hasWaited = false
    private var placedIn = CGSize.zero

    override init(frame: CGRect) {
        super.init(frame: frame)
        canvas.addSublayer(video)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not used") }

    /// Where a picture of this size is on the view. Filled, it goes past the edges, and so do black bars that make the film smaller.
    func picture(for size: CGSize) -> CGRect {
        let size = shape.map { CGSize(width: $0, height: 1) } ?? size
        guard size.width > 0, size.height > 0 else { return bounds }
        let film = isLarger(without: bars) ? bars.film(in: size) : CGRect(origin: .zero, size: size), scale = self.scale(of: film.size)
        return CGRect(x: bounds.midX - film.midX * scale, y: bounds.midY - film.midY * scale, width: size.width * scale, height: size.height * scale)
    }

    /// How much larger the film is when it fills the view than when all of it is seen. `nil` before it is known.
    var growth: Double? {
        let whole = shape.map { CGSize(width: $0, height: 1) } ?? film
        guard whole.width > 0, whole.height > 0, bounds.width > 0, bounds.height > 0 else { return nil }
        let inside = shape == nil ? bars.film(in: whole).size : whole
        func scale(_ fills: Bool) -> Double {
            let all = self.scale(of: whole, fills: fills), without = self.scale(of: inside, fills: fills)
            return without > all * 1.005 ? without : all
        }
        return scale(true) / scale(false)
    }

    /// For fingers that make a film smaller that fills the view: what is past the edges is then there, and nothing looks different yet.
    /// `place()` puts it back.
    func uncrop() {
        guard isHeld, fills, shape == nil, film.width > 0, film.height > 0 else { return }
        hasWaited = true
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        video.videoGravity = .resize
        video.frame = onDots(picture(for: film))
        CATransaction.commit()
    }

    /// They are laid out for a picture at rest.
    func hideSubtitles(_ areHidden: Bool) {
        for layer in canvas.sublayers ?? [] where layer.zPosition >= FilmShadeLayer.aboveIt { layer.opacity = areHidden ? 0 : 1 }
    }

    /// Between two dots of the screen everything in the layer would be a little softer.
    private func onDots(_ place: CGRect) -> CGRect {
        let scale = pixelScale ?? 1
        func whole(_ length: CGFloat) -> CGFloat { (length * scale).rounded() / scale }
        return CGRect(x: whole(place.minX), y: whole(place.minY), width: whole(place.width), height: whole(place.height))
    }

    override func place() {
        if isHeld, placedIn == bounds.size { return hasWaited = true }
        (hasWaited, placedIn) = (false, bounds.size)
        let old = video.frame
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        // Another shape is the layer's own, and the picture is stretched into it. Without its bars a film goes past the edges.
        let isPlaced = shape != nil || isLarger(without: bars)
        video.videoGravity = isPlaced ? .resize : fills ? .resizeAspectFill : .resizeAspect
        video.frame = isPlaced ? onDots(picture(for: film)) : bounds
        video.followTurn(of: self, from: old)
        CATransaction.commit()
        onLayout?(old)
    }
}
