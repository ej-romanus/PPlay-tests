import Foundation

/// Which languages a film was most likely made in, from the countries that its catalogue names.
enum Origin {
    /// In the order of the countries, and nothing for those that say little.
    static func languages(of countries: [String]) -> [String] {
        var found: [String] = []
        for language in countries.flatMap(languages) where !found.contains(language) { found.append(language) }
        return found
    }

    /// What is made in these is hardly ever shot in English, even when a file starts in English.
    static let own: Set<String> = ["ja", "ko", "zh", "hi", "ta", "te", "ml", "kn", "th", "tr", "fa", "id", "vi"]
    /// Files hardly ever start in one of these unless the film was made in it.
    static let neverDubs: Set<String> = ["ja", "ko", "zh"]

    private static func languages(of country: String) -> [String] {
        let name = country.trimmingCharacters(in: .whitespaces).lowercased()
        if let known = spoken[name] { return known }
        // Some catalogues only give the two letters.
        guard name.count == 2, let long = Locale(identifier: "en_US").localizedString(forRegionCode: name.uppercased()) else { return [] }
        return spoken[long.lowercased()] ?? []
    }

    private static let spoken: [String: [String]] = {
        let groups: [(languages: [String], countries: [String])] = [
            (["en"], ["us", "usa", "united states", "united states of america", "uk", "united kingdom", "australia", "new zealand", "canada", "ireland"]),
            (["ja"], ["japan"]), (["ko"], ["south korea", "korea", "republic of korea"]),
            (["zh"], ["china", "china mainland", "hong kong", "hong kong sar china", "taiwan"]),
            (["fr"], ["france"]), (["fr", "nl"], ["belgium"]), (["de"], ["germany", "west germany", "austria"]), (["de", "fr"], ["switzerland"]),
            (["es"], ["spain", "mexico", "argentina", "chile", "colombia"]), (["it"], ["italy"]), (["pt"], ["brazil", "portugal"]),
            (["ru"], ["russia", "soviet union"]), (["uk"], ["ukraine"]), (["hi", "ta", "te", "ml", "kn"], ["india"]),
            (["tr"], ["turkey", "türkiye"]), (["da"], ["denmark"]), (["sv"], ["sweden"]), (["no"], ["norway"]), (["fi"], ["finland"]),
            (["is"], ["iceland"]), (["nl"], ["netherlands"]), (["pl"], ["poland"]), (["cs"], ["czech republic", "czechia"]), (["hu"], ["hungary"]),
            (["ro"], ["romania"]), (["el"], ["greece"]), (["he"], ["israel"]), (["fa"], ["iran"]), (["th"], ["thailand"]), (["id"], ["indonesia"]),
            (["vi"], ["vietnam"]),
        ]
        return Dictionary(groups.flatMap { group in group.countries.map { ($0, group.languages) } }, uniquingKeysWith: { first, _ in first })
    }()
}
