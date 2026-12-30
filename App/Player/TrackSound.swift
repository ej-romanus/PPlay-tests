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
    var words: String { [sound, isSeparate ? tr("separate file") : ""].filter { !$0.isEmpty }.joined(separator: ", ") }

    /// The same with the mark of its makers. What comes from a file beside the film isn't in it.
    var badge: FormatBadge? { isUnknown ? FormatBadge(sound) : sound.isEmpty ? nil : FormatBadge(format) }

    /// What the height in it is called.
    var height: String { isDTS ? "DTS:X" : "Dolby Atmos" }

    var format: SoundFormat {
        let isDTSX = isDTS && (hasHeight || profile.localizedCaseInsensitiveContains("dts:x"))
        let isAtmos = !isDTS && (hasHeight || profile.localizedCaseInsensitiveContains("atmos"))
        return SoundFormat(codec: kind, height: isDTSX ? .dtsX : isAtmos ? .atmos : nil, speakers: channels)
    }

    private var sound: String {
        isUnknown ? [short.uppercased(), format.shape].filter { !$0.isEmpty }.joined(separator: ", ") : format.words
    }

    private var isUnknown: Bool { !short.isEmpty && kind == nil }

    private var short: String {
        let short = codec.lowercased().trimmingCharacters(in: .whitespaces)
        return short.hasPrefix("a_") ? String(short.dropFirst(2)) : short
    }

    private var isDTS: Bool { short.hasPrefix("dts") || short == "dca" }

    private var kind: SoundFormat.Codec? {
        let short = short, profile = profile.uppercased()
        if isDTS { return profile.contains("HRA") ? .dtsHDHRA : profile.contains("HD MA") || short.contains("lossless") ? .dtsHDMA : .dts }
        if short.hasPrefix("pcm") || ["lpcm", "sowt", "twos", "in24", "in32"].contains(short) { return .pcm }
        if short.hasPrefix("aac") || short.hasPrefix("mp4a") { return .aac }
        return switch short {
        case "eac3", "ec-3": .dolbyDigitalPlus
        case "ac3", "ac-3": .dolbyDigital
        case "ac4", "ac-4": .dolbyAC4
        case "truehd", "mlpa", "mlp": .trueHD
        case "flac": .flac
        case "alac": .alac
        case "opus": .opus
        case "vorbis": .vorbis
        case "mp3", ".mp3", "mpeg/l3": .mp3
        case "mp2", "mpeg/l2": .mp2
        default: nil
        }
    }
}
