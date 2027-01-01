import Accessibility
import SwiftUI

/// What is done to the picture: a few ways to choose from, and what anime gets. All the rest is in `MorePicturePanel`.
struct PicturePanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let note: String?
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    @AppStorage(PictureSettings.Key.preset) private var usual = PicturePreset.plain
    /// The lines that were there when the panel opened, so that none moves away under a finger.
    @State private var few: [PicturePreset]?
    /// What the button "for every film" did. Out here, because the lines are laid out twice, once for a panel that scrolls.
    @State private var said: DoneForAll?

    var body: some View {
        let look = model.choices.picture, preset = look.preset ?? usual
        PanelShell(name: tr("Picture"), layout: layout, note: note, close: close) {
            PanelParts(layout: layout, gap: 44) {
                PictureStatus(model: model, touch: touch)
                ForEach(few ?? PicturePreset.few(for: look.kind(model.wishes.now), chosen: preset), id: \.self) { one in
                    PresetLine(preset: one, model: model, isOn: one == preset, open: $open, touch: touch)
                }
            } second: {
                if model.canUpscaleAnime { UpscaleLines(model: model, touch: touch) }
                ActLine(text: tr("More for the picture"), icon: .more, value: look.isPlainApartFromPreset && PictureSettings.steps.areAutomatic ? "" : tr("Changed")) {
                    open = .morePicture
                    touch()
                }
                CompareLines(model: model, touch: touch, close: close)
                UsualLines(model: model, said: $said, touch: touch)
            }
        }
        .onAppear { few = PicturePreset.few(for: look.kind(model.wishes.now), chosen: preset) }
    }
}

/// Every other way to show the film, and each setting by itself. All but smoother motion and what counts for every film is kept for the film or series.
struct MorePicturePanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let note: String?
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    @AppStorage(PictureSettings.Key.preset) private var usual = PicturePreset.plain
    /// Those of the panel before this one. Kept, because picking one of these can change which four those are.
    @State private var few: [PicturePreset]?
    /// What the two buttons "for every film" did, as in `PicturePanel`.
    @State private var said: DoneForAll?
    @State private var saidOfLift: DoneForAll?

    var body: some View {
        let look = model.choices.picture, preset = look.preset ?? usual, few = self.few ?? PicturePreset.few(for: look.kind(model.wishes.now))
        PanelShell(name: tr("More for the picture"), layout: layout, note: note, back: PanelWay(place: tr("picture")) { open = .picture; touch() }, close: close) {
            PanelParts(layout: layout, gap: 44) {
                PanelHead(tr("Adjust"))
                AdjustLines(model: model, open: $open, said: $saidOfLift, touch: touch)
            } second: {
                PanelHead(tr("More presets"))
                ForEach(PicturePreset.allCases.filter { $0 != .own && !few.contains($0) }, id: \.self) { one in
                    PresetLine(preset: one, model: model, isOn: one == preset, open: $open, touch: touch)
                }
                ShaderLines(model: model, open: $open, touch: touch).padding(.top, 18)
                UsualLines(model: model, said: $said, touch: touch)
            }
        }
        .onAppear { self.few = few }
    }
}

private struct PresetLine: View {
    let preset: PicturePreset
    let model: PlayerModel
    let isOn: Bool
    @Binding var open: PlayerPanel?
    let touch: () -> Void

    var body: some View {
        AboutLine(text: preset.name, about: preset == .own ? Shaders.title(model.choices.picture.ownShaders ?? []) ?? preset.about : preset.about, isOn: isOn) {
            // Those are a list of their own.
            if preset == .own { open = .shaders } else { model.changePicture { $0.preset = preset } }
            touch()
        }
    }
}

/// PPlay's network for anime, and how bold it draws.
private struct UpscaleLines: View {
    let model: PlayerModel
    let touch: () -> Void
    /// Read here, so that the panel follows the switch in Settings.
    @AppStorage(PictureSettings.Key.anime) private var upscalesAnime = PictureSettings.usuallyUpscalesAnime

