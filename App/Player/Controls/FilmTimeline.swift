import SwiftUI

/// The time changes several times a second. Only this view reads it, so the other controls are not drawn again each time.
struct FilmTimeline: View {
    let model: PlayerModel
    let previews: Previews
    let skipper: Skipper
    let layout: PlayerLayout
    /// A swipe across the film moves the knob too, and a part that repeats is marked.
    let fingers: Fingers
    /// Tells of the pictures that come further up, to the first few who could use them.
    var teaches = true
    @Binding var dragging: Bool
    let touch: () -> Void

    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep
    /// At the end of the line: where the film is, or else what is left of it.
    @AppStorage("TimelineShowsLength") private var showsPlace = false
    /// How many drags were told of the pictures further up.
    @AppStorage("ScrubHints") private var hints = 0
    /// The finger looks for a place, and didn't just tap.
    @State private var isLooking = false
    /// When the finger let go.
    @State private var letGoAt = ContinuousClock.now
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @GestureState private var isHeld = false

    /// The finger that is on it.
    private var scrub: Scrub? { previews.scrub }
    /// The pointer over it, before anyone presses.
    private var glance: Scrub? { isHeld || scrub != nil ? nil : previews.glance }

    var body: some View {
        let duration = model.duration, time = scrub?.to ?? fingers.movesTo ?? model.time
        HStack(spacing: 16) {
            track(time, duration)
            if duration > 0 { clock(time, duration) }
        }
        .lettering(14, .semibold)
        .monospacedDigit()
        .lineLimit(1)
        .frame(minHeight: 44)
        // A film runs from left to right in every language.
        .environment(\.layoutDirection, .leftToRight)
        .onChange(of: isHeld) { if !isHeld, scrub != nil { letGo() } }       // the system took the finger
        .task(id: isHeld) {
            isLooking = false
            guard isHeld else { return }
            try? await Task.sleep(for: .milliseconds(800))
            if !Task.isCancelled { isLooking = true }
        }
        .onChange(of: scrub?.isFine) { if scrub?.isFine == true, hints < Self.mostHints { hints = Self.mostHints } }
        // The picture that was let go of stays until the film is there. Mostly that is at once, and then nothing fades either.
        .onChange(of: model.isLanding) {
            guard !model.isLanding else { return }
            withAnimation(letGoAt.duration(to: .now) < .milliseconds(150) ? nil : Motion.quick(reduced: reducesMotion)) { previews.hasLanded() }
        }
        .task(id: previews.landing?.scrub) {
            guard previews.landing != nil else { return }
            try? await Task.sleep(for: .seconds(6))
            if !Task.isCancelled { previews.hasLanded() }
        }
        .onDisappear {
            letGo()
            previews.glance = nil
            previews.hasLanded()
        }
    }

    private static let mostHints = 3
    private var showsHint: Bool { teaches && isLooking && hints < Self.mostHints && !previews.isOff && previews.current != nil }

    /// Over a text that never changes and has room for all of them, or the line would grow and shrink under the finger. No theme's digits are
    /// wider than its zero.
    private func clock(_ time: TimeInterval, _ duration: TimeInterval) -> some View {
        let whole = Clock.text(duration), zeros = String(whole.map { $0.isNumber ? "0" : $0 }), hasBoth = showsPlace && layout.hasWords
        return Button { showsPlace.toggle(); touch() } label: {
            Text(hasBoth ? "\(zeros) / \(zeros)" : zeros).hidden().accessibilityHidden(true)
                .overlay(alignment: .trailing) {
                    Group {
                        if hasBoth {
                            Text(Clock.text(time)) + Text(" / " + whole).foregroundStyle(theme.dockText.opacity(0.7))
                        } else {
                            Text(Clock.text(showsPlace ? time : duration - time))
                        }
                    }
                    .fixedSize()
                }
                .frame(minHeight: 44)
        }
        .buttonStyle(.press)
        .accessibilityLabel(showsPlace ? tr("Time elapsed") : tr("Time left"))
        .accessibilityValue(showsPlace ? tr("\(TimelinePlace.spoken(time)) of \(TimelinePlace.spoken(duration))") : TimelinePlace.spoken(duration - time))
        .accessibilityHint("Shows the other one")
    }

