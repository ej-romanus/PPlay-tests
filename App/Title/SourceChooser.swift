import Foundation

/// A source with what is known about it and where it came from.
struct SourceChoice: Identifiable, Equatable {
    var source: Source
    var facts: SourceFacts
    var addon: String
    /// How an anime stands on SeaDex.
    var advice: ReleaseAdvice.Rank?
    /// Its file is from another series with a similar name. Only the viewer can start it.
    var isStray = false

    var id: String { source.id }

    /// "4K Dolby Vision WEB-DL from Home Cloud"
    var summary: String { addon.isEmpty ? facts.described : tr("\(facts.described) from \(addon)") }

    /// "4K Dolby Vision WEB-DL, 14.2 GB"
    var short: String { [facts.described, sizeName].compactMap { $0 }.joined(separator: ", ") }

    /// "14.2 GB" or "640 MB", counted as add-ons do, so that both say the same.
    var sizeName: String? {
        guard let size = facts.size else { return nil }
        let megabytes = Double(size) / Double(1 << 20)
        if megabytes < 1000 { return tr("\(max(1, Int(megabytes.rounded()))) MB") }
        let tenths = Int((megabytes / 1024 * 10).rounded())
        return tenths % 10 == 0 || tenths >= 1000 ? tr("\(Int((Double(tenths) / 10).rounded())) GB") : tr("\(tenths / 10).\(tenths % 10) GB")
    }
}

/// Every source for the list, and the two that lead it.
struct SourceList: Equatable {
    /// What Play would start first, then the rest. After those come the ones that open elsewhere, and those that can't play.
    var all: [SourceChoice] = []
    /// Their ids. `nil` when there is nothing to choose between.
    var quality: String?
    var compatibility: String?
    /// Both are the best one under the limit on mobile data.
    var isLimited = false

    /// The picks, with the one that the viewer goes for first.
    func picks(for aim: SourceAim) -> [String] {
        let both = [quality, compatibility].compactMap { $0 }
        if both.count == 2, both[0] == both[1] { return [both[0]] }
        return aim == .quality ? both : both.reversed()
    }

    /// "Best quality", or `nil` for one that isn't a pick.
    func pickName(_ id: String) -> String? {
        switch (id == quality, id == compatibility) {
        case (true, true) where isLimited: tr("Best for mobile data")
        case (true, true): tr("Best quality and compatibility")
        case (true, false): SourceAim.quality.name
        case (false, true): SourceAim.compatibility.name
        case (false, false): nil
        }
    }
}

/// Which source Play starts, and the order of the list.
enum SourceChooser {
    /// What PPlay can play itself, the best first.
    static func ranked(_ sources: Sources, on screen: Screen, taste: SourceTaste, without tried: Set<String> = []) -> [SourceChoice] {
        let strays = strays(in: sources, taste)
        return ordered(choices(sources, on: screen, taste.advice, without: tried.union(strays)) { $0 == .link || $0 == .torrent }, by: taste,
                       last: StrayFiles.kept(sources.last, in: sources, without: strays, for: taste.film), on: screen)
    }

    /// Everything the add-ons sent.
    static func listed(_ sources: Sources, on screen: Screen, taste: SourceTaste) -> SourceList {
        let strays = strays(in: sources, taste)
        let playable = choices(sources, on: screen, taste.advice, without: strays) { $0 == .link || $0 == .torrent }
        var others = strays.isEmpty ? [] : choices(sources, on: screen, nil) { $0 == .link || $0 == .torrent }.filter { strays.contains($0.id) }
        for at in others.indices { others[at].isStray = true }
        func best(_ aim: SourceAim) -> String? {
            playable.count > 1 ? ordered(playable, by: SourceTaste(aim: aim, advice: taste.advice, limit: taste.limit), last: nil, on: screen).first?.id : nil
        }
        let isLimited = taste.limit != .none
        return SourceList(all: ordered(playable, by: taste, last: StrayFiles.kept(sources.last, in: sources, without: strays, for: taste.film), on: screen) + others
                              + choices(sources, on: screen, nil) { $0 == .page } + choices(sources, on: screen, nil) { $0 == .unsupported },
                          quality: best(isLimited ? taste.aim : .quality), compatibility: best(isLimited ? taste.aim : .compatibility),
                          isLimited: isLimited)
    }

