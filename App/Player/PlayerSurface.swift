import SwiftUI

/// Shows the picture of whichever player has the film. A picture can only be in one place, and the last to ask gets it.
struct PlayerSurface {
    let picture: PlatformView?
    /// While the controls show.
    var shade: FilmShade?
    /// How long it takes to come or go.
    var fade = 0.18
    /// For fingers that move the picture, and how often it is turned a quarter to the left.
    var held: HeldPicture?
    var turns = 0

    private func fill(_ stage: PlatformView) {
        guard stage.subviews.first !== picture else { return }
        stage.subviews.forEach { $0.removeFromSuperview() }
        guard let picture else { return }
        picture.frame = stage.bounds
        #if os(macOS)
        picture.autoresizingMask = [.width, .height]
        #else
        picture.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        #endif
        stage.addSubview(picture)
    }

    private func darken(_ context: Context) {
        guard let view = picture as? LayerView else { return }
        view.shade.show(shade, in: view.canvas, animated: context.transaction.animation != nil, fade: fade)
    }
}

#if os(macOS)
extension PlayerSurface: NSViewRepresentable {
    /// The controls above it take the clicks.
    final class Stage: NSView {
        override func hitTest(_ point: NSPoint) -> NSView? { nil }
    }

    func makeNSView(context: Context) -> Stage {
        let stage = Stage()
        stage.wantsLayer = true
        stage.layer?.backgroundColor = .black
        return stage
    }

    func updateNSView(_ stage: Stage, context: Context) {
        fill(stage)
        darken(context)
    }
}

extension CALayer {
    /// A Mac's screen doesn't turn.
    func followTurn(of view: NSView, from old: CGRect) {}
}
#else
extension PlayerSurface: UIViewRepresentable {
    /// SwiftUI says where this is. What moves under a finger is a view inside it, which costs nothing while it stays in its place.
    final class Stage: UIView {
        let holder = UIView()

        override init(frame: CGRect) {
            super.init(frame: frame)
            backgroundColor = .black
            isUserInteractionEnabled = false
            holder.frame = bounds
            holder.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            addSubview(holder)
        }

        @available(*, unavailable) required init?(coder: NSCoder) { fatalError("not used") }

        /// Resizing by itself isn't exact for a view that is moved just then, when the screen turns under a finger.
        override func layoutSubviews() {
            super.layoutSubviews()
            let middle = CGPoint(x: bounds.midX, y: bounds.midY)
            if holder.bounds.size != bounds.size { holder.bounds = CGRect(origin: .zero, size: bounds.size) }
            if holder.center != middle { holder.center = middle }
        }
    }

    func makeUIView(context: Context) -> Stage { Stage() }

    func updateUIView(_ stage: Stage, context: Context) {
        fill(stage.holder)
        held?.view = stage.holder
        held?.turns = turns
        darken(context)
    }
}

extension CALayer {
    /// iOS animates a view when the screen turns, but not the layers inside it. This gives a layer that fills its
    /// view the same animation, or the picture jumps to its new place before the screen has started to turn.
    func followTurn(of view: UIView, from old: CGRect) {
        guard old.width > 1, old.size != bounds.size,
              let key = view.layer.animationKeys()?.last(where: { $0.hasPrefix("bounds.size") }),
              let size = view.layer.animation(forKey: key)?.copy() as? CABasicAnimation,
              let position = size.copy() as? CABasicAnimation else { return }
        size.isAdditive = true
        size.fromValue = CGSize(width: old.width - bounds.width, height: old.height - bounds.height)
        size.toValue = CGSize.zero
        position.keyPath = "position"
        position.isAdditive = true
        position.fromValue = CGPoint(x: old.midX - frame.midX, y: old.midY - frame.midY)
        position.toValue = CGPoint.zero
        add(size, forKey: nil)
        add(position, forKey: nil)
    }
}
#endif