    private func track(_ time: TimeInterval, _ duration: TimeInterval) -> some View {
        GeometryReader { area in
            let width = area.size.width, at = width * TimelinePlace.part(time, of: duration)
            // Named with their kinds, or the compiler takes too long.
            let chapter: TimeInterval? = scrub.flatMap { $0.isFine ? nil : model.chapters.at($0.to)?.start }
            let isHome: Bool? = scrub.flatMap { $0.isFine ? nil : $0.stays }
            line(at: at, duration, width: width)
                .frame(width: width, height: area.size.height, alignment: .leading)
                .animation(Motion.quick(reduced: reducesMotion), value: isHeld)
                .animation(Motion.quick(reduced: reducesMotion), value: glance == nil)
                .contentShape(Rectangle())
                .feels(.step, when: chapter) { $0 != nil && $1 != nil }
                // One feels it when the finger is back where it began.
                .feels(.step, when: isHome) { $0 == false && $1 == true }
                .gesture(dragging(over: width, duration))
                .onContinuousHover { pointer in
                    if case .active(let place) = pointer, duration > 0 {
                        previews.glance = Scrub(at: place.x, width: width, duration: duration)
                    } else {
                        previews.glance = nil
                    }
                }
                .overlay { overLine(at: at, duration, width: width) }
        }
        .frame(height: 44)
        .disabled(duration <= 0)
        .accessibilityElement()
        .accessibilityLabel("Timeline")
        .accessibilityValue(duration > 0 ? tr("\(TimelinePlace.spoken(time)) of \(TimelinePlace.spoken(duration))") : TimelinePlace.spoken(time))
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: model.skip(TimeInterval(step))
            case .decrement: model.skip(-TimeInterval(step))
            @unknown default: return
            }
            touch()
        }
    }

    private func line(at: Double, _ duration: TimeInterval, width: Double) -> some View {
        // The line is thin, so it grows while a finger is on it.
        let thick: Double = isHeld ? theme.timeline + 5 : glance != nil ? theme.timeline + 3 : theme.timeline
        return ZStack(alignment: .leading) {
            Capsule().fill(theme.dockTrack).frame(height: thick)
            LoadedPart(model: model, width: width, thick: thick)
            Capsule().fill(theme.dockAccent).frame(width: at, height: thick)
            ChapterGaps(places: TimelinePlace.gaps(model.chapters, duration: duration), width: width, thick: thick)
            SkipMarks(skipper: skipper, duration: duration, width: width, below: thick / 2 + 5).opacity(isHeld || glance != nil ? 1 : 0)
            if let glance {
                Capsule().fill(theme.dockText).frame(width: 3, height: thick + 8)
                    .offset(x: width * TimelinePlace.part(glance.to, of: duration) - 1.5)
            }
            LoopMarks(fingers: fingers, duration: duration, width: width, thick: thick)
            theme.knobShape(theme.knob).fill(theme.dockAccent)
                .frame(width: theme.knob, height: theme.knob)
                .scaleEffect(isHeld ? 1.25 : 1)
                .offset(x: at - theme.knob / 2)
            if let scrub {
                theme.knobShape(16).strokeBorder(theme.dockText, lineWidth: 3)
                    .frame(width: 16, height: 16)
                    .offset(x: width * TimelinePlace.part(scrub.from, of: duration) - 8)
            }
        }
    }

    /// The bubble of the finger, or else the pointer's, or that of the place that the film is on its way to.
    @ViewBuilder private func overLine(at: Double, _ duration: TimeInterval, width: Double) -> some View {
        let high: Double = layout.isTall ? -29 : -15
        if let scrub, !scrub.isFine || previews.isOff {
            OverFinger(x: at, y: high) { bubble(scrub, previews.current) }.allowsHitTesting(false)
        } else if let glance {
            OverFinger(x: width * TimelinePlace.part(glance.to, of: duration), y: -15) { bubble(glance, previews.current, isGlance: true) }.allowsHitTesting(false)
        } else if scrub == nil, let landing = previews.landing {
            OverFinger(x: width * TimelinePlace.part(landing.scrub.to, of: duration), y: high) { bubble(landing.scrub, landing.picture) }
                .allowsHitTesting(false)
                .transition(.asymmetric(insertion: .identity, removal: .opacity))
        }
    }

    /// The picture and the time at the finger, and the chapter it is in, over the timeline.
    private func bubble(_ scrub: Scrub, _ picture: CGImage?, isGlance: Bool = false) -> some View {
        let part = skipper.parts.first { scrub.to >= $0.start && scrub.to < $0.end }?.kind.name
        let name = part ?? model.chapters.at(scrub.to)?.title ?? ""
        let way = (scrub.to < scrub.from ? "−" : "+") + Clock.text(abs(scrub.to - scrub.from))
        // A pointer hasn't taken hold of the film, so nothing is to be let go. Nor is there a way yet while the finger only rests on the knob.
        let isHome = scrub.stays && !isGlance, more = isHome ? "" : isGlance ? name : name.isEmpty ? way : "\(way), \(name)"
        let stays = isHome && scrub.hasLeft
        return VStack(spacing: 6) {
            if !isHome, !previews.isOff, let picture {
                PreviewPicture(picture: picture, width: layout.isBig ? 268 : 208, border: 2, shape: model.shape).transition(.opacity)
            }
            VStack(spacing: 0) {
                Text(stays ? tr("Let go here to stay") : Clock.text(scrub.to)).lettering(stays ? 15 : 17, .bold)
                if !more.isEmpty { Text(more).lettering(13, .semibold).foregroundStyle(Tone.filmMuted) }
                if showsHint, !isHome, !isGlance { Text(tr("Slide up for small steps")).lettering(13, .medium).foregroundStyle(Tone.filmMuted).transition(.opacity) }
            }
                .lineLimit(1)
                .onFilm()
                .padding(.vertical, 3)
        }
        // Only the first one comes softly. The next ones take its place at once.
        .animation(Motion.quick(reduced: reducesMotion), value: picture == nil)
        .animation(Motion.quick(reduced: reducesMotion), value: showsHint)
    }

    private func dragging(over width: Double, _ duration: TimeInterval) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($isHeld) { _, held, _ in held = true }
            .onChanged { finger in
                previews.hasLanded()
                previews.scrub = moved(finger, width, duration)
                if !dragging {
                    dragging = true
                    Feel.ready()
                }
            }
            .onEnded { finger in
                let scrub = moved(finger, width, duration)
                if showsHint { hints += 1 }
                if !scrub.stays {
                    letGoAt = .now
                    model.drag(to: scrub.to, isPicked: scrub.isFine)
                    if model.isLanding { previews.lands(scrub) }
                }
                letGo()
                // The pointer still stands there, and would keep its picture over the film.
                previews.glance = nil
                touch()
            }
    }

    private func moved(_ finger: DragGesture.Value, _ width: Double, _ duration: TimeInterval) -> Scrub {
        var scrub = scrub ?? Scrub(from: model.time, duration: duration, reach: layout.isBig ? 3 : 2)
        scrub.move(x: finger.location.x, lift: 22 - finger.location.y, width: width)
        return scrub
    }

    private func letGo() {
        previews.scrub = nil
        if dragging { dragging = false }
    }
}