    private static func strays(in sources: Sources, _ taste: SourceTaste) -> Set<String> {
        taste.film.map { StrayFiles.ids(in: sources, for: $0) } ?? []
    }

    private static func choices(_ sources: Sources, on screen: Screen, _ advice: ReleaseAdvice?, without tried: Set<String> = [],
                                where fits: (Source.Kind) -> Bool) -> [SourceChoice] {
        let pick = PlayerPick.saved, opened = OpenedFile.known()
        return sources.groups.flatMap { group in
            group.items.filter { fits($0.kind) && !tried.contains($0.id) }
                .map { SourceChoice(source: $0, facts: SourceFacts($0, on: screen, pick: pick, listedAs: advice?.name(of: $0), opened: opened[$0]), addon: group.addon, advice: advice?.rank(of: $0)) }
        }
    }

    private static func ordered(_ choices: [SourceChoice], by taste: SourceTaste, last: String?, on screen: Screen) -> [SourceChoice] {
        let losses = PictureLoss(choices.map(\.facts))
        let places = choices.enumerated().map { (at: $0.offset, rank: rank($0.element, by: taste, losses, on: screen) + [$0.offset]) }
        var ranked = places.sorted { $0.rank.lexicographicallyPrecedes($1.rank) }.map { choices[$0.at] }

        func lead(_ at: Int?) {
            if let at, at > 0 { ranked.insert(ranked.remove(at: at), at: 0) }
        }
        if let first = ranked.first, first.facts.isHeavy, !isEasy(first) {
            let excess = taste.limit.excess(first.facts)
            lead(ranked.firstIndex { isEasy($0) && !($0.facts.isTorrent && $0.facts.seeders == 0) && taste.limit.excess($0.facts) <= excess })
        }
        if taste.keepsLast, let last = ranked.firstIndex(where: { $0.id == last }),
           isEasy(ranked[last]) || !ranked.contains(where: isEasy),
           taste.limit.excess(ranked[last].facts) <= taste.limit.excess(ranked[0].facts) { lead(last) }
        return ranked
    }

    /// Nothing better is to be expected, so there is no need to wait for the other add-ons.
    static func isSettled(_ sources: Sources, with best: SourceChoice, taste: SourceTaste) -> Bool {
        if hasAnswered(sources) { return true }
        if taste.keepsLast, sources.lastWaits { return false }
        let facts = best.facts
        guard isEasy(best), taste.limit.excess(facts) == 0 else { return false }
        if taste.keepsLast, best.id == sources.last { return true }
        if taste.aim == .quality, best.advice == .best, best.source.kind == .link { return true }
        // Another add-on can always have a larger file.
        guard taste.aim == .compatibility, !taste.isKept else { return false }
        return best.source.kind == .link && facts.quality == taste.limit.quality && !facts.isUpscaled && !facts.isRecording && !facts.is3D && !isLarge(facts)
    }

    static func hasAnswered(_ sources: Sources) -> Bool { !sources.groups.contains(where: isAsking) }

    /// The add-ons that haven't answered yet.
    static func stillAsking(_ sources: Sources) -> [String] {
        var names: [String] = []
        for group in sources.groups where isAsking(group) && !group.addon.isEmpty {
            if !names.contains(group.addon) { names.append(group.addon) }
        }
        return names
    }

    private static func isAsking(_ group: Sources.Group) -> Bool { group.state == .waiting || group.state == .loading }

    /// Plays at once, and mostly with a hardware decoder. The best copies of older anime are H.264 with 10 bits, which no
    /// hardware here takes. Up to 1080p the processor keeps up with it.
    static func isEasy(_ choice: SourceChoice) -> Bool {
        let facts = choice.facts, isWorthIt = choice.advice != nil && facts.codec == .h264 && facts.quality <= .p1080
        return !facts.isNotReady && (!facts.isHeavy || isWorthIt)
    }

