import Foundation

/// What was in a source's file when it played. Names promise things and leave things out, and the player knows.
struct OpenedFile: Codable, Equatable {
    var width: Int
    var height: Int
    /// As the player says it, such as "Dolby Vision 8", "HDR10" and "SDR".
    var range: String
    /// "HEVC". Empty when it isn't known.
    var codec: String
    /// The best there is in it.
    var sound: SoundFormat?

    init(width: Int, height: Int, range: String, codec: String, sound: SoundFormat? = nil) {
        (self.width, self.height, self.range, self.codec, self.sound) = (width, height, range, codec, sound)
    }

    /// `nil` before the player knows.
    init?(_ rows: [PlaybackInfo.Row], sounds: [TrackSound]) {
        func value(_ name: String) -> String { rows.first { $0.name == name }?.value ?? "" }
        let video = value(tr("Video")).split(separator: " "), numbers = video.last?.split(separator: "×").compactMap { Int($0) } ?? []
        guard numbers.count == 2, numbers[0] > 0, numbers[1] > 0 else { return nil }
        let isStoredAgain = value(tr("Decoding")).contains(tr("Software, then stored again for Apple’s player"))
        var best: SoundFormat?
        for format in sounds.filter({ !$0.isSeparate }).map(\.format) {
            guard let codec = format.codec else { continue }
            guard let so = best, let before = so.codec else { best = format; continue }
            if codec.rawValue < before.rawValue || codec == before && format.speakers > so.speakers { best = format }
        }
        self.init(width: numbers[0], height: numbers[1], range: value(tr("Range")), codec: isStoredAgain || video.count < 2 ? "" : String(video[0]), sound: best)
    }

    /// `nil` when the player didn't say.
    var picture: SourceFacts.Picture? {
        if range.hasPrefix("Dolby Vision") { return .dolbyVision }
        if range.hasPrefix("HDR10+") { return .hdr10Plus }
        if range.hasPrefix("HDR10") { return .hdr10 }
        if range.hasPrefix("H") { return .hdr }
        return range == "SDR" ? .plain : nil
    }

    var video: (codec: Film.Codec, name: String?)? {
        switch codec.uppercased().filter({ $0.isLetter || $0.isNumber }) {
        case "H264", "AVC": (.h264, "H.264")
        case "HEVC", "H265": (.hevc, "HEVC")
        case "AV1": (.av1, "AV1")
        case "VP9": (.other, "VP9")
        case "VVC", "H266": (.other, "VVC")
        case "VC1": (.other, "VC-1")
        case "MPEG2VIDEO", "MPEG2": (.other, "MPEG-2")
        default: nil
        }
    }

    // MARK: On the device

    private struct Kept: Codable {
        var file: OpenedFile
        var at: Date
    }

    /// The files that are kept, ready to look many sources up in.
    struct Known {
        fileprivate let all: [String: Data]

        subscript(_ source: Source) -> OpenedFile? {
            all.isEmpty ? nil : all[OpenedFile.key(of: source)].flatMap { try? JSONDecoder().decode(Kept.self, from: $0).file }
        }
    }

    /// So many are kept.
    static let most = 400
    private static let place = "OpenedFiles"

    static func known(in store: UserDefaults = .standard) -> Known { Known(all: store.dictionary(forKey: place) as? [String: Data] ?? [:]) }

    static func keep(_ file: OpenedFile, for key: String, at now: Date = .now, in store: UserDefaults = .standard) {
        var all = known(in: store).all
        guard let data = try? JSONEncoder().encode(Kept(file: file, at: now)) else { return }
        all[key] = data
        if all.count > most {
            let ages = all.mapValues { (try? JSONDecoder().decode(Kept.self, from: $0).at) ?? .distantPast }
            for (old, _) in ages.sorted(by: { $0.value < $1.value }).prefix(all.count - most) { all[old] = nil }
        }
        store.set(all, forKey: place)
    }

    static func key(of source: Source) -> String { key(file: source.file, size: source.size, source: source.id) }

    /// The same for the same file, whatever else an add-on says about it that day. A short name without a size could be any
    /// film's, so there it is the source's own id.
    static func key(file: String?, size: Int64?, source: String) -> String {
        guard let file, size ?? 0 > 0 || file.count >= 16 else { return source }
        // Only a number of it is kept, because nobody needs a list of names there.
        let number = "\(file.lowercased())/\(size ?? 0)".utf8.reduce(0xcbf2_9ce4_8422_2325 as UInt64) { ($0 ^ UInt64($1)) &* 0x100_0000_01b3 }
        return String(number, radix: 36)
    }
}
