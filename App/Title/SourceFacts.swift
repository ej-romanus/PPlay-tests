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
            case .disc, .remux: "lossless"
            case .encode, .dvd: "\(name) encode"
            case .tv: "TV recording"
            case .copyOfCopy: "re-encode"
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
        let made = making.map { isLikely ? "Likely \($0.compression)" : $0 == .remux && isSmall ? "DVD remux" : $0.name }
        tags = [made, isUpscaled ? "Upscaled" : nil, picture.name, picture == .plain ? video?.name : nil].compactMap { $0 }
        let telling = picture.name ?? video?.name
        if tags.isEmpty, sound == nil { tags = [Self.plainName(source)] }
        summary = quality == .unknown ? telling ?? tags.first ?? Self.plainName(source) : [qualityName, isUpscaled ? "upscale" : nil, telling].compactMap { $0 }.joined(separator: " ")
        let compression = making.map { isLikely ? "likely \($0.compression)" : $0.compression }
        // With nothing else to say, the first tag is it already.
        let rest = quality == .unknown && telling == nil && making != nil ? isUpscaled ? "upscale" : nil : summary
        let words = [rest, compression].compactMap { $0 }.joined(separator: " ")
        described = words.prefix(1).uppercased() + words.dropFirst()

        let plays = source.kind == .link || source.kind == .torrent
        isHeavy = plays && Self.isHeavy(video?.codec, name: video?.name, bits: bits, on: screen)
        let ending = (source.file.map { ($0 as NSString).pathExtension.lowercased() }) ?? ""
        isImage = ending == "iso" || ending == "img"
        let usual = video?.codec ?? (picture != .plain || quality >= .p4K ? .hevc : .h264)
        likelyCodec = usual
        let isDeepH264 = usual == .h264 && (bits ?? 8) > 8
        let film = Film(codec: usual, bits: bits ?? (picture == .plain ? 8 : 10),
                        dolbyProfile: picture == .dolbyVision ? 8 : 0, light: picture == .plain ? .sdr : .pq, atmos: height != nil,
                        isRedrawn: Self.redrawn.contains(ending) || usual == .other || isDeepH264)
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
        case .h264: (bits ?? 8) > 8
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
        return lines.first.map { shortened($0) } ?? "No details"
    }

    private static func shortened(_ text: String, to most: Int = 48) -> String {
        guard text.count > most else { return text }
        let start = text.prefix(most)
        let end = start.lastIndex(of: " ").map { start[..<$0] } ?? start
        return end.trimmingCharacters(in: .whitespaces) + "…"
    }
}

/// One of a source's texts, read once from start to end, by whole words only.
private struct SourceText {
    enum Field { case file, name, description }
    typealias Size = (quality: SourceFacts.Quality, name: String)

    /// Written as a number of lines, such as "2160p" or "3840x1600".
    private(set) var size: Size?
    /// Written as "4K" or "FHD". "4K" is also said of a 1080p copy of a restored film, so a number wins from it.
    private(set) var looseSize: Size?
    /// Little to go on, such as "HD", or "4K" in what could be the film's title.
    private(set) var guessedSize: Size?
    /// Written as "8K", and not of what it was made from.
    private var says8K = false
    private(set) var isUpscaled = false
    private(set) var picture = SourceFacts.Picture.plain
    private(set) var isFlat = false
    private(set) var hasAtmos = false
    private(set) var hasDTSX = false
    private(set) var making: SourceFacts.Making?
    /// The best one it names.
    private(set) var sound: SoundFormat.Codec?
    private(set) var video: (codec: Film.Codec, name: String?)?
    private(set) var bits: Int?
    /// 2, 6 or 8. 0 when it isn't said.
    private(set) var speakers = 0
    private(set) var bytes: Int64?
    private(set) var seeders: Int?
    private(set) var isRecording = false
    private(set) var is3D = false
    private(set) var isNotReady = false

    /// "8K 2160p" is a 4K copy of an 8K restoration, but "2160p 8K upscale" is what it says.
    var is8K: Bool { size?.quality == .p8K || says8K && (size == nil || isUpscaled) }

    static let endings: Set = ["mkv", "mp4", "m4v", "mov", "avi", "wmv", "flv", "webm", "mpg", "mpeg", "ts", "m2ts", "m3u8"]

