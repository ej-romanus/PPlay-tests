import SwiftUI

/// The year that can be looked back on now, for the card and the menu that lead to it. Main thread only.
@MainActor @Observable
final class Years {
    static let shared: Years = {
        #if DEBUG
        if CoreNetwork.isDemo { return Years(folder: CoreNetwork.demoFolder) }
        #endif
        return Years(folder: .appSupport)
    }()

    private var year: Year?
    /// Whose it is. What the last account watched is nobody else's to see.
    private var owner: String?
    /// What is on the device of an account's year.
    @ObservationIgnored private var kept: (owner: String, year: KeptYear)?
    @ObservationIgnored private var hasTidied = false
    @ObservationIgnored private let folder: URL
    @ObservationIgnored private let seal: @Sendable () throws -> Seal
    private static let disk = DispatchQueue(label: "com.pplay.year", qos: .utility)

    init(folder: URL, seal: @escaping @Sendable () throws -> Seal = Seal.current) { (self.folder, self.seal) = (folder, seal) }

    private static func owner(of account: Account) -> String { account.email.map { HomeShown.owner(email: $0) } ?? HomeShown.guest }

    func year(of account: Account, on now: Date = Date()) -> Year? {
        guard let year, owner == Self.owner(of: account), year.number == Year.toShow(on: now) else { return nil }
        return year
    }

    /// - Parameter again: something was watched since the last time.
    func look(with core: Core, again: Bool = false) async {
        guard Year.toShow(on: Date()) != nil else { return tidy() }
        // Every account button asks, and once is enough.
        guard again || year(of: core.account) == nil, let past = await core.past() else { return }
        look(at: past, of: core.account)
    }

    func look(at past: WatchedPast, of account: Account, on now: Date = Date()) {
        guard let number = Year.toShow(on: now) else { return }
        let found = year(number, in: past, of: account, on: now), owner = Self.owner(of: account)
        if self.owner != owner { self.owner = owner }
        if year != found { year = found }
    }

    /// Any year. The one that can be looked back on is told with all that was ever known of it, and that is kept.
    func year(_ number: Int, in past: WatchedPast, of account: Account, on now: Date = Date()) -> Year? {
        let diary = Letterboxd.shared.films.diary, owner = Self.owner(of: account)
        guard number == Year.toShow(on: now), let before = kept(number, of: owner) else { return Year.of(past: past, diary: diary, year: number) }
        let next = before.with(Year.titles(of: past, year: number))
        if next != before {
            kept = (owner, next)
            Self.disk.async { [folder, seal] in next.write(for: owner, in: folder, seal) }
        }
        return Year.of(past: past, diary: diary, year: number, kept: next.titles)
    }

    /// `nil` while it can't be read.
    private func kept(_ number: Int, of owner: String) -> KeptYear? {
        if let kept, kept.owner == owner, kept.year.number == number { return kept.year }
        // After what was changed a moment ago is written.
        guard let found = Self.disk.sync(execute: { KeptYear.read(number, of: owner, in: folder, seal) }) else { return nil }
        kept = (owner, found)
        return found
    }

    private func tidy() {
        guard !hasTidied else { return }
        hasTidied = true
        Self.disk.async { [folder] in KeptYear.removeAll(in: folder) }
    }

    /// For tests.
    func flush() { Self.disk.sync {} }
}

/// What was watched is kept with its year as soon as a film closes.
struct KeepsTheYear: ViewModifier {
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage

    func body(content: Content) -> some View {
        content.onChange(of: stage.covers) { _, covers in
            guard !covers, !Device.isTesting, Year.toShow(on: Date()) != nil else { return }
            Task {
                // Until the core has the last place too.
                try? await Task.sleep(for: .seconds(3))
                await Years.shared.look(with: core, again: true)
            }
        }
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
