import SwiftUI

/// The people of a title beside each other, with their faces. A tap searches for what else they did.
struct CastStrip: View {
    let people: [String]
    let faces: [String: URL]
    let look: (String) -> Void
    @Environment(\.measures) private var measures

    /// Below that, names alone say as much.
    static func isWorthIt(_ people: [String], _ faces: [String: URL]) -> Bool { people.filter { faces[$0] != nil }.count >= min(3, max(1, people.count)) }

    var body: some View {
        let size = measures.kind == .phone ? 78.0 : 96
        Strip {
            ForEach(people, id: \.self) { person in
                Button { look(person) } label: { Face(name: person, picture: faces[person], size: size) }
                    .buttonStyle(.lift)
                    .accessibilityLabel(person)
                    .accessibilityHint("Searches for more with this name")
            }
        }
    }
}

private struct Face: View {
    let name: String
    let picture: URL?
    let size: Double
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(spacing: 8) {
            ZStack {
                Circle().fill(theme.surface)
                Text(Faces.initials(name)).titleLettering(size * 0.3).foregroundStyle(theme.muted)
                // Whoever took it had the face in the upper half.
                if let picture { Portrayed(picture: picture, size: size) }
            }
            .frame(width: size, height: size)
            .clipShape(Circle())
            Text(name).lettering(13, .semibold).foregroundStyle(theme.text).multilineTextAlignment(.center).lineLimit(2)
        }
        .frame(width: size + 14, alignment: .top)
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }
}

/// Comes in softly over the letters, which stay when it doesn't come.
private struct Portrayed: View {
    let picture: URL
    let size: Double
    @State private var isMissing = false

    var body: some View {
        if !isMissing { Artwork(address: picture, size: CGSize(width: size, height: size), anchor: UnitPoint(x: 0.5, y: 0.18)) { isMissing = true } }
    }
}