    init(_ text: String?, as field: Field) {
        guard let text else { return }
        // Some add-ons send a whole page. What matters comes first.
        for line in SourceLine.lines(of: text, atMost: 3000) { read(line, field) }
        // "1080p upscaled to 4K".
        if isUpscaled, let looseSize, let size, size.quality < looseSize.quality { self.size = looseSize }
    }

    private mutating func read(_ line: SourceLine, _ field: Field) {
        let words = line.words
        let isFile = field == .file || line.looksLikeAFile
        let start = Self.start(of: line, isFile: isFile)
        if field == .name, line.hasWaitingIcon { isNotReady = true }

        for (at, word) in words.enumerated() {
            let next = at + 1 < words.count ? words[at + 1] : nil, last = at > 0 ? words[at - 1] : nil
            let isPastTitle = at >= start
            if word.hasDigits {
                if size == nil, isPastTitle || word.text.hasSuffix("p") { size = Self.lines(word.text, after: last?.text) }
                if bytes == nil { bytes = Self.bytes(words, at) }
                speakers = max(speakers, Self.speakers(words, at, isPastTitle: isPastTitle))
            } else if bytes == nil, Self.units[word.text] != nil { bytes = Self.bytes(words, at) }
            if seeders == nil, !isFile { seeders = Self.seeders(words, at) }
            if let found = Self.making(words, at, isPastTitle: isPastTitle), making == nil || found.isUntouched && making?.isUntouched == false {
                making = found
            }
            if let found = Self.sound(words, at, isPastTitle: isPastTitle), found.rawValue < sound?.rawValue ?? .max { sound = found }
            // "DTS-X" and "DTS:X", but "DTS x 265" has another x.
            if word.text == "dtsx" || word.text == "x" && last?.text == "dts" && !["264", "265", "266"].contains(next?.text) { hasDTSX = true }

            switch Self.meanings[word.text] ?? (word.text.hasSuffix("+") ? Self.meanings[String(word.text.dropLast())] : nil) {
            case .hdr:
                let isTen = next?.text == "10" && !["bit", "bits"].contains(at + 2 < words.count ? words[at + 2].text : "")
                let isPlus = next?.text == "10+" || (isTen && at + 2 < words.count && words[at + 2].text == "plus")
                add(isPlus ? .hdr10Plus : isTen ? .hdr10 : .hdr)
            case .hdr10: add(next?.text == "plus" ? .hdr10Plus : .hdr10)
            case .picture(let found): add(found)
            case .dv: if isPastTitle { add(.dolbyVision) }
            case .dolby: if next?.text == "vision" { add(.dolbyVision) }
            case .flat: isFlat = true
            case .atmos: hasAtmos = true
            case .video(let codec, let name, let depth):
                if video == nil { video = (codec, name) }
                if bits == nil { bits = depth }
            case .letterBeforeCodec:
                if video == nil, next?.text == "264" { video = (.h264, "H.264") }
                if video == nil, next?.text == "265" { video = (.hevc, "HEVC") }
                if video == nil, next?.text == "266" { video = (.other, "VVC") }
                if next?.text == "sbs" { is3D = true }
            case .bits(let depth): bits = bits ?? depth
            case .bit: bits = bits ?? last.flatMap { ["8", "10", "12"].contains($0.text) ? Int($0.text) : nil }
            case .stereo: if isPastTitle { speakers = max(speakers, 2) }
            case .surround(let count): speakers = max(speakers, count)
            case .recording: isRecording = true
            case .recordingAfterTitle:
                let isEnding = word.text == "ts" && next == nil && word.gap == .dot
                if isPastTitle, !isEnding { isRecording = true }
            case .threeD: if isPastTitle { is3D = true }
            case .loose(let quality):
                // "8K scan" and "upscaled from 4K" tell of what it was made from.
                if last?.text == "from" || quality == .p8K && next.map({ Self.origins.contains($0.text) }) ?? false { break }
                if quality == .p8K { says8K = says8K || isPastTitle }
                else if isPastTitle { looseSize = looseSize ?? (quality, quality.name) }
                else { guessedSize = guessedSize ?? (quality, quality.name) }
            case .upscaled: if !["not", "no", "non", "without"].contains(last?.text) { isUpscaled = true }
            // "2024.2160p.AI.HEVC", but not a film with such a title.
            case .upscaledAfterTitle:
                if isPastTitle, words[..<at].contains(where: { $0.isYear || Self.copyWords.contains($0.text) || Self.lines($0.text, after: nil) != nil }) {
                    isUpscaled = true
                }
            case .enhanced: if last?.text == "ai" { isUpscaled = true }
            case .up: if let next, ["scaled", "scale", "scaling"].contains(next.text) { isUpscaled = true }
            case .hd:
                if last?.text == "ultra" { looseSize = looseSize ?? (.p4K, "4K") }
                else if last?.text == "full" { looseSize = looseSize ?? (.p1080, "1080p") }
                else if field == .name, isPastTitle, last?.text != "dts" { guessedSize = guessedSize ?? (.p720, "720p") }
            case .sd: if isPastTitle { guessedSize = guessedSize ?? (.sd, SourceFacts.Quality.sd.name) }
            case .not: if !isFile, let next, ["cached", "ready"].contains(next.text) { isNotReady = true }
            case .notCached: if !isFile { isNotReady = true }
            // "[RD download]" is how the best-known add-on says that a service doesn't have the film yet.
            case .download: if field == .name, let last, Self.services.contains(last.text) { isNotReady = true }
            case nil: break
            }
        }
    }

