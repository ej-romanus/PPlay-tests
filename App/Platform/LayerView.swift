import SwiftUI

// A view for layers that are put in their place by hand, which is all that a film needs. Subclasses override `place()`.

#if os(macOS)
class LayerView: NSView {
    override init(frame: NSRect) {
        super.init(frame: frame)
        // Given before `wantsLayer`, the layer is ours and AppKit leaves what is in it alone.
        layer = CALayer()
        layer?.isGeometryFlipped = true
        wantsLayer = true
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not used") }

    /// Where the layers go. From the top, as on iOS.
    var canvas: CALayer { layer! }
    override var isFlipped: Bool { true }
    /// How many pixels of the screen go into a point, or nil while the view isn't on one.
    var pixelScale: CGFloat? { window?.backingScaleFactor }

    /// Behind the controls, over the film.
    let shade = FilmShadeLayer()

    func place() {}

    override func layout() {
        super.layout()
        place()
        shade.place()
    }

    override func setFrameSize(_ size: NSSize) {
        super.setFrameSize(size)
        needsLayout = true
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        needsLayout = true
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        needsLayout = true
    }

    override func viewDidEndLiveResize() {
        super.viewDidEndLiveResize()
        needsLayout = true
    }

    /// The controls above it take the clicks.
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}
#else
class LayerView: UIView {
    /// Where the layers go.
    var canvas: CALayer { layer }
    /// How many pixels of the screen go into a point, or nil while the view isn't on one.
    var pixelScale: CGFloat? { window?.screen.nativeScale }
    /// The Mac's windows change size bit by bit.
    var inLiveResize: Bool { false }

    /// Behind the controls, over the film.
    let shade = FilmShadeLayer()

    func place() {}

    override func layoutSubviews() {
        super.layoutSubviews()
        let old = shade.frame
        place()
        shade.place()
        if shade.shade != nil { shade.followTurn(of: self, from: old) }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        setNeedsLayout()
    }
}
#endif

extension LayerView {
    /// What the home bar takes at the lower edge.
    var below: Double {
        #if os(iOS)
        Double(window?.safeAreaInsets.bottom ?? 0)
        #else
        0
        #endif
    }
}
