import Foundation

/// What a sound track is made of, as far as its player knows.
struct TrackSound: Equatable {
    /// As the file or mpv says it, such as "eac3", "A_AAC/MPEG4/LC" or "ec-3".
    var codec = ""
    /// What mpv found out about it, such as "DTS-HD MA".
    var profile = ""
    var channels = 0
    /// It has Dolby Atmos or DTS:X.
    var hasHeight = false
    /// It comes from a file beside the film.
    var isSeparate = false

    /// "Dolby TrueHD with Atmos, 7.1"
    var words: String {
        let name = name, isAtmos = !isDTS && (hasHeight || profile.localizedCaseInsensitiveContains("atmos"))
        let kind = isAtmos ? (name.isEmpty ? "Dolby Atmos" : "\(name) with Atmos") : name
        return [kind, Self.channels(channels), isSeparate ? "separate file" : ""].filter { !$0.isEmpty }.joined(separator: ", ")
    }

    /// What the height in it is called.
    var height: String { isDTS ? "DTS:X" : "Dolby Atmos" }

    private var short: String {
        let short = codec.lowercased().trimmingCharacters(in: .whitespaces)
        return short.hasPrefix("a_") ? String(short.dropFirst(2)) : short
    }

    private var isDTS: Bool { short.hasPrefix("dts") || short == "dca" }

    private var name: String {
        let short = short
        if isDTS { return hasHeight ? "DTS:X" : profile.uppercased().hasPrefix("DTS") ? profile : short.contains("lossless") ? "DTS-HD MA" : "DTS" }
        if short.hasPrefix("pcm") || ["lpcm", "sowt", "twos", "in24", "in32"].contains(short) { return "PCM" }
        if short.hasPrefix("aac") || short.hasPrefix("mp4a") { return "AAC" }
        return switch short {
        case "eac3", "ec-3": "Dolby Digital Plus"
        case "ac3", "ac-3": "Dolby Digital"
        case "ac4", "ac-4": "Dolby AC-4"
        case "truehd", "mlpa", "mlp": "Dolby TrueHD"
        case "flac": "FLAC"
        case "alac": "Apple Lossless"
        case "opus": "Opus"
        case "vorbis": "Vorbis"
        case "mp3", ".mp3", "mpeg/l3": "MP3"
        case "mp2", "mpeg/l2": "MP2"
        default: short.uppercased()
        }
    }

    private static func channels(_ count: Int) -> String {
        switch count {
        case ...0: ""
        case 1: "mono"
        case 2: "stereo"
        case 6: "5.1"
        case 7: "6.1"
        case 8: "7.1"
        default: "\(count) channels"
        }
    }
}
