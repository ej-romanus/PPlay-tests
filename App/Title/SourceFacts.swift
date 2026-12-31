import Foundation

/// What an add-on's words say about a source. Add-ons only have free text for this, so everything here is a reading of it.
struct SourceFacts: Equatable {
    enum Quality: Int, Comparable {
        case unknown, sd, p720, p1080, p1440, p4K, p8K

        static func < (a: Quality, b: Quality) -> Bool { a.rawValue < b.rawValue }

        var name: String {
            switch self {
            case .unknown: "Other"
            case .sd: "480p"
            case .p720: "720p"
            case .p1080: "1080p"
            case .p1440: "1440p"
            case .p4K: "4K"
            case .p8K: "8K"
            }
        }
    }

    enum Picture: Int {
        case plain, hdr, hdr10, hdr10Plus, dolbyVision

        var name: String? {
            switch self {
            case .plain: nil
            case .hdr: "HDR"
            case .hdr10: "HDR10"
            case .hdr10Plus: "HDR10+"
            case .dolbyVision: "Dolby Vision"
            }
        }
    }

    /// How the copy was made, from untouched to squeezed twice.
    enum Making: Int {
        case disc, remux, encode, dvd, web, webRip, tv, copyOfCopy

        var name: String {
            switch self {
            case .disc: "Full disc"
            case .remux: "Remux"
            case .encode: "Blu-ray"
            case .dvd: "DVD"
            case .web: "WEB-DL"
            case .webRip: "WEBRip"
            case .tv: "TV"
            case .copyOfCopy: "Re-encode"
            }
        }

        /// What was done to the picture, as in "1080p H.264 Blu-ray encode".
        var compression: String {
            switch self {
            case .disc, .remux: tr("lossless")
            case .encode, .dvd: tr("\(name) encode")
            case .tv: tr("TV recording")
            case .copyOfCopy: tr("re-encode")
            case .web, .webRip: name
            }
        }

        /// The picture is the one on the disc, bit for bit.
        var isUntouched: Bool { self == .disc || self == .remux }
    }

    var quality: Quality
    /// For the screen. Unlike `quality.name` it knows which kind of SD it is, such as "576p".
    var qualityName: String
    var picture: Picture
    /// The display badge merges HLG with HDR and hides a second HDR tag behind Dolby Vision.
    /// The frame collector needs to distinguish these before it opens a copy.
    enum FrameRange { case ordinary, likelyOrdinary, hdr10, likelyHDR10, unsupported }
    var frameRange: FrameRange
    /// Made larger by software, so it has no more detail than what it was made from.
    var isUpscaled: Bool
    /// `nil` when it isn't said.
    var making: Making?
    /// Nothing says so, but whoever made it hardly does anything else.
    var isLikelyMaking: Bool
    /// What sets its picture apart, the most telling first. None only when all that is known is its sound.
    var tags: [String]
    /// "4K Dolby Vision" or "1080p HEVC".
    var summary: String
    /// The same with how it was compressed, "4K Dolby Vision WEB-DL".
    var described: String
    var codec: Film.Codec?
    var bits: Int?
    var size: Int64?
    var seeders: Int?
    var isTorrent: Bool
    /// The best there is in it. `nil` when nothing is said.
    var sound: SoundFormat?
    /// Filmed in a cinema, or a copy for reviewers.
    var isRecording: Bool
    var is3D: Bool
    /// A whole disc in one file, with its menus. The players want a film.
    var isImage: Bool
    /// The service behind the link still has to fetch the film. Until then the link plays a notice.
    var isNotReady: Bool
    /// Nearly all HDR and 4K is HEVC, and nearly everything else H.264.
    var likelyCodec: Film.Codec
    /// This device has no hardware decoder for it. False when the text doesn't say.
    var isHeavy: Bool
    var usesApplePlayer: Bool
}

extension SourceFacts {
    /// The tags and the sound, as the list shows them.
    var badges: [FormatBadge] { tags.map { FormatBadge($0) } + (sound.map { [FormatBadge($0)] } ?? []) }