    private mutating func add(_ found: SourceFacts.Picture) {
        if found.rawValue > picture.rawValue { picture = found }
    }

    // MARK: Where the film's own title ends

    /// Words that are also ordinary ones count from here. A title ends at its year or episode. After an episode comes its own
    /// title, so there they count from the first word about the copy.
    private static func start(of line: SourceLine, isFile: Bool) -> Int {
        let words = line.words
        let resolution = words.firstIndex { $0.hasDigits && $0.text.hasSuffix("p") && lines($0.text, after: nil) != nil } ?? words.count
        let year = words[..<resolution].lastIndex { $0.isYear }
        guard let episode = words[..<resolution].firstIndex(where: \.isEpisode) else { return year.map { $0 + 1 } ?? (isFile ? 1 : 0) }
        let end = max(episode, year ?? 0) + 1
        guard isFile else { return end }
        return words[end...].firstIndex { copyWords.contains($0.text) || lines($0.text, after: nil) != nil } ?? words.count
    }

    private static let copyWords: Set = ["8k", "4k", "uhd", "web", "webdl", "webrip", "hdtv", "bluray", "blu", "bdrip", "brrip", "dvdrip", "dvd",
                                         "remux", "amzn", "nf", "dsnp", "atvp", "hmax", "hulu", "proper", "repack"]

    // MARK: Numbers

    private static func lines(_ text: String, after last: String?) -> Size? {
        if let cross = text.firstIndex(of: "x") {
            let start = ["bd", "dvd", "web"].first { text.hasPrefix($0) } ?? ""
            guard let width = Int(text[..<cross].dropFirst(start.count)), let height = Int(text[text.index(after: cross)...]) else { return nil }
            return frame(width, height)
        }
        if let height = Int(text) {
            guard let width = last.flatMap({ Int($0) }), [8192, 7680, 4096, 3840, 2560, 1920, 1280].contains(width) else { return nil }
            return frame(width, height)
        }
        var rest = text[...]
        for start in ["uhd", "fhd", "bd", "hd", "web"] where rest.hasPrefix(start) { rest = rest.dropFirst(start.count); break }
        let digits = rest.prefix { $0.isASCII && $0.isNumber }, after = rest.dropFirst(digits.count)
        // "1080p", "1080i" and "1080p60".
        guard after.first == "p" || after.first == "i", after.dropFirst().allSatisfy(\.isNumber) else { return nil }
        switch Int(digits) {
        case 4320: return (.p8K, "8K")
        case 2160: return (.p4K, "4K")
        case 1440: return (.p1440, "1440p")
        case 1080: return (.p1080, "1080p")
        case 720, 800: return (.p720, "720p")
        case let height? where small.contains(height): return (.sd, "\(height)p")
        default: return nil
        }
    }

    private static let small: Set = [576, 540, 480, 360, 240, 144]