    var body: some View {
        let upscales = model.choices.picture.upscales ?? (model.isAnime && upscalesAnime)
        VStack(alignment: .leading, spacing: 0) {
            PanelSwitch(text: model.isAnime ? tr("Upscale anime") : tr("Upscale cartoon"), icon: .picture,
                        note: model.isAnime ? tr("Lines as sharp as if they had just been drawn. Older anime keeps its grain and its painted look.")
                            : tr("Lines as sharp as if they had just been drawn, for this title only. Not meant for 3D animation."), isOn: upscales) { on in
                model.setUpscaling(on)
                touch()
            }
            if upscales, model.upscalesAnime {
                AnimeLinesSlider { model.pictureSettingsChanged(); touch() }
                LinesNote(model: model)
                SmallWords(tr("For all anime and cartoons."))
            } else {
                // Or someone turns it off for one anime, and it is off for all.
                if model.isAnime { SmallWords(tr("For all anime.")) }
                if upscales { SmallWords(tr("Not used right now. This film is shown at almost its own size, or there is no time for it on this device.")) }
            }
        }
    }
}

/// What is set by itself, whatever the preset does.
private struct AdjustLines: View {
    let model: PlayerModel
    @Binding var open: PlayerPanel?
    @Binding var said: DoneForAll?
    let touch: () -> Void
    @AppStorage(PictureSettings.Key.motion) private var smoothsMotion = false
    @AppStorage(PictureSettings.Key.room) private var room = FilmRoom.usual
    @AppStorage(PictureSettings.Key.grain) private var grain = FilmGrain.off
    @State private var leavesOutBetweens: Bool?

    var body: some View {
        let look = model.choices.picture
        VStack(alignment: .leading, spacing: 0) {
            ActLine(text: tr("Colours"), icon: .palette, value: look.colours.arePlain ? "" : tr("Changed")) { open = .colours; touch() }
            PickMenu(text: tr("Shape"), icon: .fill, choices: PictureShape.allCases, value: look.shape, name: \.name) { shape in
                model.changePicture { $0.shape = shape }
                touch()
            }
            if model.hasRooms {
                PickMenu(text: tr("Contrast"), icon: .contrast, choices: FilmRoom.allCases, value: room, name: \.name) { next in
                    room = next
                    model.pictureSettingsChanged()
                    touch()
                }
                SmallWords(room.about)
            }
            if model.hasGrain {
                PickMenu(text: tr("Film grain"), icon: .grain, choices: FilmGrain.allCases, value: grain, name: \.name) { next in
                    grain = next
                    model.pictureSettingsChanged()
                    touch()
                }
            }
            if model.canLift { LiftLines(model: model, open: $open, said: $said, touch: touch) }
            PanelSwitch(text: tr("Less noise"), icon: .calm, isOn: look.reducesNoise) { on in
                model.changePicture { $0.reducesNoise = on }
                touch()
            }
            if model.canSmoothMotion {
                PanelSwitch(text: tr("Smoother motion"), icon: .motion, isOn: smoothsMotion) { on in
                    smoothsMotion = on
                    model.pictureSettingsChanged()
                    touch()
                }
                .task {
                    // They give way without a word, and come back after faster play.
                    while !Task.isCancelled {
                        if leavesOutBetweens != model.leavesOutBetweens { leavesOutBetweens = model.leavesOutBetweens }
                        try? await Task.sleep(for: .seconds(1))
                    }
                }
                if smoothsMotion, leavesOutBetweens ?? model.leavesOutBetweens { SmallWords(tr("Left out, too much for this device")) }
            }
        }
    }
}

/// An ordinary film in HDR.
private struct LiftLines: View {
    let model: PlayerModel
    @Binding var open: PlayerPanel?
    /// What the button "for every film" did, in its place.
    @Binding var said: DoneForAll?
    let touch: () -> Void

    var body: some View {
        let look = model.choices.picture, lift = model.lift
        VStack(alignment: .leading, spacing: 0) {
            PickMenu(text: tr("Show in HDR"), icon: .sun, choices: HDRLift.allCases, value: lift, name: \.name) { lift in
                model.changePicture { $0.lift = lift }
                touch()
            }
            if lift != .off { SmallWords(model.usesApple ? lift.about : tr("Only Apple’s player can do this, and mpv plays this film.")) }
            if lift != .off, model.usesApple {
                ActLine(text: tr("HDR brightness"), icon: .sun, value: model.glow.isPlain ? "" : tr("Changed")) { open = .glow; touch() }
            }
            if let own = look.lift, own != PictureSettings.lift {
                Button(own == .off ? tr("Off for every film") : tr("HDR for every film")) { said = DoneForAll(model.useLiftForAll(), model); touch() }
                    .buttonStyle(.theme(.quiet, height: 44, padding: 16)).padding(.vertical, 4)
            } else if let said, said.look == look {
                DoneLine(text: said.text)
            }
        }
    }
}

