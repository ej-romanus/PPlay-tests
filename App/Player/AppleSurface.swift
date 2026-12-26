import AVFoundation

/// The view Apple's player draws in, with room above the picture for what is drawn over it and for subtitles.
final class AppleSurface: LayerView {
    let video = AVPlayerLayer()
    /// Called with where the picture's layer was before.
    var onLayout: ((CGRect) -> Void)?
    /// How wide the viewer wants the picture to be for its height, or `nil` for the film's own.
    var shape: Double? { didSet { if shape != oldValue { place() } } }
    var fills = false { didSet { if fills != oldValue { place() } } }

    override init(frame: CGRect) {
        super.init(frame: frame)
        canvas.addSublayer(video)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not used") }

    /// Where a picture of this size is on the view. Filled, it goes past the edges.
    func picture(for size: CGSize) -> CGRect {
        let size = shape.map { CGSize(width: $0, height: 1) } ?? size
        guard size.width > 0, size.height > 0 else { return bounds }
        let across = bounds.width / size.width, down = bounds.height / size.height
        let scale = fills ? max(across, down) : min(across, down)
        let shown = CGSize(width: size.width * scale, height: size.height * scale)
        return CGRect(x: bounds.midX - shown.width / 2, y: bounds.midY - shown.height / 2, width: shown.width, height: shown.height)
    }

    override func place() {
        let old = video.frame
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        // Another shape is the layer's own, and the picture is stretched into it.
        video.videoGravity = shape != nil ? .resize : fills ? .resizeAspectFill : .resizeAspect
        video.frame = shape == nil ? bounds : picture(for: .zero)
        video.followTurn(of: self, from: old)
        CATransaction.commit()
        onLayout?(old)
    }
}
