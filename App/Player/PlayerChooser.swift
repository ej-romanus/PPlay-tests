import AVFoundation
import VideoToolbox

/// Which player the viewer wants. Saved, and the same for every film.
enum PlayerPick: String, CaseIterable {
    case automatic, apple, mpv

    static var saved: PlayerPick {
        get { UserDefaults.standard.string(forKey: "Player").flatMap(PlayerPick.init(rawValue:)) ?? .automatic }
        set { UserDefaults.standard.set(newValue.rawValue, forKey: "Player") }
    }

    var name: String {
        switch self {
        case .automatic: tr("Automatic")
        case .apple: tr("Apple’s player")
        case .mpv: "mpv"
        }
    }
}

/// What the start of a file says about its video.
struct Film: Equatable {
    enum Codec { case h264, hevc, av1, other }
    enum Light { case sdr, pq, hlg }

    var codec: Codec
    var width = 1920
    var height = 1080
    var bits = 8
    /// 4:2:0, like nearly every film.
    var subsampled = true
    var interlaced = false
    /// Its pictures may be stored in two halves, though the file doesn't say that it is interlaced. Somebody has to look at each one.
    var isHalved = false
    /// 0 for none. An MKV's profile 7 is converted, so it counts as 8.
    var dolbyProfile = 0
    var light = Light.sdr
    var atmos = false
    /// Apple has no decoder for it. PPlay can decode it and store it again for Apple's player.
    var isRedrawn = false
    /// A list of pieces that Apple's player reads by itself. What it shows is only known once it is open.
    var isPlaylist = false
    /// Stored lying on its side or on its head, with a note on how to turn it, as phones do.
    var isTurned = false

    var isHDR: Bool { light != .sdr || dolbyProfile > 0 }
    /// Only some devices have a decoder for it. A television may have none.
    var isDeepH264: Bool { codec == .h264 && bits == 10 && subsampled }
}

extension Film {
    init(_ info: PPFilmInfo) {
        codec = switch info.codec {
        case .h264: .h264
        case .hevc: .hevc
        case .av1: .av1
        default: .other
        }
        light = switch info.light {
        case .pq: .pq
        case .hlg: .hlg
        default: .sdr
        }
        width = info.width
        height = info.height
        bits = info.bits
        subsampled = info.subsampled
        interlaced = info.interlaced
        isHalved = info.halves
        dolbyProfile = info.dolbyProfile
        atmos = info.atmos
        isRedrawn = info.redrawn
        isPlaylist = info.playlist
        isTurned = info.turned
    }
}

/// What this device can show.
struct Screen: Equatable {
    var hdr = true
    var dolbyVision = true
    var decodesAV1 = true
    /// H.264 with ten bits, as in much anime. Apple doesn't say which devices do.
    var decodesDeepH264 = false

    /// Can take a quarter of a second the first time, so ask away from the main thread.
    static var current: Screen {
        var screen = quick
        screen.decodesDeepH264 = PPRemux.decodesDeepH264
        return screen
    }

    /// Without the answer for ten-bit H.264, which is what takes long.
    static var quick: Screen {
        let hdr = AVPlayer.eligibleForHDRPlayback
        #if os(macOS)
        let dolbyVision = hdr       // every Mac that shows one shows the other
        #else
        let dolbyVision = hdr && AVPlayer.availableHDRModes.contains(.dolbyVision)
        #endif
        return Screen(hdr: hdr, dolbyVision: dolbyVision, decodesAV1: VTIsHardwareDecodeSupported(kCMVideoCodecType_AV1))
    }
}

/// What the viewer wants of a film, as far as it says which player is better.
struct FilmWish: Equatable {
    /// Shaders or colours that can be drawn over Apple's player.
    var draws = false
    /// A shader that Apple's player doesn't know.
    var needsMPV = false
    /// The sound sooner or later than the picture.
    var movesSound = false
    var savesPower = false
    /// PPlay's network for anime, which is only in Apple's player.
    var upscales = false
    /// The whole screen in its own dots, the long side first, or zero where nobody said.
    var screen = CGSize.zero
}

/// Apple's player is for what only it does in full: Dolby Vision, HDR, Dolby Atmos and DTS:X. It also takes less power, and since
/// small films are enlarged closer to the original there than in mpv, it gets every ordinary film too. mpv plays what it can't.
enum PlayerChooser {
    static func usesApple(_ film: Film, on screen: Screen, pick: PlayerPick, wish: FilmWish = FilmWish()) -> Bool {
        // Playlists were made for Apple's player. Only there do they change size with the connection, too. Their sound comes as it is.
        if film.isPlaylist { return pick == .apple || pick != .mpv && !wish.needsMPV && !wish.movesSound }
        // That costs a little power, so while it is scarce only for the network for anime, which the viewer chose, and where the screen is large
        // enough for it. Every device can store 1080p in time, but not every one 4K as well.
        if film.isRedrawn {
            let isEasy = !film.isHDR && film.width * film.height <= 1920 * 1200
            return pick == .apple || pick == .automatic && isEasy && !wish.needsMPV && (!wish.savesPower || wish.upscales && Shaders.mayUpscaleAnime(film, on: wish.screen))
        }
        guard pick != .mpv, plays(film, on: screen) else { return false }
        if pick == .apple || film.atmos { return true }
        if film.isHDR { return screen.dolbyVision && [5, 7, 8].contains(film.dolbyProfile) || screen.hdr && film.light != .sdr }
        return !wish.needsMPV && !(film.isHalved && wish.savesPower)
    }

    private static func plays(_ film: Film, on screen: Screen) -> Bool {
        // Profile 5 has colours of its own. Anything that doesn't know them shows purple and green.
        guard film.subsampled, !film.interlaced, film.dolbyProfile != 5 || screen.dolbyVision else { return false }
        return switch film.codec {
        case .h264: film.bits == 8 || film.isDeepH264 && screen.decodesDeepH264
        case .hevc: film.bits <= 10
        case .av1: film.bits <= 10 && screen.decodesAV1
        case .other: false
        }
    }
}