/// The viewer's own shaders and what belongs to them, for who knows what they want.
private struct ShaderLines: View {
    let model: PlayerModel
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    @AppStorage(PictureSettings.Key.preset) private var usual = PicturePreset.plain
    @AppStorage(PictureSettings.Key.dolby) private var dolby = DolbyMode.usual

    var body: some View {
        let look = model.choices.picture, hasOwn = (look.preset ?? usual) == .own
        VStack(alignment: .leading, spacing: 0) {
            PanelHead(tr("Shaders"))
            ActLine(text: PicturePreset.own.name, icon: .code, value: hasOwn ? Shaders.title(look.ownShaders ?? []) ?? tr("None") : "") { open = .shaders; touch() }
            ActLine(text: tr("Fine-tune the presets"), icon: .gear, value: PictureSettings.steps.areAutomatic ? "" : tr("Changed")) { open = .steps; touch() }
            if model.isDolbyVision, model.usesApple, !model.isTurned {
                PickMenu(text: tr("Dolby Vision"), icon: .sun, choices: DolbyMode.allCases, value: dolby, name: \.name) { mode in
                    dolby = mode
                    model.pictureSettingsChanged()
                    touch()
                }
                SmallWords(look.colours.arePlain || dolby == .hdr ? dolby.about : DolbyMode.rebuilt.about)
            }
        }
    }
}

/// Once something is different from usual: back to that, or the same for every film.
private struct UsualLines: View {
    let model: PlayerModel
    /// What the button "for every film" did.
    @Binding var said: DoneForAll?
    let touch: () -> Void

    var body: some View {
        let look = model.choices.picture
        VStack(alignment: .leading, spacing: 0) {
            if !look.isPlain {
                HStack(spacing: 8) {
                    Button("As usual") { model.changePicture { $0 = PictureLook() }; touch() }
                    if look.preset != nil { Button("Use for every film") { said = DoneForAll(model.usePictureForAll(), model); touch() } }
                }
                .buttonStyle(.theme(.quiet, height: 44, padding: 16)).padding(.top, 8)
            }
            if let said, said.look == look { DoneLine(text: said.text) }
        }
    }
}

/// What a button has done, for as long as nothing else was changed after it.
@MainActor private struct DoneForAll {
    let text: String
    let look: PictureLook

    init?(_ text: String?, _ model: PlayerModel) {
        guard let text else { return nil }
        (self.text, look) = (text, model.choices.picture)
    }
}

private struct SmallWords: View {
    let text: String
    @Environment(\.theme) private var theme

    init(_ text: String) { self.text = text }

    var body: some View { Text(text).lettering(13).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true) }
}

/// Says in a panel what the button that was here has done.
private struct DoneLine: View {
    let text: String
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            IconView(.check, size: 16).alignmentGuide(.firstTextBaseline) { $0[.bottom] - 3 }
            Text(text).lettering(14).fixedSize(horizontal: false, vertical: true)
        }
        .foregroundStyle(theme.muted)
        .padding(.vertical, 8)
        .accessibilityElement(children: .combine)
        .onChange(of: text, initial: true) { AccessibilityNotification.Announcement(text).post() }
    }
}

