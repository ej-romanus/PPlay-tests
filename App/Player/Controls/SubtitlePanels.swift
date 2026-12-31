import SwiftUI

/// When subtitles come, over the film, so that it can be heard at once whether it fits.
struct TimingBar: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let touch: () -> Void
    let close: () -> Void

    var body: some View {
        PanelBar(name: tr("Subtitle timing"), layout: layout, widest: 460, close: close) {
            BarHead(name: tr("Subtitle timing"), close: close)
            StepLine(text: words, value: value) { step in
                model.setSubtitleDelay(model.choices.subtitleDelay + step * 0.1)
                touch()
            }
            if model.fitter.state == .looking {
                ActLine(text: tr("Comparing with the film"), icon: .clock, value: tr("Stop")) { model.stopFittingSubtitles(); touch() }
            } else if model.canFitSubtitles {
                ActLine(text: tr("Fit them to the film"), icon: .clock, value: fits) { model.fitSubtitles(asked: true); touch() }
            }
            if model.choices.subtitleTiming != SubtitleTiming() {
                ActLine(text: tr("Back to how the file has them"), icon: .refresh) { model.putSubtitlesBack(); touch() }
            }
        }
    }

    private var fits: String { model.fitter.state == .fits ? tr("They fit") : "" }

    private var delay: Double { model.choices.subtitleDelay }
    private var words: String {
        if model.choices.subtitleRate != 1 { return tr("At the film’s speed") }
        return delay == 0 ? tr("As in the file") : delay > 0 ? tr("Later than in the file") : tr("Sooner than in the file")
    }
    private var value: String { tr("\(delay.formatted(.number.precision(.fractionLength(1)).sign(strategy: .always(includingZero: false)))) s") }
}

/// A second language below the first, for someone who learns it.
struct SecondSubtitlesPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    /// The lines in the order that they had when the panel opened, so that a tap moves none of them.
    @State private var order: [Int] = []
    @Environment(\.theme) private var theme

    private struct Line: Identifiable {
        var id: Int
        var name: String
        var note = ""
        var isOn = false
        var isLoading = false
    }

    var body: some View {
        let own = own, added = added
        // Only as long a list as this has to scroll by itself, and then only what is seen of it is made.
        let isLong = own.count + added.count > 8
        PanelShell(name: tr("Second language"), layout: layout, note: tr("Smaller, and below the first."), isWhole: isLong, tallest: isLong ? 600 : 390, close: close) {
            PanelBack(tr("Second language"), to: tr("audio and subtitles")) { open = .tracks; touch() }.asPanelTop()
            if !model.subtitles.contains(where: \.selected) {
                Text("Choose the first ones before.").lettering(16).foregroundStyle(theme.muted).frame(minHeight: 44)
            } else if isLong {
                AnyView(ScrollView { LazyVStack(alignment: .leading, spacing: 0) { lines(own, added) }.besideScrollBar() }
                    .barAtTheEdge()
                    .scrollBounceBehavior(.basedOnSize)
                    .fadesBelow()
                    .frame(height: layout.panel == .sheet ? max(180, layout.size.height * 0.4) : nil))
            } else {
                AnyView(VStack(alignment: .leading, spacing: 0) { lines(own, added) })
            }
        }
        .onAppear { order = (own + added).map(\.id) }
    }

    @ViewBuilder private func lines(_ own: [Line], _ added: [Line]) -> some View {
        PickLine(text: tr("None"), isOn: !model.subtitles.contains(where: \.isSecond)) { select(0) }
        ForEach(own) { line($0) }
        if !added.isEmpty {
            Text("From your add-ons").lettering(14, .bold).foregroundStyle(theme.muted).padding(.top, 14).accessibilityAddTraits(.isHeader)
            ForEach(added) { line($0) }
        }
    }

    private func line(_ line: Line) -> some View {
        PickLine(text: line.name, note: line.note, isOn: line.isOn, isLoading: line.isLoading) { select(line.id) }
    }

    /// The film's own and the viewer's files.
    private var own: [Line] {
        let tracks = model.subtitles.filter { $0.label.addon == nil && !$0.selected }, told = ToldTrack.all(tracks)
        return sorted(model.forSecond(tracks)).map { Line(id: $0.id, name: told[$0.id]?.name ?? $0.name, note: told[$0.id]?.note ?? "", isOn: $0.isSecond, isLoading: $0.isLoading) }
    }

    /// Add-ons find hundreds of files, so a line stands for the best one of a language.
    private var added: [Line] {
        sorted(model.forSecond(model.secondFromAddons, most: 0)).map {
            Line(id: $0.id, name: Spoken.name($0.label.language) ?? tr("Other"), isOn: $0.isSecond, isLoading: $0.isLoading)
        }
    }

    private func sorted(_ tracks: [PlayerTrack]) -> [PlayerTrack] { TrackOrder.sorted(tracks, by: order) }

    private func select(_ id: Int) {
        model.selectSecondSubtitles(id)
        touch()
    }
}