    /// Every connection that is good enough for films keeps up with less.
    private static func isLarge(_ facts: SourceFacts) -> Bool { facts.size.map { $0 > 25 << 30 } ?? false }

    /// Compared from left to right. Less is better.
    private static func rank(_ choice: SourceChoice, by taste: SourceTaste, _ losses: PictureLoss, on screen: Screen) -> [Int] {
        let facts = choice.facts
        let quality = -detail(facts).rawValue, isStretched = facts.isUpscaled || facts.quality == .p8K ? 1 : 0
        let isHeavy = facts.isHeavy ? 1 : 0, isDull = screen.hdr && facts.picture == .plain ? 1 : 0
        let fit = fit(facts, after: taste.tooLarge)
        let start = [facts.isNotReady ? 1 : 0, facts.isRecording || facts.is3D || facts.isImage ? 1 : 0, scarcity(facts), taste.limit.excess(facts),
                     fit.isHopeless ? 1 : 0]
        switch taste.aim {
        case .quality:
            let isTorrent = facts.isTorrent ? 1 : 0, isPlainer = screen.dolbyVision && facts.picture == .dolbyVision ? 0 : 1
            let loss = losses.of(facts), sound = soundLoss(facts)
            // The pictures of all untouched copies are the same, and what makes one larger is mostly more languages.
            let poorer = facts.making?.isUntouched == true ? sound : 0
            // People compared all of an anime's copies. That tells more than how one was made.
            let advice = choice.advice?.rawValue ?? 9
            return start + [advice, quality, fit.excess, isStretched, isHeavy, isDull, loss, isTorrent, poorer, -weight(facts, on: screen), isPlainer,
                            sound, facts.sound?.height == nil ? 1 : 0, -(facts.sound?.speakers ?? 0), reach(facts)]
        case .compatibility:
            let isSmall = facts.quality < .p1080 ? 1 : 0, size = facts.size ?? 0
            // On the device a large file stops as little as a light one, so there 4K goes first for as long as there is room.
            let overflow = !isLarge(facts) || taste.isKept && size <= taste.room ? 0 : Int(size >> 30), excess = size > taste.light ? Int(size >> 30) : 0
            return start + [isHeavy, isStretched, isSmall, overflow, reach(facts), quality, excess, fit.excess, isDull, losses.of(facts),
                            taste.isKept ? -weight(facts, on: screen) : 0]
        }
    }

    /// Whether a file can arrive in time where one of the size `large` didn't. How fast the connection is isn't known, only that it
    /// was too slow for that one, so what is as large has no hope, and what isn't clearly smaller comes after the others.
    private static func fit(_ facts: SourceFacts, after large: Int64?) -> (isHopeless: Bool, excess: Int) {
        guard let large, large > 0 else { return (false, 0) }
        guard let size = facts.size, size > 0 else { return (false, Int.max) }
        return (size > large / 10 * 9, max(0, Int((size - large / 10 * 6) >> 20)))
    }

    /// How much there is of picture and sound, in megabytes. All sources of a title are about as long, so among those made alike
    /// the size says how good the copy is. Dolby Vision and better sound make up for a somewhat smaller file.
    private static func weight(_ facts: SourceFacts, on screen: Screen) -> Int {
        var size = Double((facts.size ?? 0) >> 20)
        if screen.dolbyVision, facts.picture == .dolbyVision { size *= 1.15 }
        if facts.sound?.height != nil { size *= 1.05 }
        return Int(size * (1 + 0.025 * Double(max(0, 10 - soundLoss(facts)))))
    }

    /// How much there is to see. An upscale counts for the size below its own, and comes after what really has that size.
    private static func detail(_ facts: SourceFacts) -> SourceFacts.Quality {
        // No screen of these devices shows more than 4K, so a larger picture only takes longer to arrive.
        let shown = min(facts.quality, .p4K)
        guard facts.isUpscaled else { return shown }
        return switch shown {
        case .p4K, .p1440, .p8K: .p1080
        case .p1080: .p720
        case .p720, .sd: .sd
        case .unknown: .unknown
        }
    }