/// What is on now and how hard that is. It looks again every second.
struct PictureStatus: View {
    let model: PlayerModel
    let touch: () -> Void
    @AppStorage(PictureSettings.Key.easesOff) private var easesOff = true
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            words
            if easesOff, model.pictureState.easedOff {
                Button("Keep it on anyway") { model.easeOff(false); touch() }
                    .accessibilityHint("The film may stutter. It counts for every film.")
            } else if !easesOff, model.pictureState.short() != nil {
                Text("Shaders stay on for every film, even if it stutters. Only heat takes some away.")
                    .lettering(14).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
                Button("Ease off again") { model.easeOff(true); touch() }
            }
        }
        .buttonStyle(.theme(.quiet, height: 44, padding: 16))
    }

    private var words: some View {
        TimelineView(.periodic(from: .now, by: 1)) { _ in
            VStack(alignment: .leading, spacing: 2) {
                if let words = model.pictureNow.words { Text(words) }
                if let load = model.pictureLoad, load.milliseconds > 0, model.usesApple, model.pictureNow.short() != nil { Text(load.words).monospacedDigit() }
            }
            .lettering(14).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// Says below the slider for lines when its network isn't what draws them.
private struct LinesNote: View {
    let model: PlayerModel
    @State private var gaveWay = false
    @Environment(\.theme) private var theme

    var body: some View {
        // Never empty, or nothing would look now and then.
        ZStack {
            Color.clear.frame(height: 0)
            if gaveWay {
                Text("Something simpler draws the lines right now, because the neural engine isn’t ready or can’t keep up.")
                    .lettering(13).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .task {
            // A network takes a moment to load, also after each step of the slider.
            var without = 0
            while !Task.isCancelled {
                without = model.pictureState == .tooMuch || model.pictureLoad?.usesNeuralEngine == false ? without + 1 : 0
                if gaveWay != (without > 5) { gaveWay.toggle() }
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }
}

/// Ways to see what the options do.
private struct CompareLines: View {
    let model: PlayerModel
    let touch: () -> Void
    let close: () -> Void

    var body: some View {
        if model.pictureName != nil || model.canSplit {
            if model.canSplit {
                ActLine(text: tr("Compare side by side"), icon: .picture, value: model.split == nil ? "" : tr("On")) {
                    model.setSplit(model.split == nil ? 0.5 : nil)
                    close()
                }
            }
            ActLine(text: tr("Show the original for 3 seconds"), icon: .eye) {
                close()
                model.showOriginalBriefly()
            }
        }
    }
}

/// A line to choose, with what it is for below its name.
struct AboutLine: View {
    let text: String
    let about: String
    let isOn: Bool
    let action: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(text).lettering(16, isOn ? .bold : .medium).foregroundStyle(isOn ? theme.ink : theme.text)
                    if !about.isEmpty { Text(about).lettering(13).foregroundStyle(theme.muted) }
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                if isOn { IconView(.check, size: 21).foregroundStyle(theme.ink) }
            }
            .padding(.vertical, 4)
            .frame(minHeight: 48)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// A line of a panel that opens a list to choose from.
struct PickMenu<Value: Hashable>: View {
    let text: String
    var icon: Icon?
    let choices: [Value]
    let value: Value
    let name: (Value) -> String
    let set: (Value) -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Menu {
            Picker(text, selection: Binding(get: { value }, set: set)) {
                ForEach(choices, id: \.self) { Text(name($0)).tag($0) }
            }
            .pickerStyle(.inline)
        } label: {
            HStack(spacing: 12) {
                if let icon { IconView(icon, size: 22) }
                Text(text).lettering(16, .medium).frame(maxWidth: .infinity, alignment: .leading)
                Text(name(value)).lettering(15, .medium).foregroundStyle(theme.muted).multilineTextAlignment(.trailing)
                IconView(.updown, size: 16).foregroundStyle(theme.muted)
            }
            .foregroundStyle(theme.text)
            .frame(minHeight: 44)
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.press)
        .accessibilityLabel(text)
        .accessibilityValue(name(value))
    }
}

/// The single steps behind the presets, for who knows what they want.
struct StepsPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void

    var body: some View {
        PanelShell(name: tr("Fine-tune the presets"), layout: layout, back: PanelWay(place: tr("picture")) { open = .morePicture; touch() }, close: close) {
            PictureStatus(model: model, touch: touch)
            PictureStepLines {
                model.pictureSettingsChanged()
                touch()
            }
        }
    }
}

/// In the player and in Settings. They hold for every film.
struct PictureStepLines: View {
    let changed: () -> Void
    @State private var steps = PictureSettings.steps
    @AppStorage(PictureSettings.Key.easesOff) private var easesOff = true
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PickMenu(text: tr("Enlarging"), choices: [nil] + Self.lumas, value: steps.luma, name: { $0?.name ?? tr("By the preset") }) { set(\.luma, $0) }
            if let luma = steps.luma { small(luma.about) }
            PickMenu(text: tr("Colour detail"), choices: [nil] + PicturePlan.Chroma.allCases, value: steps.chroma, name: { $0?.name ?? tr("By the preset") }) { set(\.chroma, $0) }
            PickMenu(text: tr("Colour bands"), choices: [nil, 0, 1, 2, 3], value: steps.bands,
                     name: { $0.map { [tr("Left alone"), tr("Smoothed a little"), tr("Smoothed"), tr("Smoothed a lot")][$0] } ?? tr("By the preset") }) { set(\.bands, $0) }
            PickMenu(text: tr("Films larger than the screen"), choices: [nil, true, false], value: steps.keepsTexture,
                     name: { $0.map { $0 ? tr("Keep texture") : tr("Plain") } ?? tr("By the preset") }) { set(\.keepsTexture, $0) }
            PanelSwitch(text: tr("Sharpen"), isOn: steps.sharpens) { set(\.sharpens, $0) }
            PanelSwitch(text: tr("Ease off when it’s too much work"), isOn: easesOff) {
                easesOff = $0
                changed()
            }
            small(tr("PPlay then changes to lighter shaders while the film plays, and back when there is time again. Off, all of them stay on even if the film stutters, and only heat takes some away."))
            if !steps.areAutomatic {
                Button("All by the preset") {
                    steps = PictureSteps()
                    keep()
                }
                .buttonStyle(.theme(.quiet, height: 44)).padding(.top, 8)
            }
        }
    }

    /// Without what this device doesn't have.
    private static let lumas = PicturePlan.Luma.allCases.filter {
        switch $0 {
        case .apple: SMPVFrameStage.can("Apple upscaler", width: 640, height: 360, bits: 8)
        case .metalFX: NSClassFromString("MTLFXSpatialScalerDescriptor") != nil
        case .model: !(SMPVFrameStage.models() ?? []).isEmpty
        default: true
        }
    }

    private func small(_ text: String) -> some View {
        Text(text).lettering(13).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true).padding(.bottom, 4)
    }

    private func set<Value>(_ path: WritableKeyPath<PictureSteps, Value>, _ value: Value) {
        steps[keyPath: path] = value
        keep()
    }

    private func keep() {
        PictureSettings.steps = steps
        changed()
    }
}

/// The colours, over the film.
struct ColoursBar: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let touch: () -> Void
    let close: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        PanelBar(name: tr("Colours"), layout: layout, isLow: true, close: close) {
            HStack(spacing: 10) {
                Text("Colours").lettering(18, .bold).lineLimit(1).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                if !model.choices.picture.colours.arePlain {
                    CompareButton(model: model, touch: touch)
                    Button("Reset") { set(PictureColours()) }.buttonStyle(.theme(.quiet, height: 40, padding: 14))
                }
                BarClose(close: close)
            }
            LazyVGrid(columns: Array(repeating: GridItem(spacing: 24), count: layout.isCompact ? 1 : 2), spacing: 0) {
                ForEach(PictureColours.sliders, id: \.name) { slider in line(slider.name, slider.path) }
            }
        }
    }

    private func line(_ name: String, _ path: WritableKeyPath<PictureColours, Int>) -> some View {
        AmountLine(name: name, value: model.choices.picture.colours[keyPath: path], range: PictureColours.range) { value in
            var colours = model.choices.picture.colours
            colours[keyPath: path] = value
            if colours != model.choices.picture.colours { set(colours) }
        }
    }

    private func set(_ colours: PictureColours) {
        var look = model.choices.picture
        look.colours = colours
        model.setPicture(look)
        touch()
    }
}

