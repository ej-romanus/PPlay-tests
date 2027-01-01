import SwiftUI

// The font of subtitles, their colours and their edge. The same in the player and in Settings.

struct LetterColours: View {
    @Binding var look: SubtitleLook

    var body: some View {
        let letters = look.letters
        VStack(alignment: .leading, spacing: 14) {
            Swatches(name: tr("Colour"), colours: SubtitleLook.colours, colour: Binding { letters.colour } set: { look.set(\.colour, to: $0) })
            Swatches(name: letters.box == nil ? tr("Colour of the outline") : tr("Colour of the box"), colours: SubtitleLook.edgeColours,
                     colour: Binding { letters.edgeColour } set: { look.set(\.edgeColour, to: $0) })
            if letters.box == nil {
                Swatches(name: tr("Colour of the shadow"), colours: SubtitleLook.edgeColours,
                         colour: Binding { letters.shadowColour } set: { look.set(\.shadowColour, to: $0) })
            }
        }
    }
}

/// Everything about the letters that goes from less to more, or is on or off.
struct LetterSteps: View {
    @Binding var look: SubtitleLook

    var body: some View {
        let letters = look.letters
        VStack(alignment: .leading, spacing: 0) {
            PanelSwitch(text: tr("Bold", "letters"), isOn: letters.isBold) { look.set(\.isBold, to: $0) }
            PanelSwitch(text: tr("Italic", "letters"), isOn: letters.isSlanted) { look.set(\.isSlanted, to: $0) }
            slider(tr("How solid the letters are"), \.opacity, letters.opacity, 0.1...1, isPart: true)
            slider(tr("Room between letters"), \.spacing, letters.spacing, SubtitleLook.spacings)
            if let box = letters.box {
                slider(tr("How solid the box is"), \.box, box, 0...1, isPart: true)
            } else {
                slider(tr("Thickness of the outline"), \.edge, letters.edge, SubtitleLook.edges)
                slider(tr("How solid the outline is"), \.edgeOpacity, letters.edgeOpacity, 0...1, isPart: true)
                slider(tr("Softness of the outline"), \.blur, letters.blur, SubtitleLook.blurs)
                slider(tr("Size of the shadow"), \.shadow, letters.shadow, SubtitleLook.shadows)
                slider(tr("How solid the shadow is"), \.shadowOpacity, letters.shadowOpacity, 0...1, isPart: true)
            }
            if look.own != nil {
                Button(tr("Back to \(look.style.name)")) { look.own = nil }.buttonStyle(.theme(.quiet, height: 44, padding: 16)).padding(.top, 8)
            }
        }
    }

    private func slider(_ name: String, _ part: WritableKeyPath<SubtitleLook.Own, Double?>, _ value: Double, _ range: ClosedRange<Double>, isPart: Bool = false) -> some View {
        LetterSlider(name: name, value: value, range: range,
                     words: isPart ? value.formatted(.percent.precision(.fractionLength(0))) : value.formatted(.number.precision(.fractionLength(1)))) { wanted in
            // Hundredths for parts of a whole, tenths for the rest.
            let next = isPart ? (wanted * 100).rounded() / 100 : (wanted * 10).rounded() / 10
            if next != value { look.set(part, to: next) }
        }
    }
}

/// A slider below its name and its value.
struct LetterSlider: View {
    let name: String
    let value: Double
    let range: ClosedRange<Double>
    let words: String
    /// Between the places it can stand at, or `nil` for any.
    var step: Double?
    let set: (Double) -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 12) {
                Text(name).lettering(16, .medium).frame(maxWidth: .infinity, alignment: .leading)
                Text(words).lettering(15, .semibold).monospacedDigit()
            }
            .accessibilityHidden(true)
            slider
                .tint(theme.accent.color)
                .frame(minHeight: 40)
                .accessibilityLabel(name)
                .accessibilityValue(words)
        }
        .padding(.top, 6)
    }

    @ViewBuilder private var slider: some View {
        let place = Binding { min(range.upperBound, max(range.lowerBound, value)) } set: { set($0) }
        if let step { Slider(value: place, in: range, step: step) } else { Slider(value: place, in: range) }
    }
}