    /// 0 for sound without loss, and more the more was lost.
    private static func soundLoss(_ facts: SourceFacts) -> Int {
        // Nearly every disc has a track without loss. Elsewhere sound that isn't mentioned is nothing to boast of.
        facts.sound?.codec?.loss ?? (facts.making?.isUntouched == true ? 0 : SoundFormat.Codec.aac.loss)
    }

    /// A torrent that few people share takes minutes to start and stops on the way, however good its picture is. The larger
    /// it is, the more of them it needs.
    private static func scarcity(_ facts: SourceFacts) -> Int {
        guard facts.isTorrent, let seeders = facts.seeders else { return 0 }
        guard seeders > 0 else { return 2 }
        return seeders < max(5, Int((facts.size ?? 0) >> 30)) ? 1 : 0
    }

    /// How surely it arrives: a link, then a torrent by how many share it.
    private static func reach(_ facts: SourceFacts) -> Int {
        guard facts.isTorrent else { return 0 }
        guard let seeders = facts.seeders else { return 2 }
        return seeders >= 10 ? 1 : seeders >= 3 ? 2 : 3
    }
}

/// How much was lost of each copy's picture, compared with the others of the same title.
///
/// An untouched copy comes first, then one made from the disc, from a streaming service's own file, from what such a service
/// shows, from television, and from another copy. What says nothing of this, or can't be true, goes by its size.
private struct PictureLoss {
    /// In twos, so that there is a place behind each.
    private static func place(_ making: SourceFacts.Making) -> Int {
        switch making {
        case .disc, .remux: 0
        case .encode, .dvd: 2
        case .web: 4
        case .webRip: 6
        case .tv: 8
        case .copyOfCopy: 10
        }
    }

    /// The largest file of each place, for each size of picture.
    private var largest: [SourceFacts.Quality: [Int: Double]] = [:]
    /// Where any copy says how it was made.
    private var told: Set<SourceFacts.Quality> = []

    init(_ all: [SourceFacts]) {
        // An upscale is large without having more in it, so the others aren't measured by it.
        for facts in all where !facts.isUpscaled {
            guard let making = facts.making else { continue }
            told.insert(facts.quality)
            guard let size = Self.size(facts) else { continue }
            let place = Self.place(making)
            largest[facts.quality, default: [:]][place] = max(largest[facts.quality]?[place] ?? 0, size)
        }
    }

    /// Less is better.
    func of(_ facts: SourceFacts) -> Int {
        let size = Self.size(facts), others = largest[facts.quality] ?? [:]
        if let making = facts.making {
            let place = Self.place(making), web = Self.place(.web)
            // Less than half of what the streaming service sends was squeezed harder than that, whatever it was made from.
            if place < web, let size, let download = others[web], size * 2 < download { return web + 1 }
            return place
        }
        guard told.contains(facts.quality) else { return 0 }
        // Behind all that are larger.
        guard let size else { return Self.place(.webRip) + 1 }
        return others.filter { $0.value > size }.keys.max().map { $0 + 1 } ?? 0
    }

    /// What it would take in H.264, which needs about half as much again as the newer codecs for the same picture.
    private static func size(_ facts: SourceFacts) -> Double? {
        facts.size.map { Double($0) * ([.hevc, .av1].contains(facts.likelyCodec) ? 1.5 : 1) }
    }
}

extension SourceList {
    /// Use the entire ranked list, even when the sheet shows just one resolution.
    /// Keep PPlay's order within each preference. Only the winning pair gets opened.
    var framePair: (ordinary: SourceChoice, hdr: SourceChoice)? {
        framePair(excludingIDs: [], excludingFiles: [], excludingPairs: [])
    }

    static func framePairKey(_ a: SourceChoice, _ b: SourceChoice) -> String {
        a.id < b.id ? "\(a.id)|\(b.id)" : "\(b.id)|\(a.id)"
    }