    /// - Parameters:
    ///   - listedAs: what a list of releases calls the same file. It says what the source itself leaves out.
    ///   - opened: what was in the file when it played before.
    init(_ source: Source, on screen: Screen, pick: PlayerPick = .saved, listedAs: String? = nil, opened: OpenedFile? = nil) {
        let file = SourceText(source.file, as: .file), name = SourceText(source.name, as: .name)
        let description = SourceText(source.description, as: .description)
        let listed = SourceText(listedAs, as: .file)
        let texts = [file, name, description, listed]

        // The number in an add-on's own label often stops at 4K, so what the file says of itself counts first.
        let is8K = file.is8K || file.size == nil && (name.is8K || description.is8K)
        let found = is8K ? (.p8K, "8K") : file.size ?? name.size ?? name.looseSize ?? description.size ?? file.looseSize ?? description.looseSize
        let guess = listed.size ?? listed.looseSize ?? texts.lazy.compactMap(\.guessedSize).first
        let real = opened.flatMap { SourceText.frame($0.width, $0.height) } ?? found ?? guess
        quality = real?.quality ?? .unknown
        qualityName = real?.name ?? quality.name

        isUpscaled = texts.contains(where: \.isUpscaled)

        let isFlat = texts.contains(where: \.isFlat)
        let promised = isFlat ? .plain : texts.map(\.picture).max { $0.rawValue < $1.rawValue } ?? .plain
        picture = opened?.picture.map { $0 == .plain ? .plain : $0.rawValue > promised.rawValue ? $0 : promised } ?? promised
        if opened?.range.hasPrefix("HLG") == true || opened?.range.hasPrefix("Dolby Vision 5") == true {
            frameRange = .unsupported
        } else if picture == .plain {
            frameRange = isFlat || opened?.picture == .plain ? .ordinary : .likelyOrdinary
        } else if opened?.picture == .hdr10 || opened?.picture == .hdr10Plus {
            frameRange = .hdr10
        } else if texts.contains(where: \.isHLG) {
            frameRange = .unsupported
        } else if texts.contains(where: \.hasHDR10) {
            frameRange = .hdr10
        } else if picture == .hdr || texts.contains(where: \.hasHDR) {
            frameRange = .likelyHDR10
        } else {
            frameRange = .unsupported
        }
        let video = [file, description, name, listed].lazy.compactMap(\.video).first ?? opened?.video
        self.codec = video?.codec
        bits = [file, description, name, listed].lazy.compactMap(\.bits).first
        size = source.size.flatMap { $0 > 0 ? $0 : nil } ?? [description, name, file].lazy.compactMap(\.bytes).first
        seeders = [description, name].lazy.compactMap(\.seeders).first
        isTorrent = source.kind == .torrent
        isRecording = texts.contains(where: \.isRecording)
        is3D = texts.contains(where: \.is3D)
        isNotReady = source.kind == .link && (name.isNotReady || description.isNotReady)

        let makings = [file, description, name, listed].compactMap(\.making)
        // "BluRay" is also said of a remux, so any text that knows better wins from it.
        let said = makings.first == .encode ? makings.first(where: \.isUntouched) ?? .encode : makings.first
        let likely = said == nil ? Self.likelyMaking(source) : nil
        making = said ?? likely
        isLikelyMaking = likely != nil

        let height: SoundFormat.Height? = texts.contains(where: \.hasAtmos) ? .atmos : texts.contains(where: \.hasDTSX) ? .dtsX : nil
        var codec = texts.compactMap(\.sound).min { $0.rawValue < $1.rawValue }
        // Discs keep Atmos in TrueHD, and streaming services in Dolby Digital Plus.
        if codec == nil, height == .atmos {
            if making?.isUntouched == true { codec = .trueHD } else if making == .web || making == .webRip { codec = .dolbyDigitalPlus }
        }
        var heard = SoundFormat(codec: codec, height: height, speakers: texts.map(\.speakers).max() ?? 0)
        // Players don't always notice Atmos and DTS:X.
        if let real = opened?.sound { heard = SoundFormat(codec: real.codec ?? codec, height: real.height ?? height, speakers: real.speakers) }
        sound = heard == SoundFormat() ? nil : heard
        let isLikely = likely != nil, isSmall = quality == .sd
        let made = making.map { isLikely ? tr("Likely \($0.compression)") : $0 == .remux && isSmall ? "DVD remux" : $0.name }
        tags = [made, isUpscaled ? tr("Upscaled") : nil, picture.name, picture == .plain ? video?.name : nil].compactMap { $0 }
        let telling = picture.name ?? video?.name
        if tags.isEmpty, sound == nil { tags = [Self.plainName(source)] }
        summary = quality == .unknown ? telling ?? tags.first ?? Self.plainName(source) : [qualityName, isUpscaled ? tr("upscale") : nil, telling].compactMap { $0 }.joined(separator: " ")
        let compression = making.map { isLikely ? tr("likely \($0.compression)") : $0.compression }
        // With nothing else to say, the first tag is it already.
        let rest = quality == .unknown && telling == nil && making != nil ? isUpscaled ? tr("upscale") : nil : summary
        let words = [rest, compression].compactMap { $0 }.joined(separator: " ")
        described = words.prefix(1).uppercased() + words.dropFirst()

        let plays = source.kind == .link || source.kind == .torrent
        isHeavy = plays && Self.isHeavy(video?.codec, name: video?.name, bits: bits, on: screen)
        let ending = (source.file.map { ($0 as NSString).pathExtension.lowercased() }) ?? ""
        isImage = ending == "iso" || ending == "img"
        let usual = video?.codec ?? (picture != .plain || quality >= .p4K ? .hevc : .h264)
        likelyCodec = usual
        let isStoredAgain = usual == .h264 && (bits ?? 8) > 8 && !screen.decodesDeepH264
        let film = Film(codec: usual, bits: bits ?? (picture == .plain ? 8 : 10),
                        dolbyProfile: picture == .dolbyVision ? 8 : 0, light: picture == .plain ? .sdr : .pq, atmos: height != nil,
                        isRedrawn: Self.redrawn.contains(ending) || usual == .other || isStoredAgain)
        usesApplePlayer = plays && PlayerChooser.usesApple(film, on: screen, pick: pick)
    }

