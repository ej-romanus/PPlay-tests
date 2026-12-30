import SwiftUI

/// What is done to the sound, for each of the things it can come out of.
struct SoundPage: View {
    var goBack: (() -> Void)?
    @State private var output = SoundOutput.current
    @State private var look = SoundSettings.look(for: .current)
    @AppStorage(SoundSettings.voicesKey) private var keepsVoices = true
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: tr("Sound"), goBack: goBack) {
            VStack(alignment: .leading, spacing: 13) {
                ScrollView(.horizontal) {
                    HStack(spacing: 8) {
                        ForEach(SoundOutput.allCases, id: \.self) { one in Chip(text: one.name, isOn: one == output) { show(one) } }
                    }
                    .padding(.horizontal, measures.margin)
                }
                .scrollIndicators(.hidden)
                Remark(tr("Each output keeps its own settings, so your headphones don’t change the speakers."))
            }
            VStack(alignment: .leading, spacing: 13) {
                Card {
                    ForEach(SoundLook.switches, id: \.name) { one in
                        Toggle(isOn: $look[dynamicMember: one.path]) {
                            if one.note.isEmpty { Text(one.name) } else { LineWords(name: one.name, note: one.note) }
                        }
                        .toggleStyle(SwitchLook())
                        Rule()
                    }
                    step(tr("Louder"), look.boost > 0 ? "+" + look.boost.formatted(.percent.precision(.fractionLength(0))) : tr("Off")) { look.boost(by: $0 * 0.1) }
                    Rule()
                    step(tr("Sound delay"), tr("\(look.delay.formatted(.number.precision(.fractionLength(2)))) s")) { look.delay(by: $0 * 0.05) }
                }
                Remark(tr("Dolby Atmos and DTS:X play as ordinary surround while one of these is on."))
            }
            Card {
                Toggle(isOn: $look.spatial) {
                    LineWords(name: tr("Spatial audio for stereo"), note: tr("Lets headphones that can do it spread stereo around you."))
                }
                .toggleStyle(SwitchLook())
                Rule()
                Toggle(isOn: $keepsVoices) {
                    LineWords(name: tr("Natural voices at other speeds"), note: tr("Off, a faster film sounds higher and a slower one lower. This counts for every output."))
                }
                .toggleStyle(SwitchLook())
            }
        }
        .onChange(of: look) { SoundSettings.keep(look, for: output) }
    }

    private func show(_ next: SoundOutput) {
        output = next
        look = SoundSettings.look(for: next)
    }

    private func step(_ text: String, _ value: String, _ step: @escaping (Double) -> Void) -> some View {
        StepLine(text: text, value: value, step: step).padding(.horizontal, 14).padding(.vertical, 5)
    }
}
