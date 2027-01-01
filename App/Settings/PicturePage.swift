import SwiftUI

/// What is done to films that nothing was chosen for in the player.
struct PicturePage: View {
    var goBack: (() -> Void)?
    @AppStorage(PictureSettings.Key.preset) private var preset = PicturePreset.plain
    @AppStorage(PictureSettings.Key.motion) private var smoothsMotion = false
    @AppStorage(PictureSettings.Key.anime) private var upscalesAnime = PictureSettings.usuallyUpscalesAnime
    @AppStorage(PictureSettings.Key.lift) private var lift = HDRLift.off
    @AppStorage(PictureSettings.Key.bars) private var cutsBars = true
    @AppStorage(PictureSettings.Key.sharpHDR) private var sharpensHDR = true

    var body: some View {
        NamedPage(name: tr("Picture"), goBack: goBack) {
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Sharper and cleaner")) {
                    Card {
                        ChoiceLine(text: tr("Usual picture"), choices: PicturePreset.allCases.filter { $0 != .own || !PictureSettings.shaders.isEmpty },
                                   value: $preset, name: \.name)
                        Rule()
                        NavigationLink(value: SettingsStep.shaders) { Line(text: tr("My shaders"), value: Shaders.title(PictureSettings.shaders) ?? tr("None")) }.buttonStyle(.press)
                        Rule()
                        Toggle(isOn: $smoothsMotion) {
                            LineWords(name: tr("Smoother motion"), note: tr("Uses more battery. In Apple’s player it is for films up to 1280 by 720."))
                        }
                        .toggleStyle(SwitchLook())
                        Rule()
                        Toggle(isOn: $upscalesAnime) {
                            LineWords(name: tr("Upscale anime"), note: tr("Lines as sharp as if they had just been drawn. Older anime keeps its grain and its painted look."))
                        }
                        .toggleStyle(SwitchLook())
                        if upscalesAnime { AnimeLinesSlider().padding(.horizontal, 14).padding(.bottom, 8) }
                    }
                }
                if upscalesAnime { Remark(tr("“Upscale anime” works in Apple’s player, for anime up to 1080p without HDR that is shown clearly larger than it is, and takes the place of presets and your own shaders there.")) }
                Remark(tr("\(preset.about). Presets work in both players, and leave films in HDR or 4K as they were made. Your own shaders and the colours work on every film. For one film or series, choose it in the player."))
            }
            ContrastAndGrain()
            VStack(alignment: .leading, spacing: 13) {
                HomeSection(name: tr("Size of the picture")) {
                    Card {
                        Toggle(isOn: $sharpensHDR) {
                            LineWords(name: tr("Sharper in HDR and Dolby Vision too"), note: tr("Uses more battery. Not in Low Power Mode."))
                        }
                        .toggleStyle(SwitchLook())
                    }
                }
                Remark(tr("Keeps the finest detail when a film is larger or smaller than this screen. HDR films keep their own brightness."))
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
                Remark(tr("Films from a Blu-ray often have black bars that belong to the file. PPlay cuts them off, so the film fills more of the screen."))
            }
            if PictureDisplay.showsHDR {
                VStack(alignment: .leading, spacing: 13) {
                    HomeSection(name: tr("Ordinary films in HDR")) {
                        Card { ChoiceLine(text: tr("Strength"), choices: HDRLift.allCases, value: $lift, name: \.name) }
                    }
                    Remark(tr("\(lift.about) Makes the lights of films, series and anime without HDR shine. It uses more battery. You can change it for one title in the player, under Picture."))
                }
            }
            Remark(tr("Contrast, grain and HDR work in Apple’s player, and are off in Low Power Mode."))
            PictureForExperts()
        }
    }
}

/// Views of their own, because an iPad's stack has no room for one page with all of it.
private struct ContrastAndGrain: View {
    @AppStorage(PictureSettings.Key.room) private var room = FilmRoom.usual
    @AppStorage(PictureSettings.Key.grain) private var grain = FilmGrain.off

    @ViewBuilder var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: tr("Contrast")) {
                Card { ChoiceLine(text: tr("Room you watch in"), choices: FilmRoom.allCases, value: $room, name: \.name) }
            }
            Remark(tr("\(room.about) Films are finished in a dark room, and Apple’s player makes their dark parts brighter for daylight. Works on films without HDR."))
        }
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: tr("Film grain")) {
                Card { ChoiceLine(text: tr("Add grain"), choices: FilmGrain.allCases, value: $grain, name: \.name) }
            }
            Remark(tr("Streaming removes a film’s fine grain, and faces can look like plastic. This puts some back. Works on films without HDR, not on animation."))
        }
    }
}

private struct PictureForExperts: View {
    @AppStorage(PictureSettings.Key.hdr) private var hdr = HDRMode.automatic
    @AppStorage(PictureSettings.Key.dolby) private var dolby = DolbyMode.usual
    @AppStorage(PictureSettings.Key.secondLayer) private var addsSecondLayer = true
    @Environment(\.measures) private var measures

    @ViewBuilder var body: some View {
        Text("For experts").titleLettering(28).padding(.horizontal, measures.margin).padding(.top, 16).accessibilityAddTraits(.isHeader)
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
                Card { ChoiceLine(text: tr("HDR films in mpv"), choices: HDRMode.allCases, value: $hdr, name: \.name) }
            }
            Remark(tr("Dolby Vision and most HDR films play in Apple’s player, which shows them in full. This is for the others."))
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
        NamedPage(name: tr("My shaders"), goBack: goBack) {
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
