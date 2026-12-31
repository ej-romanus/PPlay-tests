import Foundation

/// One of a source's texts, read once from start to end, by whole words only.
struct SourceText {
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
    private(set) var isHLG = false
    private(set) var hasHDR = false
    private(set) var hasHDR10 = false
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
    /// Filmed in a cinema, a copy for reviewers, or one that got out before the film did.
    private(set) var isRecording = false
    /// The first of these.
    private(set) var isFilmed = false
    private(set) var is3D = false
    private(set) var hasBurnedInSubtitles = false
    private(set) var edition: SourceFacts.Edition?
    /// "CD1": the rest of the film is in another file.
    private(set) var isHalf = false
    /// "sample" or "trailer", where it can't be the film's title.
    private(set) var extraWord: String?
    /// What its name says is heard in it, as short codes.
    private(set) var languages: Set<String> = []
    /// Languages it speaks of without saying that they are heard, and those of its flags.
    private(set) var mentioned: Set<String> = []
    /// More than one language is heard, so the film's own is most likely among them.
    private(set) var hasSeveral = false
    /// "VOSTFR": the film's own sound, with subtitles in one language.
    private(set) var hasOriginal = false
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
        let title = Self.title(of: line, isFile: isFile), start = title.end
        if field == .name, line.hasWaitingIcon { isNotReady = true }
        readLanguages(line, title, isFile: isFile)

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
            if word.text == "dtsx" || Self.isDTSX(words, at) { hasDTSX = true }
            if edition == nil, let year = title.year, at > year, title.episode == nil { edition = Self.edition(words, at, year: year) }
            if field == .file, extraWord == nil, isPastTitle || at == 0, Self.extras.contains(word.text) { extraWord = word.text }

