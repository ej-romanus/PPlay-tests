import SwiftUI

/// The films and series that fit what the viewer described, each kind in a row of its own.
struct DescribedRows: View {
    let rows: [DescribedFinder.Row]
    let onOpen: () -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        ForEach(rows) { row in
            HomeSection(name: row.name) {
                Strip { ForEach(row.items, id: \.key) { TitleCard($0, size: measures.poster, onOpen: onOpen).titleMenu($0) } }
            }
        }
    }
}

/// Shows that one can describe something too, or have a title picked.
struct DescribeStrip: View {
    let search: (String) -> Void
    @Environment(Core.self) private var core
    @Environment(\.openTitle) private var openTitle
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @State private var picking = false
    @State private var hasFailed = false

    /// `Wished` understands them in every language, and the tests make sure of it.
    static let examples = [
        tr("Feel-good films"), tr("Korean thrillers"), tr("90s comedies"), tr("Films under 90 minutes"), tr("Scary films from the 80s"),
        tr("British crime series"), tr("Hidden gems"), tr("Films about time travel"), tr("Oscar-winning dramas"), tr("Nordic crime series"),
        tr("Sci-fi series"), tr("Films with robots"), tr("French comedies"), tr("Heist films"), tr("Best documentaries"), tr("Animated family films"),
        tr("Spy films"), tr("Classic westerns"), tr("Japanese films"), tr("New horror films"),
    ]

    private var day: String { Date.now.formatted(.iso8601.year().month().day()) }

    /// Others every day.
    private var examples: [String] {
        var dice = Dice(day + "/examples")
        return Array(Self.examples.shuffled(using: &dice).prefix(6))
    }

    var body: some View {
        HomeSection(name: tr("Or describe it")) {
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    Button(action: pick) {
                        HStack(spacing: 8) {
                            if picking { ProgressView().controlSize(.small).tint(theme.ink.color) } else { IconView(.bolt, size: 17) }
                            Text(hasFailed ? tr("Nothing to pick from") : tr("Pick for me")).lettering(15, .bold).lineLimit(1)
                        }
                        .foregroundStyle(theme.ink)
                        .padding(.horizontal, 17)
                        .frame(minHeight: 44)
                        .background(theme.selected, in: .rect(cornerRadius: min(theme.corner, 22)))
                    }
                    .buttonStyle(.press)
                    .disabled(picking)
                    .accessibilityHint("Opens a well-liked title you haven’t watched yet")
                    ForEach(examples, id: \.self) { text in Chip(text: text, isOn: false) { search(text) } }
                }
            }
            .scrollIndicators(.hidden)
            .contentMargins(.horizontal, measures.margin, for: .scrollContent)
            .scrollClipDisabled()
            .showsArrows(32)
        }
    }

    private func pick() {
        picking = true
        let seen = core.seenTitles, day = day
        Task {
            let taste = await TasteKeeper.shared.now(core), listed = await PopularLists.shared.titles(HomePlan.usual(nil)) ?? []
            var dice = SystemRandomNumberGenerator()
            let title = Surprise.pick(AlikeTitle.once(listed + taste.table.titles), taste: taste, seen: seen, day: day, using: &dice)
            picking = false
            hasFailed = title == nil
            if let title { openTitle(TitleRef(title.asPoster)) }
        }
    }
}

/// For a name that was mistyped.
struct MeantNames: View {
    let names: [String]
    let search: (String) -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text("Did you mean").lettering(15, .semibold).foregroundStyle(theme.muted).accessibilityAddTraits(.isHeader)
            RowOfChips { ForEach(names, id: \.self) { name in Chip(text: name, isOn: false) { search(name) } } }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, measures.margin)
    }
}

/// Beside each other, and below each other where there is no room for that.
private struct RowOfChips<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 8) { content }
            VStack(alignment: .leading, spacing: 8) { content }
        }
    }
}
