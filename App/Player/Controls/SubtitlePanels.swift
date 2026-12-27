import SwiftUI

/// When subtitles come, over the film, so that it can be heard at once whether it fits.
struct TimingBar: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let touch: () -> Void
    let close: () -> Void

    var body: some View {
        PanelBar(name: "Subtitle timing", layout: layout, widest: 460, close: close) {
            BarHead(name: "Subtitle timing", close: close)
            StepLine(text: words, value: value) { step in
                model.setSubtitleDelay(model.choices.subtitleDelay + step * 0.1)
                touch()
            }
            if model.fitter.state == .looking {
                ActLine(text: "Comparing with the film", icon: .clock, value: "Stop") { model.stopFittingSubtitles(); touch() }
            } else if model.canFitSubtitles {
                ActLine(text: "Fit them to the film", icon: .clock, value: fits) { model.fitSubtitles(asked: true); touch() }
            }
            if model.choices.subtitleTiming != SubtitleTiming() {
                ActLine(text: "Back to how the file has them", icon: .refresh) { model.putSubtitlesBack(); touch() }
            }
        }
    }

    private var fits: String { model.fitter.state == .fits ? "They fit" : "" }

    private var delay: Double { model.choices.subtitleDelay }
    private var words: String {
        if model.choices.subtitleRate != 1 { return "At the film’s speed" }
        return delay == 0 ? "As in the file" : delay > 0 ? "Later than in the file" : "Sooner than in the file"
    }
    private var value: String { "\(delay.formatted(.number.precision(.fractionLength(1)).sign(strategy: .always(includingZero: false)))) s" }
}

/// A second language below the first, for someone who learns it.
struct SecondSubtitlesPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        PanelShell(name: "Second language", layout: layout, note: "Smaller, and below the first.", close: close) {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 4) {
                    IconButton("Back to audio and subtitles", .back) { open = .tracks; touch() }.padding(.leading, -11)
                    PanelHead("Second language")
                }
                if model.subtitles.contains(where: \.selected) {
                    PickLine(text: "None", isOn: !model.subtitles.contains(where: \.isSecond)) { select(0) }
                    ForEach(model.subtitles.filter { !$0.selected }) { track in PickLine(text: track.name, isOn: track.isSecond) { select(track.id) } }
                } else {
                    Text("Choose the first ones before.").lettering(16).foregroundStyle(theme.muted).frame(minHeight: 44)
                }
            }
        }
    }

    private func select(_ id: Int) {
        model.selectSecondSubtitles(id)
        touch()
    }
}

