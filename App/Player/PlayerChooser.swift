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
        case .automatic: "Automatic"
        case .apple: "Apple’s player"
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
    /// 0 for none. An MKV's profile 7 is converted, so it counts as 8.
    var dolbyProfile = 0
    var light = Light.sdr
    var atmos = false
    /// Apple has no decoder for it. PPlay can decode it and store it again for Apple's player.
    var isRedrawn = false
    /// A list of pieces that Apple's player reads by itself. What it shows is only known once it is open.
    var isPlaylist = false

    var isHDR: Bool { light != .sdr || dolbyProfile > 0 }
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
        dolbyProfile = info.dolbyProfile
        atmos = info.atmos
        isRedrawn = info.redrawn
        isPlaylist = info.playlist
    }
}

/// What this device can show.
struct Screen: Equatable {
    var hdr = true
    var dolbyVision = true
    var decodesAV1 = true

    /// Takes a few milliseconds, so ask away from the main thread.
    static var current: Screen {
        let hdr = AVPlayer.eligibleForHDRPlayback
        #if os(macOS)
        let dolbyVision = hdr       // every Mac that shows one shows the other
        #else
        let dolbyVision = hdr && AVPlayer.availableHDRModes.contains(.dolbyVision)
        #endif
        return Screen(hdr: hdr, dolbyVision: dolbyVision,
                      decodesAV1: VTIsHardwareDecodeSupported(kCMVideoCodecType_AV1))
    }
}

/// What the viewer wants of a film, as far as it says which player is better.
struct FilmWish: Equatable {
    /// The whole screen, in its own dots. 0 if that isn't known.
    var width = 0.0, height = 0.0
    /// Shaders or colours that can be drawn over Apple's player.
    var draws = false
    /// A shader or a delay of the sound that Apple's player may not manage.
    var needsMPV = false
    var savesPower = false
}

/// Apple's player is for what only it does in full: Dolby Vision, HDR, Dolby Atmos and DTS:X. It also takes less power, so it gets
/// whatever looks as good there: films with shaders, and those that the screen hardly has to enlarge. mpv plays the rest.
enum PlayerChooser {
    static func usesApple(_ film: Film, on screen: Screen, pick: PlayerPick, wish: FilmWish = FilmWish()) -> Bool {
        // Playlists were made for Apple's player. Only there do they change size with the connection, too.
        if film.isPlaylist { return pick == .apple || pick != .mpv && !wish.needsMPV }
        // That costs power and a little of the picture, and mpv needs neither. So it is for who asked for Apple's player, and for
        // what is drawn over it anyway. Every device can store 1080p in time, but not every one 4K as well.
        if film.isRedrawn {
            let isEasy = !film.isHDR && film.width * film.height <= 1920 * 1200
            return pick == .apple || pick == .automatic && isEasy && wish.draws && !wish.needsMPV && !wish.savesPower
        }
        guard pick != .mpv, plays(film, on: screen) else { return false }
        if pick == .apple || film.atmos { return true }
        if film.isHDR { return screen.dolbyVision && [5, 7, 8].contains(film.dolbyProfile) || screen.hdr && film.light != .sdr }
        if wish.needsMPV { return false }
        if wish.draws || wish.savesPower { return true }
        guard wish.width > 0, wish.height > 0, film.width > 0, film.height > 0 else { return false }
        // An 11-inch iPad enlarges a film of 1080p 1.26 times. Nobody sees which player did that.
        return min(wish.width / Double(film.width), wish.height / Double(film.height)) <= 1.3
    }

    private static func plays(_ film: Film, on screen: Screen) -> Bool {
        // Profile 5 has colours of its own. Anything that doesn't know them shows purple and green.
        guard film.subsampled, !film.interlaced, film.dolbyProfile != 5 || screen.dolbyVision else { return false }
        return switch film.codec {
        case .h264: film.bits == 8
        case .hevc: film.bits <= 10
        case .av1: film.bits <= 10 && screen.decodesAV1
        case .other: false
        }
    }
}
