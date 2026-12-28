import SwiftUI

/// What is done to films that nothing was chosen for in the player.
struct PicturePage: View {
    var goBack: (() -> Void)?
    @AppStorage(PictureSettings.Key.preset) private var preset = PicturePreset.plain
    @AppStorage(PictureSettings.Key.motion) private var smoothsMotion = false
    @AppStorage(PictureSettings.Key.hdr) private var hdr = HDRMode.automatic
    @AppStorage(PictureSettings.Key.dolby) private var dolby = DolbyMode.usual
    @AppStorage(PictureSettings.Key.lift) private var lift = HDRLift.off
    @AppStorage(PictureSettings.Key.secondLayer) private var addsSecondLayer = true
    @AppStorage(PictureSettings.Key.bars) private var cutsBars = true

    var body: some View {
        NamedPage(name: "Picture", goBack: goBack) {
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: "Sharper and cleaner") {
                    Card {
                        ChoiceLine(text: "Films start with", choices: PicturePreset.allCases.filter { $0 != .own || !PictureSettings.shaders.isEmpty },
                                   value: $preset, name: \.name)
                        Rule()
                        NavigationLink(value: SettingsStep.shaders) { Line(text: "My shaders", value: Shaders.title(PictureSettings.shaders) ?? "None") }.buttonStyle(.press)
                        Rule()
                        Toggle(isOn: $smoothsMotion) {
                            LineWords(name: "Smoother motion", note: "Uses more battery. In Apple’s player it is for films up to 1280 by 720.")
                        }
                        .toggleStyle(SwitchLook())
                    }
                }
                Remark("\(preset.about). Presets work in both players, and leave films in HDR or 4K as they were made. Your own shaders and the colours work on every film. For one film or series, choose it in the player.")
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: "Black bars") {
                    Card {
                        Toggle(isOn: $cutsBars) {
                            LineWords(name: "Leave out bars that are part of a film", note: "Where that makes the film larger.")
                        }
                        .toggleStyle(SwitchLook())
                    }
                }
                Remark("Films from a Blu-ray often have black above and below them, and old series at their sides. In Apple’s player the film then takes that room.")
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: "Ordinary films in HDR") {
                    Card {
                        if PictureDisplay.showsHDR {
                            ChoiceLine(text: "Show it", choices: HDRLift.allCases, value: $lift, name: \.name)
                            Rule()
                        }
                        NavigationLink(value: SettingsStep.hdrFrames) { HDRFramesLine() }.buttonStyle(.press)
                    }
                }
                if PictureDisplay.showsHDR {
                    Remark("\(lift.about) For films, series and anime that aren’t made in HDR. PPlay does it while they play, in Apple’s player, and it uses more battery. In Low Power Mode it is off. For one title, choose it in the player under Picture.")
                } else {
                    Remark("Collect matched 128×64 SDR and HDR10 frame pairs (.npz) from owned files, web links, or title sources without downloading full films.")
                }
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: "Fine-tune the presets") {
                    Card { PictureStepLines {}.padding(14) }
                }
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: "Shaders on Dolby Vision") {
                    Card { ChoiceLine(text: "Dolby Vision", choices: DolbyMode.allCases, value: $dolby, name: \.name) }
                }
                Remark(dolby.about)
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: "Dolby Vision from 4K Blu-rays") {
                    Card {
                        Toggle(isOn: $addsSecondLayer) {
                            LineWords(name: "Add the extra layer", note: "Uses more battery. Not in Low Power Mode.")
                        }
                        .toggleStyle(SwitchLook())
                    }
                }
                Remark("Some of these films keep part of their picture in a second layer that Apple’s player leaves out. PPlay adds it while no shaders are on. If the device can’t keep up, you see Apple’s picture.")
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: "HDR in mpv") {
                    Card { ChoiceLine(text: "Show it", choices: HDRMode.allCases, value: $hdr, name: \.name) }
                }
                Remark("Dolby Vision and most HDR films play in Apple’s player, which shows them in full. This is for the others.")
            }
        }
    }
}

/// Separate view so live frame-collection progress updates only this row.
private struct HDRFramesLine: View {
    var body: some View {
        let collector = HDRFrameCollector.shared
        let value: String = if let job = collector.job {
            job.summary
        } else if collector.saved.isEmpty {
            ""          // not looked at before their page is opened
        } else {
            collector.saved.count == 1 ? "1 film" : "\(collector.saved.count) films"
        }
        Line(text: "HDR training frames", value: value)
    }
}

/// The shaders for every film that has none of its own.
struct ShadersPage: View {
    var goBack: (() -> Void)?
    @State private var picked = PictureSettings.shaders
    @AppStorage(PictureSettings.Key.preset) private var preset = PicturePreset.plain
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: "My shaders", goBack: goBack, limit: 760) {
            VStack(alignment: .leading, spacing: 13) {
                if !picked.isEmpty {
                    Card {
                        Toggle(isOn: Binding(get: { preset == .own }, set: { preset = $0 ? .own : .plain })) {
                            LineWords(name: "Use them for every film", note: "Unless you chose something else for it in the player.")
                        }
                        .toggleStyle(SwitchLook())
                    }
                }
                ShaderLibrary(picked: $picked).padding(.horizontal, measures.margin)
            }
        }
        .onChange(of: picked) {
            PictureSettings.shaders = picked
            if picked.isEmpty, preset == .own { preset = .plain }
        }
    }
}
