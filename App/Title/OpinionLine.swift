import SwiftUI

/// Asks what the viewer thought of a title: not for me, one thumb up, or two. The lit one takes it back.
struct OpinionLine: View {
    let title: Poster
    /// Letterboxd only knows films.
    let isFilm: Bool
    var prompt = tr("What did you think?")
    @State private var opinions = Opinions.shared
    @State private var answering: Task<Void, Never>?
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let lit = opinions.of(title.id) ?? onLetterboxd
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 14))
        layout {
            Text(prompt).lettering(16, .semibold).foregroundStyle(theme.text).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 8) {
                ForEach(Opinions.Thumb.allCases, id: \.self) { thumb in
                    ThumbButton(thumb: thumb, isLit: lit == thumb, isSaid: opinions.of(title.id) == thumb, isPale: lit != nil && lit != thumb) { tap(thumb) }
                }
            }
            // The icons would grow out of their discs.
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        }
        .accessibilityElement(children: .contain)
        #if DEBUG
        .onAppear { Showcase.thumbs = { tap($0) } }
        #endif
    }

    /// Many stars there are two thumbs here, as long as the viewer says nothing else.
    private var onLetterboxd: Opinions.Thumb? {
        guard isFilm, let rating = Letterboxd.shared.films.film(title.name, release: title.release)?.rating, rating >= 4 else { return nil }
        return .love
    }

    private func tap(_ thumb: Opinions.Thumb) {
        let next = opinions.of(title.id) == thumb ? nil : thumb
        if let next { (next == .love ? Feel.done : .step).play() }
        opinions.say(next, of: title)
        answering?.cancel()
        answering = Task {
            guard await opinions.answer(next, of: title, with: core), !Task.isCancelled else { return }
            AccessibilityNotification.Announcement(tr("More like \(title.name) is on Home")).post()
        }
    }
}

private struct ThumbButton: View {
    let thumb: Opinions.Thumb
    let isLit: Bool
    /// The viewer lit it here, and not with stars on Letterboxd.
    let isSaid: Bool
    /// Another one is lit.
    let isPale: Bool
    let act: () -> Void
    @State private var taps = 0
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private struct Turn {
        var size = 1.0, angle = 0.0
        /// How long ago the dots flew off, in seconds.
        var time = 0.0
    }

    var body: some View {
        Button {
            if !isLit, !reducesMotion { taps += 1 }
            act()
        } label: {
            KeyframeAnimator(initialValue: Turn(), trigger: taps) { turn in
                ChangingIcon(isLit ? on : off, size: 23)
                    .foregroundStyle(isLit ? theme.ink : theme.text)
                    .scaleEffect(turn.size)
                    .rotationEffect(.degrees(thumb == .not ? turn.angle : 0))
                    .frame(width: 44, height: 44)
                    .background(theme.surface, in: .circle)
                    .overlay { if thumb == .love, turn.time > 0, turn.time < Burst.whole { Burst(time: turn.time) } }
            } keyframes: { _ in
                KeyframeTrack(\.size) {
                    CubicKeyframe(0.85, duration: 0.1)
                    SpringKeyframe(1, duration: 0.5, spring: Spring(duration: 0.34, bounce: 0.3))
                }
                KeyframeTrack(\.angle) {
                    CubicKeyframe(-12, duration: 0.1)
                    SpringKeyframe(0, duration: 0.5, spring: Spring(duration: 0.34, bounce: 0.3))
                }
                KeyframeTrack(\.time) {
                    MoveKeyframe(0)
                    LinearKeyframe(Burst.whole, duration: Burst.whole)
                }
            }
        }
        .buttonStyle(.press)
        .opacity(isPale ? 0.45 : 1)
        .animation(.easeOut(duration: 0.18), value: isPale)
        .accessibilityLabel(name)
        .accessibilityAddTraits(isLit ? .isSelected : [])
        .accessibilityHint(isSaid ? tr("Takes it back") : "")
        .helped(name)
        .accessibilityShowsLargeContentViewer { Label { Text(name) } icon: { Image("icon-\(off.rawValue)") } }
    }

    private var name: String {
        switch thumb {
        case .not: tr("Not for me")
        case .like: tr("I like this")
        case .love: tr("Love this")
        }
    }

    private var off: Icon { thumb == .not ? .thumbdown : thumb == .like ? .thumbup : .thumbsup }
    private var on: Icon { thumb == .not ? .thumbdownon : thumb == .like ? .thumbupon : .thumbsupon }
}

/// Eight dots that fly out of two thumbs.
struct Burst: View {
    /// In seconds.
    let time: Double
    @Environment(\.theme) private var theme

    private static let count = 8, flight = 0.42
    /// Until the last one is gone.
    static let whole = 0.46

    var body: some View {
        ZStack {
            ForEach(0..<Self.count, id: \.self) { place in
                let way = Self.way(place, at: time), angle = (Double(place) + 0.5) / Double(Self.count) * 2 * .pi, far = 14 + 16 * way
                Circle().fill(theme.accent).frame(width: 4, height: 4)
                    .scaleEffect(1 - 0.6 * way)
                    .opacity(way > 0 ? 1 - way : 0)
                    .offset(x: cos(angle) * far, y: sin(angle) * far)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    /// How far one of them is, from 0 to 1. They don't all start together, and are fast at first.
    static func way(_ place: Int, at time: Double) -> Double {
        let start = Double(place * 3 % count) / Double(count - 1) * (whole - flight), part = min(1, max(0, (time - start) / flight))
        return 1 - (1 - part) * (1 - part)
    }
}
