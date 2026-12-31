import SwiftUI

/// The year that can be looked back on now, for the card and the menu that lead to it. Main thread only.
@MainActor @Observable
final class Years {
    static let shared = Years()

    private var year: Year?
    /// Whose it is. What the last account watched is nobody else's to see.
    private var owner: String?

    func year(of account: Account) -> Year? { owner == account.email ? year : nil }

    func look(with core: Core) async {
        // Every account button asks, and once is enough.
        guard Year.toShow(on: Date()) != nil, year(of: core.account) == nil, let past = await core.past() else { return }
        look(at: past, of: core.account)
    }

    func look(at past: WatchedPast, of account: Account) {
        let found = Year.toShow(on: Date()).flatMap { Year.of(past: past, diary: Letterboxd.shared.films.diary, year: $0) }
        if owner != account.email { owner = account.email }
        if year != found { year = found }
    }
}

enum YearWords {
    static func name(_ year: Int) -> String { tr("Your \(String(year))") }

    /// "38 films and 9 series"
    static func count(_ year: Year) -> String {
        Words.list(PastWords.figures(films: year.films, series: year.series).map { "\($0.number) \($0.name)" })
    }

    static func month(_ month: Int) -> String {
        var calendar = Calendar(identifier: .gregorian)
        calendar.locale = AppLanguage.locale
        let names = calendar.standaloneMonthSymbols
        return names.indices.contains(month - 1) ? names[month - 1].asHeading : ""
    }

    static func diary(_ year: Year) -> String? { year.hasDiary ? tr("Films from your Letterboxd diary count too.") : nil }

    /// All that a page says, for VoiceOver.
    static func sentence(_ page: Year.Page, _ year: Year) -> String {
        func join(_ parts: [String?]) -> String { parts.compactMap { $0 }.joined(separator: ", ") }
        switch page {
        case .start: return join([name(year.number), tr("A look back at what you watched")])
        case .numbers: return join([tr("In \(String(year.number)) you watched \(count(year))"), diary(year)])
        case .month:
            guard let fullest = year.fullest else { return "" }
            return join([tr("Your fullest month"), month(fullest.month), tr("\(count: fullest.titles.count) titles")] + fullest.titles.prefix(3).map(\.title.name))
        case .most: return join([tr("Most of your time")] + year.most.flatMap { [$0.title.name, PastWords.time($0.seconds)] } + [tr("All the time since you began each of them")])
        case .ends:
            guard let ends = year.ends else { return "" }
            return join([tr("The first film"), ends.first.title.name, LetterboxdWords.day(ends.first.day), tr("The last title"), ends.last.title.name, LetterboxdWords.day(ends.last.day)])
        case .stars:
            guard let title = year.starred, let rating = title.rating else { return "" }
            return join([tr("Your most stars"), title.title.name, tr("your rating is \(rating.formatted()) out of 5"), tr("On Letterboxd")])
        case .wall: return join([name(year.number), count(year), diary(year)])
        }
    }
}

extension Year {
    /// From the top to the foot of a page, dark enough for white words in every theme.
    @MainActor static func tones(of title: Title?) -> [Tone] {
        guard let title else { return Drawing(TitleRef(type: "", id: "", name: "")).tones }
        guard let tint = Pictures.shared.knownTint(of: title.title.poster) else { return Drawing(title.title).tones }
        return [tint.lit(by: 2.1, strength: 1.3), tint]
    }
}

/// A poster of the year. Films that only Letterboxd knows are drawn.
struct YearPoster: View {
    let title: Year.Title
    let size: CGSize

    var body: some View { Artwork(address: title.title.poster, size: size, shape: .poster, drawing: Drawing(title.title)) }
}

/// Leads to the year, at the top of what someone has watched.
struct YearCard: View {
    let year: Year
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: theme.cardCorner)
        Button { places.openYear(year.number) } label: {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(YearWords.name(year.number)).titleLettering(30, for: YearWords.name(year.number)).lineLimit(1).minimumScaleFactor(0.6)
                    Text(YearWords.count(year)).lettering(15, .semibold).foregroundStyle(.white.opacity(0.8))
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                HStack(spacing: -22) {
                    ForEach(Array(year.titles.prefix(3).enumerated()), id: \.offset) { place, title in
                        YearPoster(title: title, size: CGSize(width: 48, height: 72)).zIndex(Double(-place))
                    }
                }
                IconView(.right, size: 18)
            }
            .foregroundStyle(.white)
            .padding(.horizontal, 18).padding(.vertical, 14)
            .frame(maxWidth: 560, minHeight: 100)
            .background { LinearGradient(colors: Year.tones(of: year.titles.first).map(\.color), startPoint: .topLeading, endPoint: .bottomTrailing) }
            .clipShape(shape)
        }
        .buttonStyle(.press)
        .padding(.horizontal, measures.margin)
        .accessibilityLabel("\(YearWords.name(year.number)), \(YearWords.count(year))")
    }
}