/// How far an ordinary film goes in HDR, over the film.
struct GlowBar: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let touch: () -> Void
    let close: () -> Void
    /// What the button "for every film" did.
    @State private var answer: String?
    @Environment(\.theme) private var theme

    var body: some View {
        // Natural and Strong only touch lights, so there is nothing else to make brighter.
        let glow = model.glow, sliders = HDRGlow.sliders.filter { model.lift == .release || $0.path == \.highlights }
        PanelBar(name: tr("HDR brightness"), layout: layout, isLow: true, close: close) {
            HStack(spacing: 10) {
                Text("HDR brightness").lettering(18, .bold).lineLimit(1).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                if !glow.isPlain { Button("Reset") { set(HDRGlow()) }.buttonStyle(.theme(.quiet, height: 40, padding: 14)) }
                if glow != PictureSettings.glow { Button("For every film") { answer = model.useGlowForAll(); touch() }.buttonStyle(.theme(.quiet, height: 40, padding: 14)) }
                BarClose(close: close)
            }
            if let answer { DoneLine(text: answer) }
            LazyVGrid(columns: Array(repeating: GridItem(spacing: 24), count: layout.isCompact || sliders.count < 2 ? 1 : 2), spacing: 0) {
                ForEach(sliders, id: \.name) { slider in
                    AmountLine(name: slider.name, value: glow[keyPath: slider.path], range: HDRGlow.range) { value in
                        var next = glow
                        next[keyPath: slider.path] = value
                        if next != glow { set(next) }
                    }
                }
            }
        }
    }

    private func set(_ glow: HDRGlow) {
        var look = model.choices.picture
        look.glow = glow == PictureSettings.glow ? nil : glow
        model.setPicture(look)
        answer = nil
        touch()
    }
}

