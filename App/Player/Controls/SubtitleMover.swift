import SwiftUI

/// The subtitles are moved with a finger, sized with two or by a corner, and made wider or narrower by a side, on a line that stands
/// where they will. The buttons do the same. In Apple's player they go anywhere on the screen, and in mpv as far as that can.
struct SubtitleMover: View {
    let model: PlayerModel
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    let close: () -> Void
    /// While a finger moves it. The film's player hears of it at the end.
    @State private var moving: SubtitleLook?
    /// Where the line was, and how large, when a finger began.
    @State private var startedAt: Double?
    @State private var startedAside: Int?
    @State private var startedWith: SubtitleLook.Place?
    @State private var pausedIt = false
    @GestureState private var drags = false
    @GestureState private var pinches = false
    @GestureState private var pulls = false
    /// Where the middle of the line is wanted while a finger moves it, and where it was when that began.
    @State private var wanted: CGPoint?
    @State private var began: CGPoint?
    /// The sides of the box when a finger began to pull at one, and how the room above and below was shared out.
    @State private var sides: (at: ClosedRange<Double>, y: Double)?
    /// What the line takes at the moment, and where its middle is.
    @State private var fit: SubtitleSpread?
    @State private var middle = CGPoint.zero
    @Environment(\.theme) private var theme

    var body: some View {
        let look = moving ?? model.choices.subtitleLook, bottom = bottom(look)
        let isLow = (goesAnywhere ? began?.y ?? middle.y : bottom) > layout.size.height * 0.5
        ZStack {
            Color.black.opacity(0.3).ignoresSafeArea().contentShape(Rectangle()).onTapGesture {}.accessibilityHidden(true)
            if goesAnywhere {
                block(look)
            } else {
                line(look).frame(maxHeight: .infinity, alignment: .bottom).padding(.bottom, max(0, layout.size.height - bottom))
            }
            VStack(spacing: 0) {
                if !isLow { Spacer(minLength: 0) }
                controls(look)
                if isLow { Spacer(minLength: 0) }
            }
            .padding(.horizontal, layout.side)
            .padding(.top, layout.top)
            .padding(.bottom, max(20, layout.safe.bottom + 6))
            // The whole screen is for the line while a finger has it.
            .opacity(isHeld ? 0 : 1)
            .animation(.easeOut(duration: 0.16), value: isHeld)
        }
        .coordinateSpace(.named(Self.space))
        .contentShape(Rectangle())
        .gesture(drag.simultaneously(with: pinch))
        // Also when the system takes the finger away.
        .onChange(of: drags || pinches || pulls) { if !$1, goesAnywhere { drop() } }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .onAppear {
            model.moveSubtitles(true)
            if !model.paused { model.hold(); pausedIt = true }
        }
        .onDisappear {
            model.moveSubtitles(false)
            if pausedIt { model.resume() }
        }
    }

    // MARK: Anywhere

    private static let space = "mover"

    private var goesAnywhere: Bool { model.usesApple }

    /// Whether a finger changes it at the moment.
    private var isHeld: Bool { wanted != nil || sides != nil }

    /// Pictures come as they are, so their lines can't be put together.
    private var widens: Bool { goesAnywhere && kind != .pictures }

    private func block(_ look: SubtitleLook) -> some View {
        let place = look[isUpright], drawn = drawn(look)
        let spot: SubtitleSpot = if let wanted { .middle(wanted) }
            else if let x = place.x, let y = place.y { .share(x: x, y: y) }
            else { .foot(x: layout.size.width / 2 + place.aside(isUpright: isUpright) * width, y: bottom(look)) }
        return SubtitleBlock(look: look, screen: layout.size, picture: picture, scale: drawn[isUpright].scale, wide: widens ? place.wide : nil, spot: spot, tell: { (fit, middle) = ($0, $1) }) { box }
            .accessibilityHidden(true)
            .overlay(alignment: .topLeading) {
                // VoiceOver keeps thinking that something a finger has moved is as large as the screen, so each place gets a new one.
                if let fit, !isHeld {
                    let frame = fit.frame(at: middle, in: layout.size)
                    Color.clear
                        .frame(width: frame.width, height: frame.height)
                        .accessibilityElement()
                        .accessibilityLabel("Where subtitles stand")
                        .accessibilityValue(tr("Size \(place.sizeWords), height \(place.heightWords)") + ", \(place.sideWords)")
                        .padding(.leading, max(0, frame.minX)).padding(.top, max(0, frame.minY))
                        .allowsHitTesting(false)
                        .id("\(frame)")
                }
            }
    }