    /// Wide films have fewer lines than their name says, so the width counts too.
    static func frame(_ width: Int, _ height: Int) -> Size? {
        guard (240...8192).contains(width), (130...4400).contains(height) else { return nil }
        let quality: SourceFacts.Quality = width >= 7000 || height >= 4000 ? .p8K : width >= 3000 || height >= 2000 ? .p4K
            : width >= 2300 || height >= 1300 ? .p1440
            : width >= 1700 || height >= 1000 ? .p1080 : width >= 1100 || height >= 700 ? .p720 : .sd
        return (quality, quality == .sd && small.contains(height) ? "\(height)p" : quality.name)
    }

    private static let units: [String: Double] = ["mb": 0x1p20, "mib": 0x1p20, "gb": 0x1p30, "gib": 0x1p30, "tb": 0x1p40, "tib": 0x1p40]

    /// "2.4 GB" and "2.4GB". `at` is the word with the unit.
    private static func bytes(_ words: [SourceLine.Word], _ at: Int) -> Int64? {
        let word = words[at].text
        var number: String, place = at
        let digits = String(word.prefix { $0.isASCII && $0.isNumber })
        guard let unit = units[String(word.dropFirst(digits.count))] else { return nil }
        if digits.isEmpty {
            guard at > 0, Int(words[at - 1].text) != nil else { return nil }
            place = at - 1
            number = words[place].text
        } else { number = digits }
        // A speed, not a size.
        if at + 1 < words.count, words[at + 1].text == "s", words[at + 1].gap == .slash { return nil }
        if place > 0, words[place - 1].text.allSatisfy(\.isNumber) {
            switch words[place].gap {
            case .comma where number.count == 3: number = words[place - 1].text + number
            case .dot, .comma: number = words[place - 1].text + "." + number
            default: break
            }
        }
        guard let value = Double(number), value > 0, value * unit < 1e15 else { return nil }
        return Int64(value * unit)
    }

    /// "5.1", "DDP5.1", "DD+ 5 1" and "6ch". A size or a rating can look the same.
    private static func speakers(_ words: [SourceLine.Word], _ at: Int, isPastTitle: Bool) -> Int {
        let word = words[at].text
        guard let count = ["7": 8, "5": 6, "2": 2][word.suffix(1)], at + 1 < words.count else { return 0 }
        let next = words[at + 1], codec = word.dropLast()
        guard next.text == (count == 2 ? "0" : "1") || next.text == (count == 2 ? "0ch" : "1ch") else { return 0 }
        if !codec.isEmpty { return sounds.contains(String(codec)) ? count : 0 }
        let last = at > 0 ? words[at - 1].text : ""
        if sounds.contains(last) { return count }
        let after = at + 2 < words.count ? words[at + 2] : nil
        let isSomethingElse = after.map { units[$0.text] != nil || ($0.text == "10" && $0.gap == .slash) } ?? false
        return isPastTitle && next.gap == .dot && !isSomethingElse && !["imdb", "rating"].contains(last) && words[at].icon != .star ? count : 0
    }

    private static let sounds: Set = ["dd", "dd+", "ddp", "ddpa", "ac3", "eac3", "aac", "dts", "truehd", "flac", "opus", "pcm", "lpcm", "ma",
                                      "hdma", "atmos", "x", "hd"]

    /// "TrueHD", "DTS-HD MA", "DD+5.1", "E-AC-3" and "Dolby Digital Plus".
    private static func sound(_ words: [SourceLine.Word], _ at: Int, isPastTitle: Bool) -> SoundFormat.Codec? {
        func word(_ place: Int) -> String { words.indices.contains(place) ? words[place].text : "" }
        /// Without the speakers that are often stuck to it.
        func codec(_ place: Int) -> String {
            var text = word(place)
            // "FLACx2" and "2flac" are two tracks.
            if text.count > 4, let last = text.last, "234".contains(last), text.dropLast().last == "x", text != "dtsx" { text = String(text.dropLast(2)) }
            if let first = text.first, "234".contains(first), codecs[String(text.dropFirst())] != nil { text = String(text.dropFirst()) }
            guard text.last?.isNumber == true, codecs[text] == nil else { return text }
            return String(text.reversed().drop(while: \.isNumber).reversed())
        }
        switch codec(at) {
        case "ac3" where word(at - 1) == "e", "eac" where word(at + 1) == "3": return .dolbyDigitalPlus
        case "ac" where word(at + 1) == "3": return word(at - 1) == "e" ? .dolbyDigitalPlus : .dolbyDigital
        case "dolby" where word(at + 1) == "digital": return word(at + 2) == "plus" ? .dolbyDigitalPlus : .dolbyDigital
        case "dolby" where word(at + 1) == "digital+": return .dolbyDigitalPlus
        case "ma" where ["hd", "dts"].contains(word(at - 1)): return .dtsHDMA
        case "dts", "dtshd":
            let isHD = codec(at) == "dtshd" || codec(at + 1) == "hd", next = word(codec(at + 1) == "hd" ? at + 2 : at + 1)
            if ["hra", "hr", "hi", "high"].contains(next) { return .dtsHDHRA }
            // Hardly any disc has another kind of DTS-HD.
            return isHD || next == "ma" ? .dtsHDMA : .dts
        case "dtsx": return .dtsHDMA
        case "x" where word(at - 1) == "dts" && !["264", "265", "266"].contains(word(at + 1)): return .dtsHDMA
        // Words that a title can hold too.
        case "opus" where !isPastTitle, "dd" where !isPastTitle: return nil
        case let text: return codecs[text]
        }
    }

