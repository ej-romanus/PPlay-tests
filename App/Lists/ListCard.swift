import SwiftUI

/// A list of films and series: its name, what is known of it, and its first posters if they are known.
struct ListCard: View {
    let name: String
    let facts: [String]
    let posters: [URL]
    let open: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    static func size(_ measures: Measures) -> CGSize {
        measures.kind == .phone ? CGSize(width: min(300, measures.column), height: 116) : CGSize(width: 344, height: 132)
    }

    var body: some View {
        let size = Self.size(measures)
        Button(action: open) {
            HStack(spacing: 14) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(name).lettering(17, .bold).foregroundStyle(theme.text).lineLimit(textSize.isAccessibilitySize ? 4 : 2)
                    ForEach(facts, id: \.self) { Text($0).lettering(13, .medium).foregroundStyle(theme.muted).lineLimit(1) }
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
                // Larger words need the room.
                if !textSize.isAccessibilitySize { if posters.isEmpty { IconView(.list, size: 26).foregroundStyle(theme.muted) } else { fan(size.height - 28) } }
            }
            .padding(14)
            .frame(width: size.width)
            .frame(minHeight: size.height)
            .background(theme.surface, in: .rect(cornerRadius: theme.stillCorner))
        }
        .buttonStyle(.lift)
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel(([name] + facts).joined(separator: ", "))
    }

    /// The first one in front, and each of the others a little smaller and farther right.
    private func fan(_ height: Double) -> some View {
        let step = 17.0, first = (height * 2 / 3).rounded()
        return ZStack(alignment: .leading) {
            ForEach(Array(posters.prefix(3).enumerated()).reversed(), id: \.offset) { place, address in
                let high = (height * (1 - 0.13 * Double(place))).rounded(), size = CGSize(width: (high * 2 / 3).rounded(), height: high)
                Artwork(address: address, size: size, shape: .poster)
                    .background { RoundedRectangle(cornerRadius: theme.posterCorner + 2).fill(theme.surface).padding(-2) }
                    .offset(x: first + step * Double(place) - size.width)
            }
        }
        .frame(width: first + step * Double(min(3, posters.count) - 1), height: height, alignment: .leading)
    }
}

extension ListCard {
    init(_ list: TitleList, open: @escaping () -> Void) {
        self.init(name: list.name, facts: list.facts, posters: list.posters ?? [], open: open)
    }

    init(_ list: AddonList, open: @escaping () -> Void) {
        self.init(name: list.name, facts: [tr("From \(list.addon)")], posters: list.posters, open: open)
    }
}

extension TitleList {
    /// How many, and whose it is.
    var facts: [String] { [size.map { tr("\(count: $0) titles") }, owner.map { tr("By \($0) on MDBList") }].compactMap { $0 } }
}

/// The cards of lists, which can be kept from here.
struct ListStrip: View {
    var addons: [AddonList] = []
    let lists: [TitleList]
    var onOpen: () -> Void = {}
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme

    var body: some View {
        Strip {
            ForEach(addons) { list in ListCard(list) { open(.discover(choice: list.id)) } }
            ForEach(lists) { list in
                let isKept = KeptLists.shared.holds(list)
                ListCard(list) { open(.list(list)) }
                    #if os(iOS)
                    .contentShape(.contextMenuPreview, RoundedRectangle(cornerRadius: theme.stillCorner))
                    #endif
                    .contextMenu { MenuButton(isKept ? tr("Don’t keep this list") : tr("Keep this list"), isKept ? .close : .library) { KeptLists.shared.toggle(list) } }
            }
        }
    }

    private func open(_ step: PageStep) {
        onOpen()
        places.push(step)
    }
}

/// Lists that are on their way.
struct BlankLists: View {
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let size = ListCard.size(measures)
        Strip {
            ForEach(0..<Int(measures.page / size.width) + 1, id: \.self) { place in
                RoundedRectangle(cornerRadius: theme.stillCorner).fill(theme.surface).frame(width: size.width, height: size.height).breathes(place)
            }
        }
        .scrollDisabled(true)
        .accessibilityHidden(true)
    }
}