    /// Picks the best SDR + HDR10 pair while skipping previously failed source IDs, underlying files, or incompatible pairs.
    func framePair(excludingIDs: Set<String>, excludingFiles: Set<String> = [],
                   excludingPairs: Set<String> = []) -> (ordinary: SourceChoice, hdr: SourceChoice)? {
        func eligible(_ choice: SourceChoice) -> Bool {
            guard !excludingIDs.contains(choice.id) else { return false }
            let facts = choice.facts
            guard choice.source.kind == .link || choice.source.kind == .torrent, !choice.isStray,
                  !facts.isNotReady, !facts.isRecording, !facts.is3D, !facts.isImage, !facts.isUpscaled,
                  !(facts.isTorrent && facts.seeders == 0) else { return false }
            if !excludingFiles.isEmpty, excludingFiles.contains(OpenedFile.key(of: choice.source)) {
                return false
            }
            return true
        }

        // Frames are downsampled to 128x64: a clean 4-24 GB HDR10 encode or 1.5-14 GB SDR encode yields the
        // same brightness/colour as a 75 GB Remux while streaming 3-4x faster over HTTP range requests.
        func hdrSizeTier(_ facts: SourceFacts) -> Int {
            guard let bytes = facts.size, bytes > 0 else { return 0 }
            let gib = Double(bytes) / Double(1 << 30)
            if gib >= 3.0 && gib <= 24.0 { return 0 }
            if (gib >= 1.5 && gib < 3.0) || (gib > 24.0 && gib <= 42.0) { return 1 }
            return 2
        }

        func ordinarySizeTier(_ facts: SourceFacts) -> Int {
            guard let bytes = facts.size, bytes > 0 else { return 0 }
            let gib = Double(bytes) / Double(1 << 30)
            if gib >= 1.5 && gib <= 14.0 { return 0 }
            if (gib >= 0.8 && gib < 1.5) || (gib > 14.0 && gib <= 22.0) { return 1 }
            return 2
        }

        func hdrScore(_ choice: SourceChoice) -> (Int, Int, Int)? {
            let priority: Int? = switch choice.facts.frameRange {
            case .hdr10: 0
            case .likelyHDR10: 1
            default: nil
            }
            return priority.map { (choice.facts.isTorrent ? 1 : 0, $0, hdrSizeTier(choice.facts)) }
        }

        func ordinaryScore(_ choice: SourceChoice) -> (Int, Int, Int)? {
            let priority: Int? = switch choice.facts.frameRange {
            case .ordinary: 0
            // Untagged UHD releases sometimes turn out to be HDR. Prefer a regular Blu-ray.
            case .likelyOrdinary: choice.facts.quality == .p1080 ? 1 : 2
            default: nil
            }
            return priority.map { (choice.facts.isTorrent ? 1 : 0, $0, ordinarySizeTier(choice.facts)) }
        }

        var hdrCandidates: [(choice: SourceChoice, score: (Int, Int, Int), index: Int)] = []
        var ordCandidates: [(choice: SourceChoice, score: (Int, Int, Int), index: Int)] = []
        for (idx, choice) in all.enumerated() where eligible(choice) {
            if let score = hdrScore(choice) { hdrCandidates.append((choice, score, idx)) }
            if let score = ordinaryScore(choice) { ordCandidates.append((choice, score, idx)) }
        }
        guard !hdrCandidates.isEmpty, !ordCandidates.isEmpty else { return nil }

        hdrCandidates.sort { lhs, rhs in
            if lhs.score != rhs.score { return lhs.score < rhs.score }
            return lhs.index < rhs.index
        }
        ordCandidates.sort { lhs, rhs in
            if lhs.score != rhs.score { return lhs.score < rhs.score }
            return lhs.index < rhs.index
        }

        for hdr in hdrCandidates {
            let hdrFile = OpenedFile.key(of: hdr.choice.source)
            for ord in ordCandidates where ord.choice.id != hdr.choice.id {
                if OpenedFile.key(of: ord.choice.source) == hdrFile { continue }
                if !excludingPairs.isEmpty, excludingPairs.contains(Self.framePairKey(ord.choice, hdr.choice)) { continue }
                return (ord.choice, hdr.choice)
            }
        }
        return nil
    }
}