    private var box: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 6).strokeBorder(.white.opacity(0.9), style: .init(lineWidth: 1.5, dash: [6, 5]))
            handle(.topLeading, x: -1, y: -1)
            handle(.topTrailing, x: 1, y: -1)
            handle(.bottomLeading, x: -1, y: 1)
            handle(.bottomTrailing, x: 1, y: 1)
            if widens {
                side(.leading, isRight: false)
                side(.trailing, isRight: true)
            }
        }
    }

    /// A side, between its corners.
    private func side(_ edge: Alignment, isRight: Bool) -> some View {
        Capsule().fill(.white).frame(width: 6, height: 20).shadow(color: .black.opacity(0.5), radius: 2)
            .frame(width: 44)
            .frame(minHeight: 22, maxHeight: .infinity)
            .contentShape(Rectangle())
            .highPriorityGesture(stretch(isRight: isRight))
            .padding(.vertical, 10)
            .offset(x: isRight ? 22 : -22)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: edge)
    }

    /// The letters keep their size, and the other side stays where it is.
    private func stretch(isRight: Bool) -> some Gesture {
        DragGesture(minimumDistance: 1, coordinateSpace: .named(Self.space))
            .updating($pulls) { $1 = true; _ = ($0, $2) }
            .onChanged { move in
                guard let fit else { return }
                if sides == nil {
                    let half = Double(fit.box(at: middle, in: layout.size).width) / 2, x = Double(middle.x)
                    let place = (moving ?? model.choices.subtitleLook)[isUpright]
                    sides = (at: (x - half)...(x + half), y: place.y ?? fit.share(of: middle, in: layout.size).y)
                }
                guard let start = sides else { return }
                let next = fit.stretched(from: start.at, by: Double(move.translation.width), isRight: isRight, in: layout.size)
                let all = max(1, Double(layout.size.width))
                let isUpright = isUpright
                change { look in
                    look[isUpright].put(x: next.middle / all, y: start.y, isUpright: isUpright)
                    look[isUpright].wide = next.wide / all
                }
            }
    }

    /// A corner, which a finger takes also from a little beside it.
    private func handle(_ corner: Alignment, x: Double, y: Double) -> some View {
        Circle().fill(.white).frame(width: 13, height: 13).shadow(color: .black.opacity(0.5), radius: 2)
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
            .highPriorityGesture(pull)
            .offset(x: x * 21, y: y * 21)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: corner)
    }

    /// The line grows around its middle, as fast as the finger leaves that.
    private var pull: some Gesture {
        DragGesture(minimumDistance: 1, coordinateSpace: .named(Self.space))
            .updating($pulls) { $1 = true; _ = ($0, $2) }
            .onChanged { move in change { look in
                let start = startedWith ?? look[isUpright], from = began ?? middle
                (startedWith, began, wanted) = (start, from, from)
                let before = hypot(move.startLocation.x - from.x, move.startLocation.y - from.y)
                look[isUpright].size(start.scale * hypot(move.location.x - from.x, move.location.y - from.y) / max(20, before), from: start)
            } }
    }

    /// Leaves the line where it is.
    private func drop() {
        if let fit, let wanted {
            // Pressed against a side, it stays pressed as much as it was, so its width counts from the finger.
            let y = fit.share(of: fit.middle(near: wanted, in: layout.size), in: layout.size).y, isUpright = isUpright
            change { $0[isUpright].put(x: wanted.x / max(1, layout.size.width), y: y, isUpright: isUpright) }
        }
        (wanted, began, sides, startedAt, startedAside, startedWith) = (nil, nil, nil, nil, nil, nil)
        keep()
    }

    /// One press of a button, in hundredths of the screen.
    private func step(right: Double = 0, down: Double = 0) {
        let share = fit?.share(of: middle, in: layout.size), isUpright = isUpright
        change { look in
            if !look[isUpright].isFree, let share { look[isUpright].put(x: share.x, y: share.y, isUpright: isUpright) }
            look[isUpright].step(right: right, down: down, isUpright: isUpright)
        }
        keep()
    }

    private func widen(_ steps: Double) {
        let share = fit?.share(of: middle, in: layout.size), isUpright = isUpright
        change { look in
            if !look[isUpright].isFree, let share { look[isUpright].put(x: share.x, y: share.y, isUpright: isUpright) }
            look[isUpright].widen(steps, isUpright: isUpright)
        }
        keep()
    }

    // MARK: Where it stands

    private var isUpright: Bool { SubtitleArea.isUpright(shape: model.shape, in: layout.size, fills: model.choices.fills) }

    private var picture: Double { SubtitleArea.picture(shape: model.shape, in: layout.size, fills: model.choices.fills) }

    /// As the film's own lines are drawn.
    private func drawn(_ look: SubtitleLook) -> SubtitleLook {
        SubtitleArea.drawn(look, shape: model.shape, in: layout.size, fills: model.choices.fills, kind: kind, isApple: goesAnywhere)
    }

    /// How wide the whole picture is on the screen, which is what the players count from.
    private var width: Double { max(1, min(layout.size.width, layout.size.height * model.shape)) }

    /// Pictures stay in the middle, because mpv can't move those to the side.
    private var goesAside: Bool { goesAnywhere || !isUpright && kind != .pictures }

    /// The lower edge of the line, from the top.
    private func bottom(_ look: SubtitleLook) -> Double {
        SubtitleArea.foot(shape: model.shape, in: layout.size, below: layout.safe.bottom, place: drawn(look)[isUpright],
                          hasSecond: model.subtitles.contains(where: \.isSecond), fills: model.choices.fills)
    }

    private func line(_ look: SubtitleLook) -> some View {
        let aside = goesAside ? look[false].aside(isUpright: false) : 0
        return SubtitleSample(look: look, picture: picture, scale: min(SubtitleLook.largestInMPV, look[isUpright].scale))
            .padding(.horizontal, 14).padding(.vertical, 6)
            .overlay {
                Rectangle().strokeBorder(.white.opacity(0.9), style: .init(lineWidth: 1.5, dash: [6, 5]))
                corner(.topLeading, x: -4, y: -4)
                corner(.topTrailing, x: 4, y: -4)
                corner(.bottomLeading, x: -4, y: 4)
                corner(.bottomTrailing, x: 4, y: 4)
            }
            .frame(maxWidth: max(60, (aside == 0 ? layout.size.width : width * (1 - 2 * abs(aside))) - 24))
            .offset(x: aside * width)
            .accessibilityElement()
            .accessibilityLabel("Where subtitles stand")
            .accessibilityValue(tr("Size \(look[isUpright].sizeWords), height \(look[isUpright].heightWords)") + (goesAside ? ", \(look[false].sideWords)" : ""))
    }

    private func corner(_ place: Alignment, x: Double, y: Double) -> some View {
        Circle().fill(.white).frame(width: 9, height: 9).offset(x: x, y: y).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: place)
    }

    // MARK: Fingers

    private var drag: some Gesture {
        DragGesture(minimumDistance: 4)
            .updating($drags) { $1 = true; _ = ($0, $2) }
            .onChanged { move in
                guard !goesAnywhere else {
                    let from = began ?? middle
                    began = from
                    wanted = CGPoint(x: min(layout.size.width, max(0, from.x + move.translation.width)), y: min(layout.size.height, max(0, from.y + move.translation.height)))
                    return
                }
                change { look in
                    look[isUpright].leave()
                    let start = startedAt ?? bottom(look)
                    startedAt = start
                    look[isUpright].up = nearest(to: start + move.translation.height, look)
                    guard goesAside else { return }
                    let from = startedAside ?? look[false].side, most = SubtitleLook.Place.farthest * width
                    startedAside = from
                    let aside = Double(from) / 100 * most + move.translation.width
                    // The middle is easy to find again.
                    look[false].side = abs(aside) < 14 ? 0 : Int((aside / most * 100).rounded())
                }
            }
            .onEnded { _ in
                guard !goesAnywhere else { return }
                startedAt = nil
                startedAside = nil
                keep()
            }
    }

    private var pinch: some Gesture {
        MagnifyGesture()
            .updating($pinches) { $1 = true; _ = ($0, $2) }
            .onChanged { pinch in change { look in
                let start = startedWith ?? look[isUpright]
                startedWith = start
                look[isUpright].size(start.scale * pinch.magnification, from: start)
                if goesAnywhere, wanted == nil { (began, wanted) = (middle, middle) }
            } }
            .onEnded { _ in
                guard !goesAnywhere else { return }
                startedWith = nil
                keep()
            }
    }

    /// Which height puts it there. Only a few hundred sums, and right for both ways to hold the device.
    private func nearest(to wanted: Double, _ look: SubtitleLook) -> Int {
        var best = (up: 0, off: Double.infinity), look = look
        for up in SubtitleLook.heights {
            look[isUpright].up = up
            let off = abs(bottom(look) - wanted)
            // The usual place is easy to find again.
            if off < best.off || up == 0 && off < 6 { best = (up, up == 0 && off < 6 ? -1 : off) }
        }
        return best.up
    }

    private func change(_ change: (inout SubtitleLook) -> Void) {
        var look = moving ?? model.choices.subtitleLook
        change(&look)
        moving = look
    }

    private func keep() {
        if let moving { model.setSubtitleLook(moving) }
        moving = nil
    }

    // MARK: Buttons

    private var kind: SubtitleKind { model.subtitles.first(where: \.selected)?.kind ?? .plain }

    #if os(macOS)
    private static let how = tr("Drag to move, pull a corner to resize")
    private var forWhat: String { isUpright ? tr("For high windows, below the film.") : model.hasAnimeSubtitles ? tr("For all anime.") : tr("For every film.") }
    #else
    private static let how = tr("Drag to move, pull a corner to resize")
    private var forWhat: String { isUpright ? tr("For upright. Sideways has its own place.") : tr("For sideways. Upright has its own place.") }
    #endif

    private func heading(_ look: SubtitleLook) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(widens ? tr("Drag to move, pull a corner to resize or a side to widen") : Self.how).lettering(16, .bold)
            Text(kind.words(look) ?? forWhat).lettering(14).foregroundStyle(theme.muted)
        }
        .fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder private func buttons(_ look: SubtitleLook) -> some View {
        if look[isUpright] != .init() {
            Button("Reset") { change { $0[isUpright] = .init() }; keep() }.buttonStyle(.theme(.quiet, height: 40, padding: 14))
                .accessibilityLabel("Reset size and place")
        }
        if kind != .pictures {
            Button { open = .letters } label: { Text("Letters") }.buttonStyle(.theme(.quiet, height: 40, padding: 14))
                .accessibilityLabel("Letters and colours")
        }
    }

    private func controls(_ look: SubtitleLook) -> some View {
        let shape = RoundedRectangle(cornerRadius: theme.panelCorner)
        return VStack(alignment: .leading, spacing: 8) {
            if layout.isCompact {
                // Beside the buttons the words would stand in five short lines, and the panel over the box it is about.
                HStack(alignment: .top, spacing: 12) { heading(look); Spacer(minLength: 0); BarClose(close: close) }
                HStack(spacing: 12) { buttons(look) }
            } else {
                HStack(spacing: 12) { heading(look); Spacer(minLength: 0); buttons(look); BarClose(close: close) }
            }
            let parts = layout.isCompact ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .center, spacing: 26))
            parts {
                if look.shapes(kind) {
                    StyleTiles(style: Binding(get: { look.style }, set: { style in change { $0.choose(style) }; keep() })).frame(maxWidth: 360)
                }
                VStack(spacing: 0) {
                    StepLine(text: tr("Size"), value: look[isUpright].sizeWords) { step in change { $0[isUpright].grow(step) }; keep() }
                    if goesAnywhere {
                        StepLine(text: tr("Height"), value: look[isUpright].heightWords) { step(down: -2 * $0) }
                        StepLine(text: tr("Sideways", "place"), value: look[isUpright].sideWords) { step(right: 2 * $0) }
                        if widens { StepLine(text: tr("Width"), value: look[isUpright].wideWords) { widen($0) } }
                    } else {
                        StepLine(text: tr("Height"), value: look[isUpright].heightWords) { step in change { $0[isUpright].leave(); $0[isUpright].up += Int(step) * 5 }; keep() }
                        if goesAside { StepLine(text: tr("Sideways", "place"), value: look[false].sideWords) { step in change { $0[false].leave(); $0[false].side += Int(step) * 5 }; keep() } }
                    }
                }
            }
        }
        .foregroundStyle(theme.text)
        .padding(14)
        .background(theme.sheet, in: shape)
        .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
        .contentShape(shape)
        .onTapGesture {}
        .gesture(DragGesture())       // the line doesn't follow a finger here
        .frame(maxWidth: 720)
    }
}
