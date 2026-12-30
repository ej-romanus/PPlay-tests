import SwiftUI

/// The end of a title's page: who made it, who plays in it, and what else is known. A name leads to what else they did.
struct TitleAbout: View {
    let title: TitleRef
    let details: Title.Details
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    /// By their names.
    @State private var known: [String: Person] = [:]

    /// Some add-ons name everyone down to the last extra.
    private static let mostNames = 15

    struct Fact: Identifiable, Equatable {
        var name, value: String

        var id: String { name }
    }

    var body: some View {
        let cast = Self.names(details.cast), hasFaces = CastStrip.isWorthIt(cast, known), directors = Self.names(details.directors), facts = Self.facts(details)
        if !cast.isEmpty || !directors.isEmpty || !facts.isEmpty || title.page != nil {
            VStack(alignment: .leading, spacing: measures.kind == .phone ? 16 : 18) {
                if hasFaces {
                    RowHead(tr("Cast"))
                    CastStrip(people: cast, known: known, look: look).padding(.bottom, 14)
                }
                RowHead(tr("About \(details.name)"))
                VStack(alignment: .leading, spacing: 18) {
                    if !cast.isEmpty, !hasFaces { people(tr("Cast"), cast) }
                    if !directors.isEmpty { people(directors.count == 1 ? tr("Director") : tr("Directors"), directors) }
                    ForEach(facts) { fact in
                        VStack(alignment: .leading, spacing: 3) {
                            Text(fact.name).lettering(14).foregroundStyle(theme.muted)
                            Text(fact.value).lettering(16, .medium).foregroundStyle(theme.text).fixedSize(horizontal: false, vertical: true)
                        }
                        .accessibilityElement(children: .combine)
                    }
                    if let page = title.page {
                        ShareLink(item: page, subject: Text(details.name)) { Caption(tr("Share"), .link) }
                            .buttonStyle(.theme(.quiet, height: 48))
                    }
                }
                .frame(maxWidth: 760, alignment: .leading)
                .padding(.horizontal, measures.margin)
            }
            .task(id: title.id) {
                let found = await Faces.shared.people(cast + directors, in: title.id)
                if !found.isEmpty, !Task.isCancelled { withAnimation(Motion.page(reduced: reducesMotion)) { known = found } }
            }
        }
    }

    private func people(_ name: String, _ people: [String]) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(name).lettering(14).foregroundStyle(theme.muted).accessibilityAddTraits(.isHeader)
            Wrap(gap: 8, lineGap: 8) {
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

    static func facts(_ details: Title.Details) -> [Fact] {
        let genres = names(details.genres), countries = names(details.countries)
        return [genres.isEmpty ? nil : Fact(name: genres.count == 1 ? tr("Genre") : tr("Genres"), value: genres.map { tr(known: $0) }.joined(separator: ", ")),
                countries.isEmpty ? nil : Fact(name: tr("Made in"), value: countries.map(country).joined(separator: ", "))].compactMap { $0 }
    }
}

extension TitleRef {
    /// A page about it that anyone can open, for passing it on. Only what IMDb numbers has one.
    var page: URL? { id.wholeMatch(of: #/tt[0-9]{1,12}/#) == nil ? nil : URL(string: "https://www.imdb.com/title/\(id)/") }
}
