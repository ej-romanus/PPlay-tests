import SwiftUI

/// A line in the viewer's own style, for choosing it. The film's real ones come from mpv's renderer, so this only comes close.
struct SubtitleSample: View {
    var text = "That’s not an echo.\nIt’s asking who we are."
    let look: SubtitleLook
    /// How high the picture is that it stands on, or would.
    let picture: Double
    let scale: Double

    /// The renderer's letters are 52 for a picture of 720, counted with the room above and below them.
    static func letters(picture: Double, scale: Double) -> Double { picture * 52 / 720 * 0.84 * scale }

    var body: some View {
        let size = Self.letters(picture: picture, scale: scale), colour = Color(hex: look.style.colour)
        Text(text)
            .font(look.font.map { .custom($0, fixedSize: size) } ?? .system(size: size))
            .fontWeight(look.style == .boxed || look.style == .soft ? .regular : .bold)
            .multilineTextAlignment(.center)
            .foregroundStyle(colour)
            .modifier(Edge(style: look.style, size: size))
            .fixedSize(horizontal: false, vertical: true)
    }

    private struct Edge: ViewModifier {
        let style: SubtitleStyle
        let size: Double

        func body(content: Content) -> some View {
            switch style {
            case .clean, .yellow: content.shadow(color: .black.opacity(0.9), radius: size * 0.05).shadow(color: .black.opacity(0.8), radius: 1, y: size * 0.03)
            case .soft: content.shadow(color: .black.opacity(0.7), radius: size * 0.09)
            case .bold:
                // A hard edge all around. Shadows would each throw one of the others too.
                let edge = max(1, size * 0.055)
                content.background {
                    ZStack {
                        ForEach(0..<12, id: \.self) { step in
                            let angle = Double(step) * .pi / 6
                            content.colorMultiply(.black).offset(x: cos(angle) * edge, y: sin(angle) * edge)
                        }
                    }
                }
            case .boxed: content.padding(.horizontal, size * 0.3).padding(.vertical, size * 0.1).background(.black.opacity(0.76))
            }
        }
    }
}

extension Color {
    /// Six digits.
    init(hex: String) {
        let value = Int(hex, radix: 16) ?? 0xFFFFFF
        self.init(red: Double(value >> 16 & 255) / 255, green: Double(value >> 8 & 255) / 255, blue: Double(value & 255) / 255)
    }
}

/// The five styles beside each other, each as it looks.
struct StyleTiles: View {
    @Binding var style: SubtitleStyle
    var height = 58.0
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 6) {
            ForEach(SubtitleStyle.allCases, id: \.self) { tile($0) }
        }
    }

    private func tile(_ one: SubtitleStyle) -> some View {
        let isOn = one == style, shape = RoundedRectangle(cornerRadius: theme.smallCorner)
        return Button { style = one } label: {
            VStack(spacing: 4) {
                SubtitleSample(text: "Abc", look: SubtitleLook(style: one), picture: 230, scale: 1)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Color(hex: "4A5560"), in: shape)
                    .overlay { if isOn { shape.strokeBorder(theme.accent, lineWidth: 3) } }
                Text(one.name).lettering(13, isOn ? .bold : .medium).lineLimit(1).minimumScaleFactor(0.7)
                    .foregroundStyle(isOn ? theme.text : theme.muted)
            }
            .frame(height: height)
        }
        .buttonStyle(.press)
        .accessibilityLabel(one.name)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}
