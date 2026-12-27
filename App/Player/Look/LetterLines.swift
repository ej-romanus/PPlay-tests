import SwiftUI

// The font of subtitles, their colours and their edge. The same in the player and in Settings.

struct LetterColours: View {
    @Binding var look: SubtitleLook

    var body: some View {
        let letters = look.letters
        VStack(alignment: .leading, spacing: 14) {
            Swatches(name: "Colour", colours: SubtitleLook.colours, colour: Binding { letters.colour } set: { look.set(\.colour, to: $0) })
            Swatches(name: letters.box == nil ? "Colour of the edge" : "Colour of the box", colours: SubtitleLook.edgeColours,
                     colour: Binding { letters.edgeColour } set: { look.set(\.edgeColour, to: $0) })
        }
    }
}

/// What has less and more, or is on or off.
struct LetterSteps: View {
    @Binding var look: SubtitleLook

    var body: some View {
        let letters = look.letters
        VStack(alignment: .leading, spacing: 0) {
            if let box = letters.box {
                StepLine(text: "Box", value: box.formatted(.percent.precision(.fractionLength(0)))) { change(\.box, box, $0 * 0.1, 0...1) }
            } else {
                StepLine(text: "Edge", value: Self.words(letters.edge)) { change(\.edge, letters.edge, $0 * 0.5, SubtitleLook.edges) }
                StepLine(text: "Shadow", value: Self.words(letters.shadow)) { change(\.shadow, letters.shadow, $0 * 0.5, SubtitleLook.shadows) }
            }
            StepLine(text: "Room between letters", value: letters.spacing.formatted(.number.precision(.fractionLength(1)))) {
                change(\.spacing, letters.spacing, $0 * 0.5, SubtitleLook.spacings)
            }
            PanelSwitch(text: "Thick letters", isOn: letters.isBold) { look.set(\.isBold, to: $0) }
            PanelSwitch(text: "Slanted letters", isOn: letters.isSlanted) { look.set(\.isSlanted, to: $0) }
            if look.own != nil {
                Button("Back to \(look.style.name)") { look.own = nil }.buttonStyle(.theme(.quiet, height: 44, padding: 16)).padding(.top, 8)
            }
        }
    }

    private static func words(_ width: Double) -> String { width > 0 ? width.formatted(.number.precision(.fractionLength(1))) : "None" }

    private func change(_ part: WritableKeyPath<SubtitleLook.Own, Double?>, _ now: Double, _ step: Double, _ range: ClosedRange<Double>) {
        look.set(part, to: ((min(range.upperBound, max(range.lowerBound, now + step))) * 100).rounded() / 100)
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
                ColorPicker("\(name), another", selection: Binding { Color(hex: colour) } set: { colour = $0.hex(in: environment) }, supportsOpacity: false)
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
                    face("Add a font", isOn: false) { IconView(.plus, size: 24).foregroundStyle(.white) }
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
        .confirmationDialog("Delete \(deletes ?? "")?", isPresented: Binding { deletes != nil } set: { if !$0 { deletes = nil } }, titleVisibility: .visible) {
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
            face(family ?? "Usual", isOn: font == family) {
                Text("Abc").font(family.map { .custom($0, fixedSize: 22) } ?? .system(size: 22)).fontWeight(.semibold).foregroundStyle(.white)
            }
        }
        .buttonStyle(.press)
        .accessibilityLabel(family ?? "Usual font")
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

    var body: some View {
        let look = Binding { model.choices.subtitleLook } set: { model.setSubtitleLook($0); touch() }
        PanelShell(name: "Letters and colours", layout: layout, note: model.hasAnimeSubtitles ? "For all anime." : "For every film.", tallest: 560, close: close) {
            HStack(spacing: 4) {
                IconButton("Back to audio and subtitles", .back) { open = .tracks; touch() }.padding(.leading, -11)
                PanelHead("Letters and colours")
                Spacer(minLength: 0)
            }
            if let words = kind.words(look.wrappedValue) {
                Note(words: words, isStyled: kind == .styled) { look.wrappedValue.styled = .mine }
            }
            FontTiles(font: look.font)
            PanelParts(layout: layout, gap: 44) {
                SubtitleSample(text: "That’s not an echo.", look: look.wrappedValue, picture: 420, scale: 1)
                    .frame(maxWidth: .infinity, minHeight: 60)
                    .background(Color(hex: "4A5560"), in: .rect(cornerRadius: 8))
                    .padding(.bottom, 12)
                    .accessibilityHidden(true)
                LetterColours(look: look)
            } second: {
                LetterSteps(look: look)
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
