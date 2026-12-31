import Foundation

/// How "Like HDR releases" turns an ordinary film into HDR: the gamma of the screen it was made for, and how many times as bright each tone gets.
/// The figures come from films that are sold in both ways, see scripts/models/hdr.
struct HDRRecipe: Equatable {
    /// Whom it was found for.
    enum Kind { case title, studio, anime, others }

    var kind: Kind
    var gamma, base, shade, foot, white, power: Float
    /// What is left to a title's own colours, as `SMPVLift` takes it: how many times as bright red, green and blue get on top.
    var tints: Data?

    /// Anime is put into HDR as it is, with white at 100 nits, as a usual screen shows it.
    static let anime = HDRRecipe(kind: .anime, gamma: 2.2, base: 1, shade: 0, foot: 1, white: 0, power: 1)
    /// Nearly all others, drawn or filmed, follow one curve closely: 1.5 to 2 times as bright up to the middle tones, and four to five times in white.
    static let others = HDRRecipe(kind: .others, gamma: 2.4, base: 1.157, shade: 0.128, foot: 0.077, white: 3.22, power: 3.76)
    /// For titles whose two versions were compared, by their number at IMDb. Nothing in an ordinary film tells what was done to its HDR version, so
    /// only the comparison helps with those that went their own way. Where several films of one studio agree, the list also has others of its films.
    static let titles = read(Bundle.main.url(forResource: "HDRRecipes", withExtension: "json").flatMap { try? Data(contentsOf: $0) } ?? Data())

    /// The one that comes closest to the real HDR version, as far as anyone knows.
    static func best(imdb: String?, isAnime: Bool, titles: [String: HDRRecipe] = HDRRecipe.titles) -> HDRRecipe {
        imdb.flatMap { titles[$0] } ?? (isAnime ? .anime : .others)
    }

    /// A list of titles, each with its six figures in the order they have here. One that no film could have is left out.
    static func read(_ list: Data) -> [String: HDRRecipe] {
        struct Entry: Decodable { var imdb: String, recipe: [Float]?, studio: Bool?, tints: Data? }
        let entries = (try? JSONDecoder().decode([Entry].self, from: list)) ?? []
        return Dictionary(entries.compactMap { entry -> (String, HDRRecipe)? in
            guard let of = entry.recipe, of.count == 6 else { return nil }
            let recipe = HDRRecipe(kind: entry.studio == true ? .studio : .title, gamma: of[0], base: of[1], shade: of[2], foot: of[3], white: of[4], power: of[5],
                                   tints: entry.tints?.count == 13 * 13 * 13 * 3 ? entry.tints : nil)
            return recipe.isSound ? (entry.imdb, recipe) : nil
        }, uniquingKeysWith: { $1 })
    }

    /// The light of a tone from 0 to 1, where 1 is 100 nits.
    func light(_ tone: Float) -> Float { pow(tone, gamma) * (base + shade / (tone + foot) + white * pow(tone, power)) }

    /// Brighter stays brighter, and white is neither dimmer than half of ordinary white nor beyond 1,000 nits.
    var isSound: Bool {
        guard 1.8...3 ~= gamma, foot > 0, power >= 1 else { return false }
        let steps = (0...64).map { light(Float($0) / 64) }
        return zip(steps, steps.dropFirst()).allSatisfy { $0 <= $1 } && 0.5...10 ~= steps[64]
    }

    /// As bright as the viewer wants it. Where that would go beyond 1,000 nits, or make something bright darker than what is around it, it goes as
    /// far as it can.
    func with(_ glow: HDRGlow) -> HDRRecipe {
        guard !glow.isPlain else { return self }
        for part in stride(from: 1.0, through: 0.1, by: -0.1) {
            let all = Float(pow(HDRGlow.times(glow.brightness), part)), lights = Float(pow(HDRGlow.times(glow.highlights), part))
            var next = self
            // White gets that much brighter, and darker tones less and less.
            let more = light(1) * (lights - 1)
            if white == 0, more > 0 { next.power = 4 }
            (next.base, next.shade, next.white) = (base * all, shade * all, (white + more) * all)
            if next.isSound { return next }
        }
        return self
    }

    var engine: SMPVRecipe { SMPVRecipe(gamma: gamma, base: base, shade: shade, foot: foot, white: white, power: power) }

    /// For the statistics.
    var words: String {
        switch kind {
        case .title: "HDR like this title’s own release"
        case .studio: "HDR like other releases of its studio"
        case .anime: "HDR like releases of anime"
        case .others: "HDR like releases"
        }
    }
}
