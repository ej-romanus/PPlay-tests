import Foundation

/// How sound is stored, and what it has beside its ordinary speakers.
struct SoundFormat: Equatable {
    /// From nothing lost to the most.
    enum Codec: Int, CaseIterable {
        case trueHD, dtsHDMA, flac, alac, pcm
        case dtsHDHRA, dts, dolbyDigitalPlus, dolbyAC4, dolbyDigital, aac, opus, vorbis, mp3, mp2

        var name: String {
            switch self {
            case .trueHD: "Dolby TrueHD"
            case .dtsHDMA: "DTS-HD MA"
            case .flac: "FLAC"
            case .alac: "Apple Lossless"
            case .pcm: "PCM"
            case .dtsHDHRA: "DTS-HD HRA"
            case .dts: "DTS"
            case .dolbyDigitalPlus: "Dolby Digital Plus"
            case .dolbyAC4: "Dolby AC-4"
            case .dolbyDigital: "Dolby Digital"
            case .aac: "AAC"
            case .opus: "Opus"
            case .vorbis: "Vorbis"
            case .mp3: "MP3"
            case .mp2: "MP2"
            }
        }

        var isLossless: Bool { rawValue <= Codec.pcm.rawValue }

        /// 0 for all that lose nothing: unpacked they are the same, however small they are stored.
        var loss: Int { isLossless ? 0 : rawValue - Codec.pcm.rawValue }
    }

    enum Height { case atmos, dtsX }

    /// `nil` when it isn't said.
    var codec: Codec?
    var height: Height?
    /// How many channels it has. 0 when it isn't said.
    var speakers = 0

    /// "Dolby TrueHD with Atmos, 7.1"
    var words: String { [name, shape].filter { !$0.isEmpty }.joined(separator: ", ") }

    private var name: String {
        switch height {
        case .atmos: codec.map { "\($0.name) with Atmos" } ?? "Dolby Atmos"
        case .dtsX: "DTS:X"
        case nil: codec?.name ?? ""
        }
    }

    /// "7.1"
    var shape: String {
        switch speakers {
        case ...0: ""
        case 1: "mono"
        case 2: "stereo"
        case 6: "5.1"
        case 7: "6.1"
        case 8: "7.1"
        default: "\(speakers) channels"
        }
    }
}
