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
    @Environment(\.theme) private var theme

    var body: some View {
        PanelShell(name: tr("Second language"), layout: layout, note: tr("Smaller, and below the first."), close: close) {
            VStack(alignment: .leading, spacing: 0) {
                PanelBack(tr("Second language"), to: tr("audio and subtitles")) { open = .tracks; touch() }.asPanelTop()
                if model.subtitles.contains(where: \.selected) {
                    PickLine(text: tr("None"), isOn: !model.subtitles.contains(where: \.isSecond)) { select(0) }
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
