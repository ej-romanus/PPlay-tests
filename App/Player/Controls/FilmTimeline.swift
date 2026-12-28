import SwiftUI

/// The time changes several times a second. Only this view reads it, so the other controls are not drawn again each time.
struct FilmTimeline: View {
    let model: PlayerModel
    let previews: Previews
    let skipper: Skipper
    let layout: PlayerLayout
    @Binding var dragging: Bool
    let touch: () -> Void

    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep
    /// At the end of the line: the film's length, or else what is left of it.
    @AppStorage("TimelineShowsLength") private var showsLength = false
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @GestureState private var isHeld = false

    /// The finger that is on it.
    private var scrub: Scrub? { previews.scrub }
    /// The pointer over it, before anyone presses.
    private var glance: Scrub? { isHeld || scrub != nil ? nil : previews.glance }

    var body: some View {
        let duration = model.duration, time = scrub?.to ?? model.time
        HStack(spacing: 16) {
            track(time, duration)
            if duration > 0 {
                Button { showsLength.toggle(); touch() } label: {
                    Text(Clock.text(showsLength ? duration : duration - time)).frame(minHeight: 44)
                }
                .buttonStyle(.press)
                .accessibilityLabel(showsLength ? tr("Length") : tr("Time left"))
                .accessibilityValue(TimelinePlace.spoken(showsLength ? duration : duration - time))
                .accessibilityHint("Shows the other one")
            }
        }
        .lettering(14, .semibold)
        .monospacedDigit()
        .lineLimit(1)
        .frame(minHeight: 44)
        // A film runs from left to right in every language.
        .environment(\.layoutDirection, .leftToRight)
        .onChange(of: isHeld) { if !isHeld, scrub != nil { letGo() } }       // the system took the finger
        .onDisappear {
            letGo()
            previews.glance = nil
        }
    }

    private func track(_ time: TimeInterval, _ duration: TimeInterval) -> some View {
        GeometryReader { area in
            let width = area.size.width, at = width * TimelinePlace.part(time, of: duration)
            // The line is thin, so it grows while a finger is on it.
            let thick = isHeld ? theme.timeline + 5 : glance != nil ? theme.timeline + 3 : theme.timeline
            ZStack(alignment: .leading) {
                Capsule().fill(theme.dockTrack).frame(height: thick)
                LoadedPart(model: model, width: width, thick: thick)
                Capsule().fill(theme.dockAccent).frame(width: at, height: thick)
                ChapterGaps(places: TimelinePlace.gaps(model.chapters, duration: duration), width: width, thick: thick)
                SkipMarks(skipper: skipper, duration: duration, width: width, below: thick / 2 + 5)
                if let glance {
                    Capsule().fill(theme.dockText).frame(width: 3, height: thick + 8)
                        .offset(x: width * TimelinePlace.part(glance.to, of: duration) - 1.5)
                }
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
            .frame(width: width, height: area.size.height, alignment: .leading)
            .animation(Motion.quick(reduced: reducesMotion), value: isHeld)
            .animation(Motion.quick(reduced: reducesMotion), value: glance == nil)
            .contentShape(Rectangle())
            .sensoryFeedback(.selection, trigger: scrub.flatMap { $0.isFine ? nil : model.chapters.at($0.to)?.start }) { $0 != nil && $1 != nil }
            .gesture(dragging(over: width, duration))
            .onContinuousHover { pointer in
                if case .active(let place) = pointer, duration > 0 {
                    previews.glance = Scrub(at: place.x, width: width, duration: duration)
                } else {
                    previews.glance = nil
                }
            }
            .overlay {
                if let scrub, !scrub.isFine || previews.isOff {
                    OverFinger(x: at, y: layout.isTall ? -29 : -15) { bubble(scrub) }.allowsHitTesting(false)
                } else if let glance {
                    OverFinger(x: width * TimelinePlace.part(glance.to, of: duration), y: -15) { bubble(glance, isGlance: true) }.allowsHitTesting(false)
                }
            }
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

    /// The picture and the time at the finger, and the chapter it is in, over the timeline.
    private func bubble(_ scrub: Scrub, isGlance: Bool = false) -> some View {
        let part = skipper.parts.first { scrub.to >= $0.start && scrub.to < $0.end }?.kind.name
        let name = part ?? model.chapters.at(scrub.to)?.title ?? ""
        let way = (scrub.to < scrub.from ? "−" : "+") + Clock.text(abs(scrub.to - scrub.from))
        // A pointer hasn't taken hold of the film, so nothing is to be let go.
        let stays = scrub.stays && !isGlance, more = isGlance ? name : name.isEmpty ? way : "\(way), \(name)"
        return VStack(spacing: 6) {
            if !stays, !previews.isOff, let picture = previews.current { PreviewPicture(picture: picture, width: layout.isBig ? 268 : 208, border: 2) }
            VStack(spacing: 0) {
                Text(stays ? tr("Let go here to stay") : Clock.text(scrub.to)).lettering(stays ? 15 : 17, .bold)
                if !stays, !more.isEmpty { Text(more).lettering(13, .semibold).foregroundStyle(Tone.filmMuted) }
            }
                .lineLimit(1)
                .onFilm()
                .padding(.vertical, 3)
        }
    }

    private func dragging(over width: Double, _ duration: TimeInterval) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($isHeld) { _, held, _ in held = true }
            .onChanged { finger in
                previews.scrub = moved(finger, width, duration)
                if !dragging { dragging = true }
            }
            .onEnded { finger in
                let scrub = moved(finger, width, duration)
                if !scrub.stays { model.drag(to: scrub.to) }
                letGo()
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

/// Lines below the timeline for the opening, the recap and the credits. They only change when more is known about the film.
private struct SkipMarks: View {
    let skipper: Skipper
    let duration: TimeInterval
    let width, below: Double
    @Environment(\.theme) private var theme

    var body: some View {
        if duration > 0 {
            ForEach(skipper.parts, id: \.start) { part in
                let from = TimelinePlace.part(part.start, of: duration), to = TimelinePlace.part(part.end, of: duration)
                Capsule().fill(theme.dockText).opacity(0.75).frame(width: max(4, width * (to - from)), height: 2)
                    .offset(x: width * from, y: below)
            }
        }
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
