import Observation
import SwiftUI

/// The one thing that speaks most for a title, as a line over its artwork.
enum Callout: Hashable {
    enum Prize: String, CaseIterable { case oscar = "Oscar", emmy = "Emmy" }

    /// Among the ten that most people watch.
    case popular(Int, isSeries: Bool)
    /// "Comes out on March 14"
    case coming(String)
    case season(Int)
    case won(Prize, Int)
    case nominated
    case rated
    case new

    private static let highRating = 8.5, seasonDays = 30.0

    /// - Parameters:
    ///   - about: with its prizes and IMDb's rating, as far as that is known.
    ///   - isNew: it came out a short while ago.
    ///   - coming: when a film comes out that nobody can have yet. Whoever wants to see it needs that first.
    static func best(coming: String? = nil, rank: Int?, isSeries: Bool, episodes: [Episode] = [], about: AlikeTitle?, rating: Double? = nil, isNew: Bool, now: Date = Date()) -> Callout? {
        if let coming { return .coming(coming) }
        if let rank { return .popular(rank, isSeries: isSeries) }
        if let season = newSeason(in: episodes, now: now) { return .season(season) }
        if let about {
            for prize in Prize.allCases { if let count = about.count(of: prize.rawValue, after: "Won ") { return .won(prize, count) } }
            if about.count(of: Prize.oscar.rawValue, after: "Nominated for ") != nil { return .nominated }
        }
        if let rating = rating ?? about?.rating, rating >= highRating { return .rated }
        return isNew ? .new : nil
    }

    /// The newest one, once its first episode came out. Of the first season everything is new.
    private static func newSeason(in episodes: [Episode], now: Date) -> Int? {
        let firsts = episodes.filter { $0.episode == 1 && !$0.upcoming && ($0.season ?? 0) > 1 }
        guard let first = firsts.max(by: { ($0.season ?? 0) < ($1.season ?? 0) }), let released = first.released else { return nil }
        return 0...seasonDays * 24 * 60 * 60 ~= now.timeIntervalSince(released) ? first.season : nil
    }

    var words: String {
        switch self {
        case .popular(let rank, let isSeries): isSeries ? tr("Number \(rank) in popular series") : tr("Number \(rank) in popular films")
        case .coming(let when): when
        case .season(let number): tr("Season \(number) is out now")
        case .won(.oscar, let count): tr("Won \(count: count) Oscars")
        case .won(.emmy, let count): tr("Won \(count: count) Emmys")
        case .nominated: tr("Nominated for an Oscar")
        case .rated: tr("Highly rated")
        case .new: tr("New", "title")
        }
    }

    /// `nil` for the one that has words on its tile.
    var icon: Icon? {
        switch self {
        case .popular: nil
        case .coming: .calendar
        case .season: .tv
        case .won, .nominated: .trophy
        case .rated: .star
        case .new: .bell
        }
    }
}

extension AlikeTitle {
    /// 6 for "Oscar" in "Won 6 Oscars. 177 wins", or in "Won 6 Oscars and 1 Emmy". Only the first sentence says it of single prizes.
    func count(of prize: String, after start: String) -> Int? {
        guard let awards, awards.hasPrefix(start), let sentence = awards.split(separator: ".").first else { return nil }
        let words = sentence.split(separator: " ")
        guard let place = words.firstIndex(where: { $0.hasPrefix(prize) }) else { return nil }
        // "1 Primetime Emmy"
        return words[..<place].last { Int($0) != nil }.flatMap { Int($0) }
    }
}

/// What is known for that line about the titles that were looked at.
@MainActor @Observable
final class CalloutFacts {
    static let shared = CalloutFacts()

    /// After this long the words over the artwork have settled, and one line more would move them. It is there the next time.
    nonisolated static let patience = 1.0

    private(set) var shown: [String: AlikeTitle] = [:]
    @ObservationIgnored private var late: [String: AlikeTitle] = [:]
    @ObservationIgnored private let find: @Sendable (AlikeTitle) async -> AlikeTitle

    init(find: @escaping @Sendable (AlikeTitle) async -> AlikeTitle = { await AlikeLibrary.shared.about($0) }) { self.find = find }

    /// - Parameters:
    ///   - patience: how long an answer may take, in seconds.
    ///   - isEarly: its page still waits for the other words too.
    func ask(about title: TitleRef, patience: Double = CalloutFacts.patience, isEarly: () -> Bool = { false }) async {
        guard shown[title.id] == nil, title.type == "movie" || title.type == "series" else { return }
        if let known = late.removeValue(forKey: title.id) { return shown[title.id] = known }
        let began = ContinuousClock.now, found = await find(AlikeTitle(id: title.id, type: title.type, name: title.name))
        // Without a connection nothing is known, and it is worth another try.
        guard found.awards != nil || found.rating != nil || found.day != nil else { return }
        if isEarly() || ContinuousClock.now - began < .seconds(patience) { shown[title.id] = found } else { late[title.id] = found }
    }
}

/// Nothing for a title that nothing speaks for.
struct CalloutLine: View {
    let title: TitleRef
    var rating: Double?
    var episodes: [Episode] = []
    /// When a film comes out, in words.
    var coming: String?
    @Environment(\.theme) private var theme

    var body: some View {
        let about = CalloutFacts.shared.shown[title.id]
        if let best = Callout.best(coming: coming, rank: Charts.shared.rank(of: title.id, type: title.type), isSeries: title.type == HomeKind.series.rawValue,
                                   episodes: episodes, about: about, rating: rating, isNew: Newness.isNew(about?.day)) {
            // When a better one comes in late, it takes the place of the other.
            ZStack(alignment: .leading) { line(best).id(best).transition(.opacity.animation(.easeOut(duration: 0.2))) }
                .transition(.opacity.animation(.easeOut(duration: 0.2)))
                // The badge keeps its size.
                .dynamicTypeSize(...DynamicTypeSize.xLarge)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(best.words)
        }
    }

    private func line(_ callout: Callout) -> some View {
        HStack(spacing: 8) {
            Group {
                if let icon = callout.icon {
                    IconView(icon, size: 17)
                } else {
                    VStack(spacing: -2) {
                        Text("TOP").lettering(8, .bold)
                        Text("10").lettering(13, .bold)
                    }
                }
            }
            .foregroundStyle(theme.onAccent)
            .frame(width: 25, height: 27)
            .background(theme.accent, in: RoundedRectangle(cornerRadius: min(4, theme.corner)))
            Text(callout.words).lettering(15, .semibold).foregroundStyle(theme.heroText)
        }
    }
}