    private static let codecs: [String: SoundFormat.Codec] = [
        "truehd": .trueHD, "hdma": .dtsHDMA, "dtshdma": .dtsHDMA, "dtsma": .dtsHDMA, "flac": .flac, "alac": .alac, "pcm": .pcm, "lpcm": .pcm,
        "ddp": .dolbyDigitalPlus, "dd+": .dolbyDigitalPlus, "ddpa": .dolbyDigitalPlus, "eac3": .dolbyDigitalPlus, "ac4": .dolbyAC4,
        "dd": .dolbyDigital, "ac3": .dolbyDigital, "aac": .aac, "heaac": .aac, "opus": .opus, "vorbis": .vorbis, "mp3": .mp3, "mp2": .mp2,
    ]

    /// "BluRay", "BD-Remux", "COMPLETE.UHD.BLURAY" and "WEB-DL".
    private static func making(_ words: [SourceLine.Word], _ at: Int, isPastTitle: Bool) -> SourceFacts.Making? {
        func word(_ place: Int) -> String { words.indices.contains(place) ? words[place].text : "" }
        switch word(at) {
        case "complete":
            let next = word(at + 1) == "uhd" ? word(at + 2) : word(at + 1)
            return next == "bluray" || next == "blu" ? .disc : nil
        case "blu": return word(at + 1) == "ray" ? .encode : nil
        case "bd": return isPastTitle ? .encode : nil
        case "dvd": return isPastTitle ? .dvd : nil
        case "web":
            guard isPastTitle, word(at - 1) != "the" else { return nil }
            return ["rip", "cap"].contains(word(at + 1)) ? .webRip : word(at + 1) == "dlrip" ? .copyOfCopy : .web
        case let text where text.hasPrefix("bd") && lines(text, after: nil) != nil: return .encode
        case let text: return makings[text]
        }
    }

    private static let makings: [String: SourceFacts.Making] = [
        "bdmv": .disc, "bdiso": .disc, "bd25": .disc, "bd50": .disc, "bd66": .disc, "bd100": .disc, "dvd5": .disc, "dvd9": .disc,
        "remux": .remux, "bdremux": .remux, "uhdremux": .remux, "dvdremux": .remux, "bluray": .encode, "bdrip": .encode, "bdmux": .encode,
        "dvdrip": .dvd, "dvdmux": .dvd, "webdl": .web, "webrip": .webRip, "webcap": .webRip, "vodrip": .webRip,
        "hdtv": .tv, "hdtvrip": .tv, "pdtv": .tv, "dtvrip": .tv, "tvrip": .tv, "satrip": .tv, "dvbrip": .tv, "dsr": .tv,
        "brrip": .copyOfCopy, "hdrip": .copyOfCopy, "webdlrip": .copyOfCopy,
    ]

    /// "👤 89", "Seeders: 89" and "89 seeders".
    private static func seeders(_ words: [SourceLine.Word], _ at: Int) -> Int? {
        let word = words[at]
        if word.icon == .people, var count = Int(word.text), count < 10_000_000 {
            if at + 1 < words.count, words[at + 1].gap == .comma, words[at + 1].text.count == 3, let rest = Int(words[at + 1].text) {
                count = count * 1000 + rest
            }
            return count
        }
        guard word.text == "seeders" || word.text == "seeds" else { return nil }
        if at + 1 < words.count, words[at + 1].gap == .colon { return Int(words[at + 1].text) }
        return at > 0 ? Int(words[at - 1].text) : nil
    }

