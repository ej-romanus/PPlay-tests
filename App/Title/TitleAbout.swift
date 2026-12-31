import SwiftUI

/// The end of a title's page: who made it, who plays in it, and what else is known. A name leads to what else they did.
struct TitleAbout: View {
    let title: TitleRef
    let details: Title.Details
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Environment(\.dynamicTypeSize) private var textSize
    /// By their names.
    @State private var known: [String: Person] = [:]

    /// Some add-ons name everyone down to the last extra.
    private static let mostNames = 15

    struct Fact: Identifiable, Equatable {
        var name, value: String

        var id: String { name }
    }

    var body: some View {
        let cast = Self.names(details.cast), hasFaces = CastStrip.isWorthIt(cast, known), directors = Self.names(details.directors), facts = Self.facts(details, awards: CalloutFacts.shared.shown[title.id]?.awards)
        if !cast.isEmpty || !directors.isEmpty || !facts.isEmpty {
            VStack(alignment: .leading, spacing: measures.kind == .phone ? 16 : 18) {
                if hasFaces {
                    RowHead(tr("Cast"))
                    CastStrip(people: cast, known: known, look: look).padding(.bottom, 14)
                }
                RowHead(tr("About \(details.name)"))
                Group {
                    if measures.kind == .wide, measures.hasTopBar, !textSize.isAccessibilitySize {
                        VStack(alignment: .leading, spacing: 18) {
                            if !cast.isEmpty, !hasFaces { people(tr("Cast"), cast) }
                            HStack(alignment: .top, spacing: 48) {
                                if !directors.isEmpty { self.directors(directors).frame(maxWidth: 260, alignment: .leading) }
                                ForEach(Self.columns(facts), id: \.first?.id) { column in
                                    VStack(alignment: .leading, spacing: 18) { ForEach(column) { line($0) } }.frame(maxWidth: 260, alignment: .leading)
                                }
                            }
                        }
                    } else {
                        VStack(alignment: .leading, spacing: 18) {
                            if !cast.isEmpty, !hasFaces { people(tr("Cast"), cast) }
                            if !directors.isEmpty { self.directors(directors) }
                            ForEach(facts) { line($0) }
                        }
                        .frame(maxWidth: 760, alignment: .leading)
                    }
                }
                .padding(.horizontal, measures.margin)
            }
            .task(id: title.id) {
                let found = await Faces.shared.people(cast + directors, in: title.id)
                if !found.isEmpty, !Task.isCancelled { withAnimation(Motion.page(reduced: reducesMotion)) { known = found } }
            }
        }
    }

    private func directors(_ directors: [String]) -> some View { people(directors.count == 1 ? tr("Director") : tr("Directors"), directors) }

    private func line(_ fact: Fact) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(fact.name).lettering(14).foregroundStyle(theme.muted)
            Text(fact.value).lettering(16, .medium).foregroundStyle(theme.text).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }

    private func people(_ name: String, _ people: [String]) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(name).lettering(14).foregroundStyle(theme.muted).accessibilityAddTraits(.isHeader)
            Wrap(gap: 6, lineGap: 2) {
                ForEach(people, id: \.self) { person in
                    Chip(text: person, isOn: false) { look(for: person) }.accessibilityHint(known[person] == nil ? tr("Searches for more with this name") : tr("Shows what else they did"))
                }
            }
        }
    }

    private func look(for person: String) {
        if let person = known[person] { return places.open(person) }
        places.searchText = person
        places.show(.search)
    }

    /// Each once, because some are there twice, such as someone who plays two parts.
    static func names(_ names: [String]) -> [String] {
        var seen: Set<String> = []
        let names = names.compactMap(HomeWords.story).filter { seen.insert($0.lowercased()).inserted }
        return Array(names.prefix(mostNames))
    }

    /// Add-ons name countries in English.
    private static func country(_ name: String) -> String {
        guard !AppLanguage.isEnglish else { return name }
        let others = ["USA": "US", "United States of America": "US", "UK": "GB", "West Germany": "DE"]
        return (others[name] ?? codes[name]).flatMap { AppLanguage.locale.localizedString(forRegionCode: $0) } ?? name
    }

    private static let codes: [String: String] = {
        let english = Locale(identifier: "en_US")
        return Dictionary(Locale.Region.isoRegions.compactMap { region in
            english.localizedString(forRegionCode: region.identifier).map { ($0, region.identifier) }
        }, uniquingKeysWith: { first, _ in first })
    }()

    /// - Parameter awards: in English, as their list has them.
    static func facts(_ details: Title.Details, awards: String? = nil, now: Date = Date()) -> [Fact] {
        let genres = names(details.genres), countries = names(details.countries)
        // What is still to come stands further up.
        let released = details.released.flatMap { $0.timeIntervalSince(now) < 0 ? day($0) : nil }
        return [genres.isEmpty ? nil : Fact(name: genres.count == 1 ? tr("Genre") : tr("Genres"), value: genres.map { tr(known: $0) }.joined(separator: ", ")),
                released.map { Fact(name: tr("Came out"), value: $0) },
                AppLanguage.isEnglish ? awards.flatMap { $0.isEmpty ? nil : Fact(name: tr("Awards"), value: $0) } : nil,
                countries.isEmpty ? nil : Fact(name: tr("Made in"), value: countries.map(country).joined(separator: ", "))].compactMap { $0 }
    }

    /// Most add-ons only know the day, and write it as midnight in London. Further west that would be the day before.
    private static func day(_ released: Date) -> String {
        var style = Date.FormatStyle.dateTime.day().month(.wide).year()
        if released.timeIntervalSince1970.truncatingRemainder(dividingBy: 86_400) == 0 { style.timeZone = .gmt }
        return released.formatted(style)
    }

    /// Beside each other. There is room for three besides the directors, so the awards go under where it was made.
    static func columns(_ facts: [Fact]) -> [[Fact]] { facts.count < 4 ? facts.map { [$0] } : [[facts[0]], [facts[1]], [facts[3], facts[2]]] }
}

extension TitleRef {
    /// A page about it that anyone can open, for passing it on. Only what IMDb numbers has one.
    var page: URL? { id.wholeMatch(of: #/tt[0-9]{1,12}/#) == nil ? nil : URL(string: "https://www.imdb.com/title/\(id)/") }
}
