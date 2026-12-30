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
    @AppStorage(PictureSettings.Key.room) private var room = FilmRoom.bright
    @AppStorage(PictureSettings.Key.grain) private var grain = FilmGrain.off
    @AppStorage(PictureSettings.Key.sharpHDR) private var sharpensHDR = false

    var body: some View {
        NamedPage(name: tr("Picture"), goBack: goBack) {
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Sharper and cleaner")) {
                    Card {
                        ChoiceLine(text: tr("Films start with"), choices: PicturePreset.allCases.filter { $0 != .own || !PictureSettings.shaders.isEmpty },
                                   value: $preset, name: \.name)
                        Rule()
                        NavigationLink(value: SettingsStep.shaders) { Line(text: tr("My shaders"), value: Shaders.title(PictureSettings.shaders) ?? tr("None")) }.buttonStyle(.press)
                        Rule()
                        Toggle(isOn: $smoothsMotion) {
                            LineWords(name: tr("Smoother motion"), note: tr("Uses more battery. In Apple’s player it is for films up to 1280 by 720."))
                        }
                        .toggleStyle(SwitchLook())
                    }
                }
                Remark(tr("\(preset.about). Presets work in both players, and leave films in HDR or 4K as they were made. Your own shaders and the colours work on every film. For one film or series, choose it in the player."))
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Contrast")) {
                    Card { ChoiceLine(text: tr("Ordinary films are for a"), choices: FilmRoom.allCases, value: $room, name: \.name) }
                }
                Remark(tr("\(room.about) Studios finish films in the dark, and Apple brightens their shade for daylight. For films that aren’t in HDR, in Apple’s player. In Low Power Mode it is off."))
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Film grain")) {
                    Card { ChoiceLine(text: tr("Add grain"), choices: FilmGrain.allCases, value: $grain, name: \.name) }
                }
                Remark(tr("Streams lose the fine grain of a film, which makes faces and dark places look too smooth. This adds some like it. For films that aren’t in HDR and aren’t drawn, in Apple’s player. In Low Power Mode it is off."))
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Size of the picture")) {
                    Card {
                        Toggle(isOn: $sharpensHDR) {
                            LineWords(name: tr("Sharper in HDR and Dolby Vision too"), note: tr("Uses more battery. Not in Low Power Mode."))
                        }
                        .toggleStyle(SwitchLook())
                    }
                }
                Remark(tr("A film in 4K has more dots than this screen, and most others have fewer. PPlay sizes ordinary ones itself, which keeps nearly all of the finest detail that the screen can show. In HDR and Dolby Vision Apple still shows the picture, with the film’s own brightness."))
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Black bars")) {
                    Card {
                        Toggle(isOn: $cutsBars) {
                            LineWords(name: tr("Leave out bars that are part of a film"), note: tr("Where that makes the film larger."))
                        }
                        .toggleStyle(SwitchLook())
                    }
                }
                Remark(tr("Films from a Blu-ray often have black above and below them, and old series at their sides. In Apple’s player the film then takes that room."))
            }
            if PictureDisplay.showsHDR {
                VStack(alignment: .leading, spacing: 13) {
                    HomeSection(name: tr("Ordinary films in HDR")) {
                        Card { ChoiceLine(text: tr("Show it"), choices: HDRLift.allCases, value: $lift, name: \.name) }
                    }
                    Remark(tr("\(lift.about) For films, series and anime that aren’t made in HDR. PPlay does it while they play, in Apple’s player, and it uses more battery. In Low Power Mode it is off. For one title, choose it in the player under Picture."))
                }
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Fine-tune the presets")) {
                    Card { PictureStepLines {}.padding(14) }
                }
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Shaders on Dolby Vision")) {
                    Card { ChoiceLine(text: tr("Dolby Vision"), choices: DolbyMode.allCases, value: $dolby, name: \.name) }
                }
                Remark(dolby.about)
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Dolby Vision from 4K Blu-rays")) {
                    Card {
                        Toggle(isOn: $addsSecondLayer) {
                            LineWords(name: tr("Add the extra layer"), note: tr("Uses more battery. Not in Low Power Mode."))
                        }
                        .toggleStyle(SwitchLook())
                    }
                }
                Remark(tr("Some of these films keep part of their picture in a second layer that Apple’s player leaves out. PPlay adds it while no shaders are on. If the device can’t keep up, you see Apple’s picture."))
            }
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("HDR in mpv")) {
                    Card { ChoiceLine(text: tr("Show it"), choices: HDRMode.allCases, value: $hdr, name: \.name) }
                }
                Remark(tr("Dolby Vision and most HDR films play in Apple’s player, which shows them in full. This is for the others."))
            }
        }
    }
}

/// The shaders for every film that has none of its own.
struct ShadersPage: View {
    var goBack: (() -> Void)?
    @State private var picked = PictureSettings.shaders
    @AppStorage(PictureSettings.Key.preset) private var preset = PicturePreset.plain
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: tr("My shaders"), goBack: goBack, limit: 760) {
            VStack(alignment: .leading, spacing: 13) {
                if !picked.isEmpty {
                    Card {
                        Toggle(isOn: Binding(get: { preset == .own }, set: { preset = $0 ? .own : .plain })) {
                            LineWords(name: tr("Use them for every film"), note: tr("Unless you chose something else for it in the player."))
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