    // MARK: Words

    private enum Meaning {
        case hdr, hdr10, picture(SourceFacts.Picture), dv, dolby, flat, atmos
        case video(Film.Codec, String?, bits: Int?), letterBeforeCodec, bits(Int), bit
        case stereo, surround(Int)
        case recording, recordingAfterTitle, threeD
        case loose(SourceFacts.Quality), hd, sd, upscaled, upscaledAfterTitle, enhanced, up
        case not, notCached, download
    }

    private static let meanings: [String: Meaning] = {
        var all: [String: Meaning] = [
            "hdr": .hdr, "hdr10": .hdr10, "hdr10+": .picture(.hdr10Plus), "hdr10plus": .picture(.hdr10Plus), "hdr10p": .picture(.hdr10Plus),
            "hlg": .picture(.hdr), "dovi": .picture(.dolbyVision), "dolbyvision": .picture(.dolbyVision), "dvhdr": .picture(.dolbyVision),
            "dvhdr10": .picture(.dolbyVision), "dvhe": .picture(.dolbyVision), "dvh1": .picture(.dolbyVision),
            "dv": .dv, "dolby": .dolby, "sdr": .flat, "atmos": .atmos, "ddpa": .atmos, "ddpa5": .atmos, "ddpa7": .atmos,
            "hi10p": .video(.h264, "H.264", bits: 10), "hi10": .video(.h264, "H.264", bits: 10),
            "hevc10": .video(.hevc, "HEVC", bits: 10), "ma10p": .video(.hevc, "HEVC", bits: 10), "main10": .video(.hevc, "HEVC", bits: 10), "av1": .video(.av1, "AV1", bits: nil), "vp9": .video(.other, "VP9", bits: nil),
            "av01": .video(.av1, "AV1", bits: nil), "vp09": .video(.other, "VP9", bits: nil),
            "xvid": .video(.other, "XviD", bits: nil), "divx": .video(.other, "DivX", bits: nil), "mpeg2": .video(.other, "MPEG-2", bits: nil),
            "vc1": .video(.other, "VC-1", bits: nil), "h": .letterBeforeCodec, "x": .letterBeforeCodec, "half": .letterBeforeCodec,
            "8bit": .bits(8), "10bit": .bits(10), "10bits": .bits(10), "yuv420p10": .bits(10), "12bit": .bits(12), "bit": .bit, "bits": .bit,
            "stereo": .stereo, "2ch": .stereo, "6ch": .surround(6), "8ch": .surround(8),
            "3d": .threeD, "bd3d": .threeD, "hsbs": .threeD,
            "8k": .loose(.p8K), "4k": .loose(.p4K), "uhd": .loose(.p4K), "2k": .loose(.p1440), "qhd": .loose(.p1440), "fhd": .loose(.p1080),
            "hd": .hd, "sd": .sd, "dvd": .sd, "dvdrip": .sd, "enhanced": .enhanced, "remaster": .enhanced, "remastered": .enhanced, "up": .up, "ai": .upscaledAfterTitle, "ups": .upscaledAfterTitle,
            "not": .not, "uncached": .notCached, "download": .download,
        ]
        for word in ["upscale", "upscaled", "upscaling", "upscaler", "upscales", "upres", "uprez", "topaz", "upsuhd", "upscaleduhd",
                     "theupscaler", "aienhanced", "aiupscale", "aiupscaled", "aius", "aiup", "aiups", "esrgan", "realesrgan", "waifu2x", "guyzo"] { all[word] = .upscaled }
        for word in ["vvc", "x266", "h266"] { all[word] = .video(.other, "VVC", bits: nil) }
        for word in ["hevc", "x265", "h265"] { all[word] = .video(.hevc, "HEVC", bits: nil) }
        for word in ["avc", "x264", "h264"] { all[word] = .video(.h264, "H.264", bits: nil) }
        for word in ["hdcam", "hqcam", "camrip", "telesync", "hdts", "tsrip", "telecine", "hdtc", "tcrip", "dvdscr", "bdscr", "webscr",
                     "predvd", "predvdrip", "pdvd"] { all[word] = .recording }
        for word in ["cam", "ts", "tc", "scr", "screener"] { all[word] = .recordingAfterTitle }
        return all
    }()

