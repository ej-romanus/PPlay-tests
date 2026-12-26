import SwiftUI

/// How bright the screen is, at the left edge while the controls show. A swipe on that side of the film does the same without them.
struct BrightnessSlider: View {
    let levels: Levels
    let layout: PlayerLayout
    let touch: () -> Void
    /// `nil` where the screen can't say, and then there is no slider.
    @State private var level: Double?
    /// Where it was when the finger came.
    @State private var start: Double?

    private var length: Double { layout.isBig ? 170 : 88 }

    var body: some View {
        ZStack {
            if let level {
                VStack(spacing: layout.isBig ? 14 : 8) {
                    IconView(.sun, size: layout.isBig ? 24 : 20)
                    ZStack(alignment: .bottom) {
                        Capsule().fill(.white.opacity(0.34))
                        Capsule().fill(.white).frame(height: max(4, length * level))
                    }
                    .frame(width: 4, height: length)
                }
                .onFilm()
                .dynamicTypeSize(.large)
                .frame(width: 44)
                .padding(.vertical, 8)
                .contentShape(Rectangle())
                .gesture(drag)
                .accessibilityElement()
                .accessibilityLabel("Brightness")
                .accessibilityValue(level.formatted(.percent.precision(.fractionLength(0))))
                .accessibilityAdjustableAction { set(level + ($0 == .increment ? 0.1 : -0.1)) }
            }
        }
        .onAppear { level = levels.brightness }
    }

    private var drag: some Gesture {
        DragGesture(minimumDistance: 2)
            .onChanged { finger in
                let from = start ?? level ?? 0
                if start == nil { start = from }
                set(from - finger.translation.height / length)
            }
            .onEnded { _ in
                start = nil
                touch()
            }
    }

    private func set(_ value: Double) {
        let new = max(0, min(1, value)), old = level ?? new
        level = new
        levels.brightness = new
        // The controls stay as long as it moves. Telling them of every step would draw them all again each time.
        if Int(new * 10) != Int(old * 10) { touch() }
    }
}