/// The subtitles are moved with a finger and sized with two, on a line that stands where they will. The buttons do the same.
struct SubtitleMover: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let close: () -> Void
    /// While a finger moves it. The film's player hears of it at the end.
    @State private var moving: SubtitleLook?
    /// Where the line was, and how large, when a finger began.
    @State private var startedAt: Double?
    @State private var startedAside: Int?
    @State private var startedWith: Double?
    @State private var pausedIt = false
    @Environment(\.theme) private var theme

    var body: some View {
        let look = moving ?? model.choices.subtitleLook, bottom = bottom(look), isLow = bottom > layout.size.height * 0.5
        ZStack {
            Color.black.opacity(0.3).ignoresSafeArea().contentShape(Rectangle()).onTapGesture {}.accessibilityHidden(true)
            line(look).frame(maxHeight: .infinity, alignment: .bottom).padding(.bottom, max(0, layout.size.height - bottom))
            VStack(spacing: 0) {
                if !isLow { Spacer(minLength: 0) }
                controls(look)
                if isLow { Spacer(minLength: 0) }
            }
            .padding(.horizontal, layout.side)
            .padding(.top, layout.top)
            .padding(.bottom, max(20, layout.safe.bottom + 6))
        }
        .contentShape(Rectangle())
        .gesture(drag.simultaneously(with: pinch))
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

    // MARK: Where it stands

    private var isUpright: Bool { SubtitleArea.isUpright(shape: model.shape, in: layout.size, fills: model.choices.fills) }

    private var picture: Double {
        let whole = layout.size
        return model.choices.fills ? max(whole.height, whole.width / model.shape) : min(whole.height, whole.width / model.shape)
    }

    /// How wide the whole picture is on the screen, which is what the players count from.
    private var width: Double { max(1, min(layout.size.width, layout.size.height * model.shape)) }

    /// Pictures stay in the middle, because mpv can't move those to the side.
    private var goesAside: Bool { !isUpright && kind != .pictures }

    /// The lower edge of the line, from the top.
    private func bottom(_ look: SubtitleLook) -> Double {
        let hasSecond = model.subtitles.contains(where: \.isSecond), place = look[isUpright]
        let area = SubtitleArea.canvas(shape: model.shape, in: layout.size, below: layout.safe.bottom, place: place, hasSecond: hasSecond, fills: model.choices.fills)
        return area.maxY - area.height * Double(100 - place.position(isUpright: isUpright, hasSecond: hasSecond)) / 100 - picture * 28 / 720
    }

    private func line(_ look: SubtitleLook) -> some View {
        let aside = goesAside ? look[false].aside(isUpright: false) : 0
        return SubtitleSample(look: look, picture: picture, scale: look[isUpright].scale)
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
            .accessibilityValue("Size \(look[isUpright].sizeWords), height \(look[isUpright].heightWords)\(goesAside ? ", \(look[false].sideWords)" : "")")
    }

    private func corner(_ place: Alignment, x: Double, y: Double) -> some View {
        Circle().fill(.white).frame(width: 9, height: 9).offset(x: x, y: y).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: place)
    }

    // MARK: Fingers

    private var drag: some Gesture {
        DragGesture(minimumDistance: 4)
            .onChanged { move in change { look in
                let start = startedAt ?? bottom(look)
                startedAt = start
                look[isUpright].up = nearest(to: start + move.translation.height, look)
                guard goesAside else { return }
                let from = startedAside ?? look[false].side, most = SubtitleLook.Place.farthest * width
                startedAside = from
                let aside = Double(from) / 100 * most + move.translation.width
                // The middle is easy to find again.
                look[false].side = abs(aside) < 14 ? 0 : Int((aside / most * 100).rounded())
            } }
            .onEnded { _ in
                startedAt = nil
                startedAside = nil
                keep()
            }
    }

    private var pinch: some Gesture {
        MagnifyGesture()
            .onChanged { pinch in change { look in
                let start = startedWith ?? look[isUpright].scale
                startedWith = start
                look[isUpright].scale = start * pinch.magnification
            } }
            .onEnded { _ in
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
    private static let how = "Drag the line to move it"
    private var forWhat: String { isUpright ? "For high windows, below the film." : model.hasAnimeSubtitles ? "For all anime." : "For every film." }
    #else
    private static let how = "Drag to move, pinch to resize"
    private var forWhat: String { isUpright ? "For upright. Sideways has its own place." : "For sideways. Upright has its own place." }
    #endif

    private func controls(_ look: SubtitleLook) -> some View {
        let shape = RoundedRectangle(cornerRadius: theme.panelCorner)
        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(Self.how).lettering(16, .bold)
                    Text(kind.words(look) ?? forWhat)
                        .lettering(14).foregroundStyle(theme.muted)
                }
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                if look[isUpright] != .init() {
                    Button("Reset") { change { $0[isUpright] = .init() }; keep() }.buttonStyle(.theme(.quiet, height: 40, padding: 14))
                        .accessibilityLabel("Reset size and place")
                }
                Button("Done", action: close).buttonStyle(.theme(.main, height: 40, padding: 18))
            }
            let parts = layout.isCompact ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .center, spacing: 26))
            parts {
                if look.shapes(kind) {
                    StyleTiles(style: Binding(get: { look.style }, set: { style in change { $0.choose(style) }; keep() })).frame(maxWidth: 360)
                }
                VStack(spacing: 0) {
                    StepLine(text: "Size", value: look[isUpright].sizeWords) { step in change { $0[isUpright].scale += step * 0.05 }; keep() }
                    StepLine(text: "Height", value: look[isUpright].heightWords) { step in change { $0[isUpright].up += Int(step) * 5 }; keep() }
                    if goesAside { StepLine(text: "Sideways", value: look[false].sideWords) { step in change { $0[false].side += Int(step) * 5 }; keep() } }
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