    private static let origins: Set = ["to", "scan", "scanned", "master", "mastered", "remaster", "remastered", "restored", "restoration", "source",
                                       "downscale", "downscaled", "downsampled"]

    private static let services: Set = ["rd", "pm", "ad", "dl", "en", "tb", "oc", "ed", "pp", "pk", "putio", "dr", "st"]
}

/// One line of a source's text, cut into small-letter words.
private struct SourceLine {
    enum Gap { case dot, comma, colon, slash, other }
    enum Icon { case people, star }

    struct Word {
        var text = ""
        /// What stands between it and the word before.
        var gap = Gap.other
        /// The last picture before it.
        var icon: Icon?
        var startsWithDigit = false
        var hasDigits = false

        var isYear: Bool { startsWithDigit && text.utf8.count == 4 && Int(text).map { (1900...2099).contains($0) } ?? false }

        /// "s01e02", "s01" and "1x02".
        var isEpisode: Bool {
            guard hasDigits else { return false }
            if text.first == "s" {
                let season = text.dropFirst().prefix(while: \.isNumber), rest = text.dropFirst(season.count + 1)
                return (1...4).contains(season.count) && (rest.isEmpty || rest.first == "e" && rest.dropFirst().first?.isNumber == true)
            }
            let parts = text.split(separator: "x", omittingEmptySubsequences: false)
            return parts.count == 2 && (1...2).contains(parts[0].count) && (2...3).contains(parts[1].count)
                && parts.allSatisfy { $0.allSatisfy(\.isNumber) }
        }
    }

    private(set) var words: [Word] = []
    private(set) var hasWaitingIcon = false
    private var dots = 0
    private var spaces = 0

    var looksLikeAFile: Bool {
        guard let last = words.last, words.count > 1 else { return false }
        return last.gap == .dot && SourceText.endings.contains(last.text) || spaces == 0 && dots > 2
    }

    static func lines(of text: String, atMost most: Int) -> [SourceLine] {
        var lines: [SourceLine] = [], line = SourceLine(), word = Word(), gap: Gap?, gapLength = 0

        func endWord() {
            guard !word.text.isEmpty else { return }
            line.words.append(word)
            (word, gap, gapLength) = (Word(), nil, 0)
        }
        func endLine() {
            endWord()
            if !line.words.isEmpty || line.hasWaitingIcon { lines.append(line) }
            (line, word, gap, gapLength) = (SourceLine(), Word(), nil, 0)
        }

        for scalar in text.unicodeScalars.prefix(most) {
            let isDigit = (48...57).contains(scalar.value)
            let isLetter = (97...122).contains(scalar.value) || (65...90).contains(scalar.value)
                || (0xC0..<0x2000).contains(scalar.value) && scalar.properties.isAlphabetic
                || (0x2E80..<0x1F000).contains(scalar.value) && scalar.properties.isAlphabetic
            if isDigit || isLetter {
                if word.text.isEmpty {
                    word.gap = gapLength == 1 || gap == .colon ? gap ?? .other : .other
                    word.startsWithDigit = isDigit
                }
                if isDigit { word.hasDigits = true }
                let small = (65...90).contains(scalar.value) ? Unicode.Scalar(UInt8(scalar.value) + 32) : scalar
                word.text.unicodeScalars.append(small)
                continue
            }
            // "HDR10+" and "DD+5.1".
            if scalar == "+", !word.text.isEmpty {
                word.text += "+"
                endWord()
                continue
            }
            endWord()
            gapLength += 1
            switch scalar {
            case "\n", "\r", "\u{2028}": endLine()
            case ".":
                line.dots += 1
                gap = .dot
            case ",": gap = .comma
            case ":": gap = .colon
            case "/": gap = .slash
            case " ", "\t", "\u{A0}":
                line.spaces += 1
                gap = gap ?? .other
            case "\u{1F464}", "\u{1F465}", "\u{1F331}", "\u{21C4}": word.icon = .people
            case "\u{2B50}", "\u{2605}": word.icon = .star
            case "\u{23F3}", "\u{2B07}": line.hasWaitingIcon = true
            // What makes a picture coloured, or joins two.
            case "\u{FE0F}", "\u{200D}": break
            default:
                word.icon = nil
                gap = gap ?? .other
            }
        }
        endLine()
        return lines
    }
}