/// A slider with its name and its value, and 0 in the middle.
private struct AmountLine: View {
    let name: String
    let value: Int
    let range: ClosedRange<Int>
    let set: (Int) -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 10) {
            Text(name).lettering(15, .medium).lineLimit(1).frame(width: 84, alignment: .leading)
            Slider(value: Binding(get: { Double(value) }, set: { place in
                // The middle is easy to find again.
                let whole = Int(place.rounded())
                set(abs(whole) < 2 ? 0 : whole)
            }), in: Double(range.lowerBound)...Double(range.upperBound))
                .tint(theme.accent.color)
                .accessibilityLabel(name)
                .accessibilityValue("\(value)")
            Text(value > 0 ? "+\(value)" : value < 0 ? "−\(-value)" : "0").lettering(15, .semibold).monospacedDigit().frame(width: 40, alignment: .trailing)
        }
        .frame(minHeight: 40)
    }
}

/// The shaders for this film or series.
struct ShadersPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let note: String?
    @Binding var open: PlayerPanel?
    @Binding var isWriting: Bool
    let touch: () -> Void
    let close: () -> Void
    /// What the button "for every film" did.
    @State private var answer: String?
    @Environment(\.theme) private var theme

    var body: some View {
        let look = model.choices.picture
        PanelShell(name: tr("My shaders"), layout: layout, note: note, isWhole: true, hasHead: false, close: close) {
            // Nothing says when the shaders begin to draw, which is when they can be compared.
            TimelineView(.periodic(from: .now, by: 1)) { _ in
                // Both buttons don't fit beside the name on an upright iPhone.
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) {
                        head
                        Spacer(minLength: 0)
                        buttons(look)
                    }
                    VStack(alignment: .leading, spacing: 6) {
                        head
                        HStack(spacing: 8) { buttons(look) }
                    }
                }
            }
            .besideClose()
            .asPanelTop()
            if let answer { DoneLine(text: answer) }
            if look.ownShaders != nil { PictureStatus(model: model, touch: touch) }
            ScrollView {
                ShaderLibrary(picked: Binding(get: { look.ownShaders ?? [] }, set: pick), isHDR: model.isHDR, isWriting: $isWriting) { open = .trial; touch() }
                    .padding(.vertical, 4)
                    .besideScrollBar()
            }
            .barAtTheEdge()
            .scrollBounceBehavior(.basedOnSize)
            .scrollDismissesKeyboard(.interactively)
        }
    }

    private var head: some View {
        PanelBack(tr("My shaders"), to: tr("picture")) { open = .morePicture; touch() }.fixedSize()
    }

    @ViewBuilder private func buttons(_ look: PictureLook) -> some View {
        if model.canSplit {
            Button("Compare") {
                model.setSplit(0.5)
                close()
            }
            .buttonStyle(.theme(.quiet, height: 40, padding: 14)).fixedSize()
        }
        if look.shaders != nil, look.shaders != PictureSettings.shaders {
            Button("Use for every film") { answer = model.usePictureForAll(); touch() }.buttonStyle(.theme(.quiet, height: 40, padding: 14)).fixedSize()
        }
    }

    private func pick(_ files: [String]) {
        var look = model.choices.picture
        look.preset = files.isEmpty && look.preset == .own ? nil : .own
        look.shaders = files.isEmpty && look.preset == nil && PictureSettings.preset() != .own ? nil : files
        model.setPicture(look)
        answer = nil
        touch()
    }
}

/// Shows the film with each size of Anime4K for a few seconds, and says which is the most this device keeps up with.
struct TrialBar: View {
    let model: PlayerModel
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    @State private var trial = ShaderTrialRun()
    @Environment(\.theme) private var theme