/// A few colours beside each other, and any other at the end.
private struct Swatches: View {
    let name: String
    let colours: [(name: String, hex: String)]
    /// Six digits.
    @Binding var colour: String
    @Environment(\.theme) private var theme
    @Environment(\.self) private var environment

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(name).lettering(16, .medium).accessibilityHidden(true)
            HStack(spacing: 4) {
                ForEach(colours, id: \.hex) { one in dot(one.name, one.hex) }
                ColorPicker(tr("\(name), another"), selection: Binding { Color(hex: colour) } set: { colour = $0.hex(in: environment) }, supportsOpacity: false)
                    .labelsHidden()
                    .frame(minWidth: 44, minHeight: 44)
            }
        }
    }

    private func dot(_ word: String, _ hex: String) -> some View {
        let isOn = colour == hex
        return Button { colour = hex } label: {
            Circle().fill(Color(hex: hex)).overlay { Circle().strokeBorder(theme.line, lineWidth: 1) }
                .frame(width: 30, height: 30)
                .padding(4)
                .overlay { if isOn { Circle().strokeBorder(theme.accent, lineWidth: 3) } }
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityLabel("\(name), \(word)")
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// Every font as it looks, with the viewer's own and the way to add one.
struct FontTiles: View {
    /// `nil` for the system's own.
    @Binding var font: String?
    @State private var own: [String] = []
    @State private var imports = false
    @State private var deletes: String?
    @State private var note: String?
    @Environment(\.theme) private var theme

    var body: some View {
        ScrollView(.horizontal) {
            HStack(alignment: .top, spacing: 8) {
                tile(nil)
                ForEach(own, id: \.self) { family in
                    tile(family)
                        .contextMenu { Button("Delete", role: .destructive) { deletes = family } }
                        .accessibilityAction(named: "Delete") { deletes = family }
                }
                ForEach(SubtitleLook.fonts, id: \.self) { tile($0) }
                Button { imports = true } label: {
                    face(tr("Add a font"), isOn: false) { IconView(.plus, size: 24).foregroundStyle(.white) }
                }
                .buttonStyle(.press)
                .accessibilityHint("A file that ends in .ttf, .otf or .ttc")
            }
        }
        .scrollIndicators(.hidden)
        .onAppear { own = OwnFonts.families() }
        .fileImporter(isPresented: $imports, allowedContentTypes: OwnFonts.types, allowsMultipleSelection: true) { result in
            do {
                let added = try result.get().map(OwnFonts.add)
                own = OwnFonts.families()
                if let family = added.last { font = family }
            } catch { note = error.localizedDescription }
        }
        .confirmationDialog(tr("Delete \(deletes ?? "")?"), isPresented: Binding { deletes != nil } set: { if !$0 { deletes = nil } }, titleVisibility: .visible) {
            Button("Delete", role: .destructive) {
                guard let family = deletes else { return }
                OwnFonts.delete(family)
                own = OwnFonts.families()
                if font == family { font = nil }
            }
        }
        .alert(note ?? "", isPresented: Binding { note != nil } set: { if !$0 { note = nil } }) { Button("OK", role: .cancel) {} }
    }

    private func tile(_ family: String?) -> some View {
        Button { font = family } label: {
            face(family ?? tr("Usual"), isOn: font == family) {
                Text("Abc").font(.custom(family ?? "Helvetica", fixedSize: 22)).fontWeight(.semibold).foregroundStyle(.white)
            }
        }
        .buttonStyle(.press)
        .accessibilityLabel(family ?? tr("Usual font"))
        .accessibilityAddTraits(font == family ? .isSelected : [])
    }

    private func face(_ name: String, isOn: Bool, @ViewBuilder _ inside: () -> some View) -> some View {
        let shape = RoundedRectangle(cornerRadius: theme.smallCorner)
        return VStack(spacing: 4) {
            inside()
                .frame(width: 96, height: 50)
                .background(Color(hex: "4A5560"), in: shape)
                .overlay { if isOn { shape.strokeBorder(theme.accent, lineWidth: 3) } }
            Text(name).lettering(13, isOn ? .bold : .medium).lineLimit(1).minimumScaleFactor(0.8)
                .foregroundStyle(isOn ? theme.text : theme.muted)
                .frame(maxWidth: 96)
        }
    }
}

/// Over the film, which shows each change at once.
struct LettersPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    @AppStorage(SubtitleSettings.hidesSoundsKey) private var hidesSounds = false

    var body: some View {
        let look = Binding { model.choices.subtitleLook } set: { model.setSubtitleLook($0); touch() }
        PanelShell(name: tr("Letters and colours"), layout: layout, note: model.hasAnimeSubtitles ? tr("For all anime.") : tr("For every film."), tallest: 560, close: close) {
            PanelBack(tr("Letters and colours"), to: tr("audio and subtitles")) { open = .tracks; touch() }.asPanelTop()
            if let words = kind.words(look.wrappedValue) {
                Note(words: words, isStyled: kind == .styled) { look.wrappedValue.styled = .mine }
            }
            FontTiles(font: look.font)
            PanelParts(layout: layout, gap: 44) {
                SubtitleSample(text: tr("That’s not an echo."), look: look.wrappedValue, picture: 420, scale: 1)
                    .frame(maxWidth: .infinity, minHeight: 60)
                    .background(Color(hex: "4A5560"), in: .rect(cornerRadius: 8))
                    .padding(.bottom, 12)
                    .accessibilityHidden(true)
                LetterColours(look: look)
            } second: {
                LetterSteps(look: look)
                if kind == .plain, model.usesApple, model.subtitles.contains(where: \.selected), !PlaybackSettings.wantsSounds() {
                    PanelSwitch(text: tr("Hide sounds and names"), note: tr("Leaves only what is said, where subtitles also describe sounds."), isOn: hidesSounds) {
                        hidesSounds = $0
                        // The film's lines are read again without them.
                        model.setSubtitleLook(model.choices.subtitleLook)
                        touch()
                    }
                }
            }
        }
    }

    private var kind: SubtitleKind { model.subtitles.first(where: \.selected)?.kind ?? .plain }

    /// Nothing here would change the film's own subtitles otherwise, and that would look like a fault.
    private struct Note: View {
        let words: String
        let isStyled: Bool
        let change: () -> Void
        @Environment(\.theme) private var theme

        var body: some View {
            HStack(spacing: 12) {
                Text(words).lettering(15).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                if isStyled { Button("Use my style", action: change).buttonStyle(.theme(.quiet, height: 44, padding: 14)) }
            }
        }
    }
}