/// Where one chapter ends and the next begins. They only change with the film.
private struct ChapterGaps: View {
    /// From 0 to 1.
    let places: [Double]
    let width, thick: Double
    @Environment(\.theme) private var theme

    var body: some View {
        ForEach(places, id: \.self) { place in
            Rectangle().fill(theme.dockGap).frame(width: 3, height: thick).offset(x: width * place - 1.5)
        }
    }
}

/// Lines below the timeline for the opening, the recap and the credits, for whoever looks for a place. They only change when more is known
/// about the film.
private struct SkipMarks: View {
    let skipper: Skipper
    let duration: TimeInterval
    let width, below: Double
    @Environment(\.theme) private var theme

    var body: some View {
        if duration > 0 {
            ForEach(skipper.parts, id: \.start) { part in
                let from = TimelinePlace.part(part.start, of: duration), to = TimelinePlace.part(part.end, of: duration)
                // A speck says nothing.
                if width * (to - from) >= 6 {
                    Capsule().fill(theme.dockText).opacity(0.75).frame(width: width * (to - from), height: 3).offset(x: width * from, y: below)
                }
            }
        }
    }
}

/// The part that repeats, or its start while the end is still missing. The panel says it in words.
private struct LoopMarks: View {
    let fingers: Fingers
    let duration: TimeInterval
    let width, thick: Double
    @Environment(\.theme) private var theme

    var body: some View {
        if duration > 0 {
            switch fingers.loop {
            case .from(let start): end(at: start)
            case .between(let start, let end):
                let from = width * TimelinePlace.part(start, of: duration), to = width * TimelinePlace.part(end, of: duration)
                Capsule().fill(theme.dockAccent).opacity(0.45).frame(width: max(0, to - from), height: thick + 4).offset(x: from)
                self.end(at: start)
                self.end(at: end)
            case nil: EmptyView()
            }
        }
    }

    private func end(at time: TimeInterval) -> some View {
        Capsule().fill(theme.dockText).frame(width: 3, height: thick + 10).offset(x: width * TimelinePlace.part(time, of: duration) - 1.5)
    }
}

/// Puts one view over the finger, but never past the ends of the timeline.
struct OverFinger: Layout {
    /// The middle of its lower edge.
    var x, y: Double

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize { proposal.replacingUnspecifiedDimensions() }

    func placeSubviews(in area: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let room = ProposedViewSize(width: area.width, height: nil)
        for view in subviews {
            let half = view.sizeThatFits(room).width / 2
            let middle = half * 2 < area.width ? min(area.width - half, max(half, x)) : area.width / 2
            view.place(at: CGPoint(x: area.minX + middle, y: area.minY + y), anchor: .bottom, proposal: room)
        }
    }
}

/// How far the film is loaded, looked at once a second.
private struct LoadedPart: View {
    let model: PlayerModel
    let width, thick: Double
    @Environment(\.theme) private var theme
    @State private var part = 0.0

    var body: some View {
        Capsule().fill(theme.dockLoaded).frame(width: width * part, height: thick)
            .task {
                while !Task.isCancelled {
                    let now = TimelinePlace.part(model.buffered, of: model.duration)
                    if now != part { part = now }
                    try? await Task.sleep(for: .seconds(1))
                }
            }
    }
}