    /// Coalgirls works from discs, and SubsPlease passes on what Crunchyroll streams. Only groups that never do anything else.
    private static func likelyMaking(_ source: Source) -> Making? {
        for text in [source.file, source.description, source.name].compactMap({ $0?.prefix(2000).lowercased() }) {
            for line in text.split(whereSeparator: \.isNewline).map(String.init) {
                if let group = groups.first(where: { ReleaseAdvice.isBy($0.name, line) || $0.name.count > 6 && line.hasPrefix($0.name + " ") }) { return group.making }
            }
        }
        return nil
    }

    private static let groups: [(name: String, making: Making)] = [
        ("coalgirls", .encode), ("thora", .encode), ("vcb-studio", .encode), ("beatrice-raws", .encode), ("moozzi2", .encode),
        ("subsplease", .web), ("horriblesubs", .web), ("erai-raws", .web),
    ]

    /// The video in these is nearly always one that Apple has no decoder for. It is stored again for who asked for Apple's player.
    private static let redrawn: Set = ["avi", "wmv", "mpg", "mpeg", "webm"]

    private static func isHeavy(_ codec: Film.Codec?, name: String?, bits: Int?, on screen: Screen) -> Bool {
        switch codec {
        case .av1: !screen.decodesAV1 || (bits ?? 8) > 10
        case .h264: (bits ?? 8) > 8 && !screen.decodesDeepH264
        case .hevc: (bits ?? 8) > 10
        case .other: name == "VP9" || name == "VVC"
        case nil: false
        }
    }

    /// The file's name in plain words, or else what the add-on calls the source.
    private static func plainName(_ source: Source) -> String {
        let file = source.file.map { file in
            let ending = (file as NSString).pathExtension
            let name = SourceText.endings.contains(ending.lowercased()) ? (file as NSString).deletingPathExtension : file
            return name.split { "._".contains($0) || $0.isWhitespace }.joined(separator: " ")
        }
        let lines = [file, source.name, source.description].compactMap { text in
            text?.split(whereSeparator: \.isNewline).lazy.map { $0.trimmingCharacters(in: .whitespaces) }.first { !$0.isEmpty }
        }
        return lines.first.map { shortened($0) } ?? tr("No details")
    }

    private static func shortened(_ text: String, to most: Int = 48) -> String {
        guard text.count > most else { return text }
        let start = text.prefix(most)
        let end = start.lastIndex(of: " ").map { start[..<$0] } ?? start
        return end.trimmingCharacters(in: .whitespaces) + "…"
    }
}
