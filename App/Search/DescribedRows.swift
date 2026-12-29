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

/// Shows that one can describe something too, in English, or have a title picked.
struct DescribeStrip: View {
    let search: (String) -> Void
    @Environment(Core.self) private var core
    @Environment(\.openTitle) private var openTitle
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @State private var picking = false
    @State private var hasFailed = false

    private static let examples = [
        "Feel-good films", "Korean thrillers", "90s comedies", "Films under 90 minutes", "Scary films from the 80s", "British crime series", "Hidden gems",
        "Films about time travel", "Oscar-winning dramas", "Nordic crime series", "Sci-fi series", "Films with robots", "French comedies", "Heist films",
        "Best documentaries", "Animated family films", "Spy films", "Classic westerns", "Japanese films", "New horror films",
    ]

    private var day: String { Date.now.formatted(.iso8601.year().month().day()) }

    /// Others every day.
    private var examples: [String] {
        var dice = Dice(day + "/examples")
        return Array(Self.examples.shuffled(using: &dice).prefix(6))
    }

    var body: some View {
        HomeSection(name: AppLanguage.isEnglish ? "Or describe it" : tr("Can’t decide?")) {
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
                    // Only English descriptions are understood.
                    if AppLanguage.isEnglish { ForEach(examples, id: \.self) { text in Chip(text: text, isOn: false) { search(text) } } }
                }
            }
            .scrollIndicators(.hidden)
            .contentMargins(.horizontal, measures.margin, for: .scrollContent)
            .scrollClipDisabled()
            .showsArrows(32)
        }
    }

    /// The genres of what is kept or loved, the most frequent first.
    private var taste: [String] {
        let genres = core.about.flatMap { AlikeGenres.usual($0.genres) }
        let counts = Dictionary((genres + Letterboxd.shared.loved.flatMap(\.genres)).map { ($0, 1) }, uniquingKeysWith: +)
        return counts.sorted { ($1.value, $0.key) < ($0.value, $1.key) }.map(\.key)
    }

    private func pick() {
        picking = true
        let seen = core.seenTitles, taste = taste, day = day
        Task {
            let pages = HomePlan.usual(nil)
            var dice = SystemRandomNumberGenerator()
            let title = Surprise.pick(await PopularLists.shared.titles(pages) ?? [], taste: taste, seen: seen, day: day, using: &dice)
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
