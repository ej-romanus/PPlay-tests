import SwiftUI

/// The viewer's picture, the logo, and the choice between films and series. The bar at the top has the first two already.
struct HomeHead: View {
    var kinds: [HomeKind] = []
    var only: HomeKind?
    var isOverPicture = true
    var choose: (HomeKind?) -> Void = { _ in }

    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: measures.hasTopBar ? 8 : 0) {
            if !measures.hasTopBar {
                AccountMenu(size: 36, disc: isOverPicture ? .black.opacity(0.5) : theme.text.opacity(0.12), ink: isOverPicture ? .white : theme.text)
                    .padding(.trailing, 12)
                Logo(height: measures.kind == .phone ? 24 : 27, front: isOverPicture ? .white : theme.text,
                     back: isOverPicture ? .white.opacity(0.5) : theme.muted)
            }
            Spacer(minLength: 8)
            ForEach(kinds) { kind in choice(kind) }
        }
        .frame(minHeight: 44)
        .padding(.leading, measures.margin)
        // In the card's corner, or with the words at the margin.
        .padding(.trailing, measures.margin + (measures.hasTopBar ? 16 : -11))
        .padding(.top, measures.hasTopBar ? 16 : measures.top + (measures.kind == .phone ? 4 : 10))
        // Larger words would push each other out of this one line.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityElement(children: .contain)
    }

    private func choice(_ kind: HomeKind) -> some View {
        let isOn = kind == only
        return Button { choose(isOn ? nil : kind) } label: {
            Text(kind.name)
                .lettering(measures.kind == .phone ? 16 : 17, .semibold)
                .lineLimit(1)
                .foregroundStyle(isOn ? theme.onHeroButton : .white)
                .padding(.horizontal, 11)
                .frame(minWidth: 44, minHeight: 44)
                .background {
                    let shape = RoundedRectangle(cornerRadius: min(theme.corner, 22))
                    if isOn { shape.fill(theme.heroButton) } else if isOverPicture, measures.hasWideHero || measures.hasTopBar { shape.fill(Tone.black.opacity(0.5)) }
                }
        }
        .buttonStyle(.press)
        .accessibilityLabel("Only \(kind.name.lowercased())")
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}