    var body: some View {
        PanelBar(name: tr("Anime4K test"), layout: layout, close: close) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(head).lettering(18, .bold).accessibilityAddTraits(.isHeader)
                    Text(words).lettering(15).foregroundStyle(theme.muted)
                }
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                if isTesting {
                    Button("Stop") { open = .shaders; touch() }.buttonStyle(.theme(.quiet, height: 44, padding: 18))
                } else {
                    BarClose(close: close)
                }
            }
            if case .testing(_, let part) = trial.state {
                ProgressView(value: part).tint(theme.accent.color).padding(.trailing, 4).padding(.bottom, 4)
                    .accessibilityLabel("Anime4K test")
            }
        }
        .task {
            await trial.run(model, soft: model.choices.picture.ownShaders?.contains { $0.contains("_Soft_") } ?? false)
            AccessibilityNotification.Announcement(words).post()
        }
    }

    private var isTesting: Bool { if case .testing = trial.state { true } else { false } }

    private var head: String {
        switch trial.state {
        case .testing(let size, _): tr("Trying \(ShaderSet.sizes[size])")
        case .found(let size?): tr("\(ShaderSet.sizes[size]) is the best for this device")
        case .found(nil): tr("Better without Anime4K")
        case .stopped: tr("Nothing was changed")
        }
    }

    private var words: String {
        switch trial.state {
        case .testing: tr("Each size plays for some seconds. This takes about half a minute.")
        case .found(let size?):
            size == ShaderSet.sizes.count - 1 ? tr("It keeps up with all of them. This film has the largest now.")
                : tr("The next size skips pictures. This film has \(ShaderSet.sizes[size]) now.")
        case .found(nil): tr("Even the smallest size is too much here. The film plays as before.")
        case .stopped(let why): why
        }
    }
}

/// The line between the film as it was made and the film as it is shown. Its handle moves it.
struct SplitLine: View {
    let model: PlayerModel
    let layout: PlayerLayout
    let touch: () -> Void
    @GestureState private var start: Double?
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        if let split = model.split {
            // Upright, the film's subtitles are where the handle would be.
            let x = layout.size.width * split, top = max(layout.top + 76, layout.underLabels(typeSize) + 14), isUpright = layout.isCompact
            ZStack {
                Rectangle().fill(.white).frame(width: 2).position(x: x, y: layout.size.height / 2).allowsHitTesting(false)
                label(tr("As it was made"), in: x - 12, .trailing).position(x: (x - 12) / 2, y: top)
                label(model.pictureNow.short(isAnime: model.isAnime) ?? tr("As it is shown"), in: layout.size.width - x - 12, .leading).position(x: (layout.size.width + x + 12) / 2, y: top)
                VStack(spacing: 8) {
                    IconView(.updown, size: 20).rotationEffect(.degrees(90)).foregroundStyle(.black)
                        .frame(width: 48, height: 48).background(.white, in: .circle)
                        .contentShape(Rectangle().inset(by: -14))
                        .gesture(DragGesture(minimumDistance: 0, coordinateSpace: .global)
                            .updating($start) { _, start, _ in start = start ?? split }
                            .onChanged { drag in
                                model.setSplit((start ?? split) + drag.translation.width / max(1, layout.size.width))
                                touch()
                            })
                        .accessibilityElement()
                        .accessibilityLabel("Compare")
                        .accessibilityValue(tr("\(Int(split * 100)) percent"))
                        .accessibilityAdjustableAction { model.setSplit(split + ($0 == .increment ? 0.1 : -0.1)) }
                    IconButton(tr("Stop comparing"), .close, size: 18) { model.setSplit(nil); touch() }
                        .foregroundStyle(.white).background(.black.opacity(0.6), in: .circle)
                }
                .position(x: x, y: layout.size.height * (isUpright ? 0.79 : 0.6))
            }
            .onChange(of: model.usesApple) { model.setSplit(nil) }
        }
    }

    /// Beside the line, or nowhere if its side is too narrow for it.
    private func label(_ text: String, in width: Double, _ side: Alignment) -> some View {
        ViewThatFits(in: .horizontal) {
            Text(text).lettering(13, .bold).lineLimit(1).fixedSize().padding(side == .leading ? .trailing : .leading, 8)
            Color.clear.frame(width: 0, height: 0)
        }
        .foregroundStyle(.white).shadow(color: .black.opacity(0.8), radius: 3)
        .frame(width: max(0, width), alignment: side).allowsHitTesting(false).dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }
}