            switch Self.meaning(of: word.text) {
            case .hdr:
                let isTen = next?.text == "10" && !["bit", "bits"].contains(at + 2 < words.count ? words[at + 2].text : "")
                let isPlus = next?.text == "10+" || (isTen && at + 2 < words.count && words[at + 2].text == "plus")
                add(isPlus ? .hdr10Plus : isTen ? .hdr10 : .hdr)
            case .hdr10: add(next?.text == "plus" ? .hdr10Plus : .hdr10)
            case .picture(let found):
                if word.text == "hlg" { isHLG = true }
                if word.text == "dvhdr" { hasHDR = true }
                if word.text == "dvhdr10" { hasHDR10 = true }
                add(found)
            // "S02E08.DV.2160p" has it before the first word that ends an episode's title.
            case .dv: if isPastTitle || title.episode.map({ at > $0 }) ?? false { add(.dolbyVision) }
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
                if next?.text == "sbs" || isPastTitle && next?.text == "ou" { is3D = true }
            case .vc: if video == nil, next?.text == "1" { video = (.other, "VC-1") }
            case .bits(let depth): bits = bits ?? depth
            case .bit: bits = bits ?? last.flatMap { ["8", "10", "12"].contains($0.text) ? Int($0.text) : nil }
            case .stereo: if isPastTitle { speakers = max(speakers, 2) }
            case .surround(let count): speakers = max(speakers, count)
            case .recording(let isFilmed): (isRecording, self.isFilmed) = (true, self.isFilmed || isFilmed)
            case .recordingAfterTitle(let isFilmed):
                let isEnding = word.text == "ts" && next == nil && word.gap == .dot
                if isPastTitle, !isEnding { (isRecording, self.isFilmed) = (true, self.isFilmed || isFilmed) }
            case .print: if isPastTitle, last?.text == "s" { isRecording = true }
            // "Auro-3D" is sound.
            case .threeD: if isPastTitle, !["auro", "auro3d", "auromax"].contains(last?.text) { is3D = true }
            // Two channels, in Korea and in Australia, have the same name.
            case .sideBySide:
                let isBroadcast = title.episode != nil || ["web", "webdl", "webrip", "hdtv"].contains(next?.text)
                if isPastTitle, !isBroadcast, words.contains(where: { Self.discs.contains($0.text) }) { is3D = true }
            case .burnedIn: if isPastTitle, at > 0 { hasBurnedInSubtitles = true }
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
                else if field == .name, isPastTitle, last?.text != "dts", !["rip", "ts", "tc", "cam"].contains(next?.text) { guessedSize = guessedSize ?? (.p720, "720p") }
            case .sd: if isPastTitle { guessedSize = guessedSize ?? (.sd, SourceFacts.Quality.sd.name) }
            case .not: if !isFile, let next, ["cached", "ready"].contains(next.text) { isNotReady = true }
            case .notCached: if !isFile { isNotReady = true }
            // "[RD download]" is how the best-known add-on says that a service doesn't have the film yet.
            case .download: if field == .name, let last, Self.services.contains(last.text) { isNotReady = true }
            case nil: break
            }
        }
        // What a disc's own file is called, and not a copy that was made from it.
        if isFile, making == .encode, words.last?.text == "m2ts", !words.contains(where: { ["x264", "x265"].contains($0.text) }),
           video?.name == "VC-1" || words.contains(where: { ["avc", "hevc"].contains($0.text) }) { making = .disc }
        if isFile, title.episode == nil, let last = words.last {
            let isEnding = last.gap == .dot && Self.endings.contains(last.text)
            if let word = isEnding ? words.dropLast().last : last, words.count > 2, Self.halves.contains(word.text) { isHalf = true }
        }
        // These are never larger, unless they say so.
        if words.contains(where: { ["xvid", "divx"].contains($0.text) }) || isFile && words.last?.text == "avi"
            || title.episode != nil && words.contains(where: { ["hdtv", "pdtv", "dvdscr"].contains($0.text) }) {
            guessedSize = guessedSize ?? (.sd, SourceFacts.Quality.sd.name)
        }
    }

    /// What the word means by itself. "HDCAMv2" and "TSv3" are later copies of the same.
    private static func meaning(of word: String) -> Meaning? {
        if let known = meanings[word] { return known }
        if word.hasSuffix("+") { return meanings[String(word.dropLast())] }
        guard word.last?.isNumber == true, word.dropLast().last == "v" else { return nil }
        let first = String(word.dropLast(2))
        return ["cam", "hdcam", "hqcam", "ts", "hdts", "tc", "hdtc"].contains(first) ? meanings[first] : nil
    }

    /// "DTS-X", "DTS:X" and "DTS.X7.1", but "DTS x 265" and "DTS.x264" have another x.
    private static func isDTSX(_ words: [SourceLine.Word], _ at: Int) -> Bool {
        guard at > 0, words[at - 1].text == "dts" else { return false }
        let next = at + 1 < words.count ? words[at + 1].text : ""
        switch words[at].text {
        case "x": return !["264", "265", "266"].contains(next)
        case "x5", "x7": return next == "1"
        default: return false
        }
    }

    private static let discs: Set = ["3d", "bluray", "blu", "bdrip", "bd"]
    private static let extras: Set = ["sample", "trailer", "teaser", "featurette"]
    private static let halves: Set = ["cd1", "cd2", "disc1", "disc2"]

    /// Which cut of the film it is.
    private static func edition(_ words: [SourceLine.Word], _ at: Int, year: Int) -> SourceFacts.Edition? {
        func word(_ place: Int) -> String { words.indices.contains(place) ? words[place].text : "" }
        switch word(at) {
        case "extended": return .extended
        case "directors" where word(at + 1) == "cut", "director" where word(at + 1) == "s" && word(at + 2) == "cut": return .directors
        case "dc" where at - 1 == year: return .directors
        case "final" where word(at + 1) == "cut": return .final
        case "theatrical": return .theatrical
        case "unrated", "uncut": return .uncut
        case "special" where word(at + 1) == "edition": return .special
        // "IMAX Enhanced" is a kind of HDR and sound.
        case "imax" where word(at + 1) != "enhanced": return .imax
        case "open" where word(at + 1) == "matte": return .openMatte
        default: return nil
        }
    }

    private mutating func add(_ found: SourceFacts.Picture) {
        if found == .hdr { hasHDR = true }
        if found == .hdr10 || found == .hdr10Plus { hasHDR10 = true }
        if found.rawValue > picture.rawValue { picture = found }
    }

    // MARK: Where the film's own title ends

    /// - Returns: `end` is where words that are also ordinary ones begin to count, and the others are where its episode and its year stand.
    ///   A title ends at its year or episode. After an episode comes its own title, so there they count from the first word about the copy.
    private static func title(of line: SourceLine, isFile: Bool) -> (end: Int, episode: Int?, year: Int?) {
        let words = line.words
        let resolution = words.firstIndex { $0.hasDigits && $0.text.hasSuffix("p") && lines($0.text, after: nil) != nil } ?? words.count
        let year = words[..<resolution].lastIndex { $0.isYear }
        guard let episode = words[..<resolution].firstIndex(where: \.isEpisode) else { return (year.map { $0 + 1 } ?? (isFile ? 1 : 0), nil, year) }
        let end = max(episode, year ?? 0) + 1
        return (isFile ? firstAboutTheCopy(words, from: end) ?? words.count : end, episode, year)
    }

    private static func firstAboutTheCopy(_ words: [SourceLine.Word], from start: Int) -> Int? {
        words[start...].firstIndex { copyWords.contains($0.text) || lines($0.text, after: nil) != nil }
    }

    private static let copyWords: Set = ["8k", "4k", "uhd", "web", "webdl", "webrip", "webcap", "hdtv", "hdtvrip", "bluray", "blu", "bd", "bdrip", "bdremux", "brrip",
                                         "uhdremux", "dvdrip", "dvd", "remux", "amzn", "nf", "dsnp", "atvp", "hmax", "hulu", "proper", "repack",
                                         "av1", "hevc", "avc", "x264", "x265", "h264", "h265", "hdr", "hdr10", "dovi"]

    // MARK: What is heard in it

    /// A film is only taken for a dub when that is certain, so what could be about subtitles or be part of a title says nothing here.
    private mutating func readLanguages(_ line: SourceLine, _ title: (end: Int, episode: Int?, year: Int?), isFile: Bool) {
        let words = line.words
        mentioned.formUnion(line.flags.flatMap { Self.flags[$0] ?? [] })
        guard let start = Self.languagesStart(line, title, isFile: isFile) else {
            for word in words { if let language = Self.languages[word.text] { mentioned.insert(language) } }
            return
        }
        func word(_ place: Int) -> String { words.indices.contains(place) ? words[place].text : "" }
        var isAboutSubtitles = false
        for at in start..<max(start, words.count) {
            let text = word(at), isBeforeSubtitles = Self.subtitles.contains(word(at + 1))
            if Self.subtitles.contains(text) {
                isAboutSubtitles = true
            } else if Self.originals.contains(text) {
                hasOriginal = true
            } else if text.hasPrefix("multi") && text.dropFirst(5).allSatisfy(\.isNumber) || Self.several.contains(text)
                        || ["dl", "ml"].contains(text) && word(at - 1) != "web" {
                if !isBeforeSubtitles, !isAboutSubtitles { hasSeveral = true }
            } else if let language = Self.languages[text] {
                if isAboutSubtitles { continue }
                // "iTA.ENG.SUB.iTA" has two languages and subtitles in one. In "iTA.ENG.SUBS" nobody can say what the second one is.
                if isBeforeSubtitles, Self.languages[word(at + 2)] == nil {
                    if Self.languages[word(at - 1)] != nil, at > start { mentioned.insert(language) }
                    continue
                }
                // The names of anime mostly say it of the subtitles.
                if line.startsInBracket, language == "en", !["dub", "dubbed", "audio"].contains(word(at + 1)), !["dub", "dubbed"].contains(word(at - 1)) {
                    mentioned.insert(language)
                    continue
                }
                languages.insert(language)
            } else {
                isAboutSubtitles = false
            }
        }
    }

    /// `nil` where a title can't be told from what comes after it.
    private static func languagesStart(_ line: SourceLine, _ title: (end: Int, episode: Int?, year: Int?), isFile: Bool) -> Int? {
        let words = line.words
        if title.episode == nil, let year = title.year { return year + 1 }
        guard title.episode != nil || isFile, !words.isEmpty else { return nil }
        let first = title.episode.map { max($0, title.year ?? 0) + 1 } ?? min(1, words.count)
        guard let copy = firstAboutTheCopy(words, from: first) else { return nil }
        guard title.episode != nil || line.startsInBracket else { return copy }
        // "S02E01.iTA.ENG.1080p": the languages stand between the episode's title and the rest.
        var start = copy
        while start > first, isAboutLanguages(words[start - 1].text) { start -= 1 }
        // "[Group] Name - 05 [English Dub] [CR WEB-DL 1080p]"
        if line.startsInBracket, let dub = (first..<start).first(where: { languages[words[$0].text] != nil && ["dub", "dubbed"].contains(words[$0 + 1].text) }) { return dub }
        // "S01E03.The.German.1080p"
        return start > first && ["the", "a", "an", "of", "in", "to", "and", "my"].contains(words[start - 1].text) ? copy : start
    }

    private static func isAboutLanguages(_ word: String) -> Bool {
        languages[word] != nil || several.contains(word) || subtitles.contains(word) || ["dl", "ml", "dub", "dubbed", "audio"].contains(word)
    }

    /// Those with only two letters are ordinary words too often.
    private static let languages: [String: String] = {
        let all = ["it": "ita italian", "en": "eng english", "de": "ger german deutsch", "fr": "french truefrench vff vfq vfi vf2", "es": "spa spanish castellano latino",
                   "pt": "portuguese dublado", "hi": "hin hindi", "ta": "tam tamil", "te": "tel telugu", "ml": "malayalam", "kn": "kannada", "ru": "rus russian дубляж",
                   "uk": "ukr", "pl": "polish pldub", "tr": "turkish dublaj", "ko": "kor korean", "ja": "jpn japanese", "zh": "chinese mandarin cantonese"]
        return Dictionary(uniqueKeysWithValues: all.flatMap { language, words in words.split(separator: " ").map { (String($0), language) } })
    }()

    private static let several: Set = ["multi", "dual", "dualaudio", "multiaudio"]
    private static let originals: Set = ["vostfr", "subfrench", "korsub", "korsubs"]
    private static let subtitles: Set = ["sub", "subs", "subbed", "subtitle", "subtitles"]

    /// By a country's two letters.
    private static let flags: [String: [String]] = {
        let countries = "ae ar at au be br ca ch cl cn co cz de dk es fi fr gb gr hk hu id ie il in ir is it jp kr mx nl no nz pl pt ro ru se th tr tw ua us vn"
        return Dictionary(uniqueKeysWithValues: countries.split(separator: " ").map { (String($0), Origin.languages(of: [String($0)])) })
    }()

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
        for start in ["uhd", "fhd", "bd", "hd", "web", "m"] where rest.hasPrefix(start) { rest = rest.dropFirst(start.count); break }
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
        case "x" where isDTSX(words, at): return .dtsHDMA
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
        case "hd" where isPastTitle && word(at + 1) == "rip", "br" where isPastTitle && word(at + 1) == "rip": return .copyOfCopy
        case "tv" where isPastTitle && word(at + 1) == "rip": return .tv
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
        "dvdrip": .dvd, "dvdmux": .dvd, "uhdrip": .encode, "hddvd": .encode, "hddvdrip": .encode, "webdl": .web, "webmux": .web, "dlmux": .web, "webdlmux": .web, "webrip": .webRip, "webcap": .webRip, "vodrip": .webRip,
        "hdtv": .tv, "hdtvrip": .tv, "pdtv": .tv, "dtvrip": .tv, "tvrip": .tv, "satrip": .tv, "dvbrip": .tv, "dsr": .tv, "vhsrip": .tv, "ldrip": .tv,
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
        case video(Film.Codec, String?, bits: Int?), letterBeforeCodec, vc, bits(Int), bit
        case stereo, surround(Int)
        case recording(isFilmed: Bool), recordingAfterTitle(isFilmed: Bool), print, threeD, sideBySide, burnedIn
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
            "full": .letterBeforeCodec, "vc": .vc,
            "8bit": .bits(8), "10bit": .bits(10), "10bits": .bits(10), "yuv420p10": .bits(10), "12bit": .bits(12), "bit": .bit, "bits": .bit,
            "stereo": .stereo, "2ch": .stereo, "6ch": .surround(6), "8ch": .surround(8),
            "3d": .threeD, "bd3d": .threeD, "hsbs": .threeD, "fsbs": .threeD, "halfsbs": .threeD, "fullsbs": .threeD, "hou": .threeD, "halfou": .threeD,
            "htab": .threeD, "mvc": .threeD, "sbs": .sideBySide,
            "hc": .burnedIn, "hardsub": .burnedIn, "hardsubs": .burnedIn, "hardsubbed": .burnedIn, "hardcoded": .burnedIn, "korsub": .burnedIn, "korsubs": .burnedIn,
            "8k": .loose(.p8K), "4k": .loose(.p4K), "uhd": .loose(.p4K), "2k": .loose(.p1440), "qhd": .loose(.p1440), "fhd": .loose(.p1080),
            "hd": .hd, "sd": .sd, "dvd": .sd, "dvdrip": .sd, "enhanced": .enhanced, "remaster": .enhanced, "remastered": .enhanced, "up": .up, "ai": .upscaledAfterTitle, "ups": .upscaledAfterTitle,
            "not": .not, "uncached": .notCached, "download": .download,
        ]
        for word in ["upscale", "upscaled", "upscaling", "upscaler", "upscales", "upres", "uprez", "topaz", "upsuhd", "upscaleduhd",
                     "theupscaler", "aienhanced", "aiupscale", "aiupscaled", "aius", "aiup", "aiups", "esrgan", "realesrgan", "waifu2x", "guyzo"] { all[word] = .upscaled }
        for word in ["vvc", "x266", "h266"] { all[word] = .video(.other, "VVC", bits: nil) }
        for word in ["hevc", "x265", "h265"] { all[word] = .video(.hevc, "HEVC", bits: nil) }
        for word in ["avc", "x264", "h264"] { all[word] = .video(.h264, "H.264", bits: nil) }
        for word in ["hdcam", "hqcam", "qcam", "camrip", "hdcamrip", "hqcamrip", "telesync", "hdts", "tsrip", "hdtsrip", "predvd", "predvdrip", "pdvd",
                     "pdvdrip"] { all[word] = .recording(isFilmed: true) }
        for word in ["telecine", "hdtc", "tcrip", "hdtcrip", "dvdscr", "bdscr", "webscr", "webscreener"] { all[word] = .recording(isFilmed: false) }
        for word in ["cam", "ts"] { all[word] = .recordingAfterTitle(isFilmed: true) }
        for word in ["tc", "scr", "screener", "r5", "workprint"] { all[word] = .recordingAfterTitle(isFilmed: false) }
        all["print"] = .print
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
    /// "[Group] Name", as the names of anime are.
    private(set) var startsInBracket = false
    /// The countries of the flags in it, in two small letters.
    private(set) var flags: [String] = []
    private var dots = 0
    private var spaces = 0

    var looksLikeAFile: Bool {
        guard let last = words.last, words.count > 1 else { return false }
        return last.gap == .dot && SourceText.endings.contains(last.text) || spaces == 0 && dots > 2
    }

    static func lines(of text: String, atMost most: Int) -> [SourceLine] {
        var lines: [SourceLine] = [], line = SourceLine(), word = Word(), gap: Gap?, gapLength = 0, flag: Unicode.Scalar?

        func endWord() {
            guard !word.text.isEmpty else { return }
            line.words.append(word)
            (word, gap, gapLength) = (Word(), nil, 0)
        }
        func endLine() {
            endWord()
            if !line.words.isEmpty || line.hasWaitingIcon || !line.flags.isEmpty { lines.append(line) }
            (line, word, gap, gapLength, flag) = (SourceLine(), Word(), nil, 0, nil)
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
            // A flag is made of two letters of its own.
            case "\u{1F1E6}"..."\u{1F1FF}":
                guard let first = flag else {
                    flag = scalar
                    break
                }
                line.flags.append(String([first, scalar].compactMap { Unicode.Scalar($0.value - 0x1F1E6 + 97) }.map(Character.init)))
                flag = nil
            case "[" where line.words.isEmpty:
                line.startsInBracket = true
                word.icon = nil
                gap = gap ?? .other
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
