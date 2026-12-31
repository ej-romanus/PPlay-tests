import SwiftUI

/// The people of a title beside each other, with their faces. A tap leads to what else they did.
struct CastStrip: View {
    let people: [String]
    /// Those that are known, by their names.
    let known: [String: Person]
    let look: (String) -> Void
    @Environment(\.measures) private var measures

    /// Below that, names alone say as much.
    static func isWorthIt(_ people: [String], _ known: [String: Person]) -> Bool { people.filter { known[$0]?.picture != nil }.count >= min(3, max(1, people.count)) }

    var body: some View {
        let size = measures.kind == .phone ? 78.0 : 96
        Strip(outset: Face.air) {
            ForEach(people, id: \.self) { person in
                Button { look(person) } label: { Face(name: person, picture: known[person]?.picture, size: size) }
                    .buttonStyle(.lift)
                    .accessibilityLabel(person)
                    .accessibilityHint(known[person] == nil ? tr("Searches for more with this name") : tr("Shows what else they did"))
            }
        }
    }
}

private struct Face: View {
    let name: String
    let picture: URL?
    let size: Double
    /// On each side of the picture, for a long name.
    static let air = 7.0
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(spacing: 8) {
            FacePortrait(name: name, picture: picture, size: size)
            Text(name).lettering(13, .semibold).foregroundStyle(theme.text).multilineTextAlignment(.center)
                // The first in a row decides how high all of it is.
                .lineLimit(2, reservesSpace: true)
        }
        .frame(width: size + 2 * Self.air, alignment: .top)
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }
}

/// Someone's picture in a circle, or their initials.
struct FacePortrait: View {
    let name: String
    let picture: URL?
    let size: Double
    @Environment(\.theme) private var theme

    var body: some View {
        ZStack {
            Circle().fill(theme.surface)
            Text(Faces.initials(name)).titleLettering(size * 0.3, for: Faces.initials(name)).foregroundStyle(theme.muted)
            // Whoever took it had the face in the upper half.
            if let picture { Portrayed(picture: picture, size: size) }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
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
