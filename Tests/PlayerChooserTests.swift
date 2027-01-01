import Foundation
import Testing
@testable import PPlay

@Suite struct PlayerChooserTests {
    private let best = Screen()
    private let hdr = Screen(dolbyVision: false)
    private let plain = Screen(hdr: false, dolbyVision: false)

    private func apple(_ film: Film, _ screen: Screen, _ pick: PlayerPick = .automatic) -> Bool {
        PlayerChooser.usesApple(film, on: screen, pick: pick)
    }

    @Test(arguments: [5, 7, 8]) func dolbyVisionOnItsScreen(profile: Int) {
        #expect(apple(Film(codec: .hevc, bits: 10, dolbyProfile: profile, light: .pq), best))
    }

    @Test func profile5NeedsItsScreen() {
        let film = Film(codec: .hevc, bits: 10, dolbyProfile: 5, light: .pq)
        #expect(!apple(film, hdr))
        #expect(!apple(film, plain, .apple))
    }

    @Test(arguments: [Film.Light.pq, .hlg]) func hdrOnAnHDRScreen(light: Film.Light) {
        let film = Film(codec: .hevc, bits: 10, light: light)
        #expect(apple(film, hdr))
        #expect(!apple(film, plain))
    }

    @Test func atmosOnAnyScreen() {
        #expect(apple(Film(codec: .h264, atmos: true), plain))
    }

    /// It costs less power there, and small films are enlarged closer to the original.
    @Test func ordinaryFilmsUseApplesPlayer() {
        func apple(_ film: Film, _ wish: FilmWish = FilmWish(), _ pick: PlayerPick = .automatic) -> Bool { PlayerChooser.usesApple(film, on: best, pick: pick, wish: wish) }
        for film in [Film(codec: .h264, width: 720, height: 576), Film(codec: .h264), Film(codec: .hevc, width: 3840, height: 2160, bits: 10)] {
            #expect(apple(film) && apple(film, FilmWish(draws: true)) && apple(film, FilmWish(savesPower: true)))
            #expect(!apple(film, FilmWish(), .mpv) && !apple(film, FilmWish(draws: true), .mpv))
            #expect(!apple(film, FilmWish(needsMPV: true)) && !apple(film, FilmWish(draws: true, needsMPV: true)))
            #expect(apple(film, FilmWish(needsMPV: true), .apple))
        }
        #expect(!apple(Film(codec: .h264, bits: 10)) && !apple(Film(codec: .other)))
        // Its pictures may have to be stored again, which costs power.
        let halved = Film(codec: .h264, isHalved: true)
        #expect(apple(halved) && apple(halved, FilmWish(draws: true)) && apple(halved, FilmWish(savesPower: true), .apple))
        #expect(!apple(halved, FilmWish(savesPower: true)))
        // The converter moves the sound of every film that is one file.
        #expect(apple(Film(codec: .h264), FilmWish(movesSound: true)))
        // Nobody can show it as HDR here, so mpv turns it into an ordinary picture.
        #expect(!PlayerChooser.usesApple(Film(codec: .hevc, width: 3840, height: 2160, bits: 10, light: .pq), on: plain, pick: .automatic))
    }

    @Test(arguments: [
        Film(codec: .hevc, subsampled: false, light: .pq, atmos: true),
        Film(codec: .hevc, bits: 12, light: .pq, atmos: true),
        Film(codec: .h264, bits: 10, atmos: true),
        Film(codec: .h264, interlaced: true, atmos: true),
        Film(codec: .other, atmos: true),
    ]) func neverWhatApplesPlayerCannotShow(film: Film) {
        #expect(!apple(film, best))
        #expect(!apple(film, best, .apple))
    }

    @Test func av1NeedsHardware() {
        let film = Film(codec: .av1, bits: 10, light: .pq)
        #expect(apple(film, best))
        #expect(!apple(film, Screen(decodesAV1: false), .apple))
    }

    /// Apple doesn't say which devices do. PPlay tries it out.
    @Test func tenBitsOfH264NeedTheChipToo() {
        let film = Film(codec: .h264, bits: 10), able = Screen(decodesDeepH264: true)
        #expect(!apple(film, best) && apple(film, able) && apple(film, able, .apple))
        #expect(!apple(film, able, .mpv))
        // Nine bits, or more colour, is something else.
        #expect(!apple(Film(codec: .h264, bits: 9), able) && !apple(Film(codec: .h264, bits: 10, subsampled: false), able))
    }

    /// It costs power, so not while that is scarce.
    @Test func storesPicturesAgainThatApplesPlayerDoesNotKnow() {
        let film = Film(codec: .other, isRedrawn: true)
        #expect(apple(film, best, .apple))
        #expect(apple(film, best))
        #expect(!apple(film, best, .mpv))
        #expect(!PlayerChooser.usesApple(film, on: best, pick: .automatic, wish: FilmWish(savesPower: true)))
    }

    /// Anime in ten bits of H.264, with Anime4K.
    @Test func storesPicturesAgainWhereShadersAreDrawnOverThem() {
        func apple(_ film: Film, _ wish: FilmWish, _ pick: PlayerPick = .automatic) -> Bool { PlayerChooser.usesApple(film, on: best, pick: pick, wish: wish) }
        let film = Film(codec: .h264, bits: 10, isRedrawn: true), wish = FilmWish(draws: true)
        #expect(apple(film, wish))
        #expect(!apple(film, wish, .mpv))
        #expect(!apple(Film(codec: .other, width: 3840, height: 2160, isRedrawn: true), wish), "4K is too much for some devices")
        #expect(!apple(Film(codec: .other, light: .pq, isRedrawn: true), wish))
        #expect(!apple(film, FilmWish(draws: true, needsMPV: true)) && !apple(film, FilmWish(draws: true, savesPower: true)))
        // Low Power Mode leaves the network for anime, which was chosen, but only where it can take the film and the screen is large enough.
        var chosen = FilmWish(draws: true, savesPower: true, upscales: true, screen: CGSize(width: 2752, height: 2064))
        #expect(apple(film, chosen) == Shaders.canUpscaleAnime(film))
        #expect(!apple(Film(codec: .h264, width: 1920, height: 1200, bits: 10, isRedrawn: true), chosen))
        for (width, height) in [(2556, 1179), (2622, 1206), (2796, 1290), (0, 0)] {
            chosen.screen = CGSize(width: width, height: height)
            #expect(!apple(film, chosen), "\(height)")
        }
        // A smaller film gets larger there.
        chosen.screen = CGSize(width: 2556, height: 1179)
        let small = Film(codec: .h264, width: 1280, height: 720, bits: 10, isRedrawn: true)
        #expect(apple(small, chosen) == Shaders.canUpscaleAnime(small))
    }

    @Test func playlistsAreForApplesPlayer() {
        let list = Film(codec: .other, isPlaylist: true)
        #expect(apple(list, best) && apple(list, plain, .apple))
        #expect(!apple(list, best, .mpv))
        #expect(!PlayerChooser.usesApple(list, on: best, pick: .automatic, wish: FilmWish(needsMPV: true)))
        #expect(!PlayerChooser.usesApple(list, on: best, pick: .automatic, wish: FilmWish(movesSound: true)))
    }

    @Test func aPickOfMPVAlwaysWins() {
        #expect(!apple(Film(codec: .hevc, bits: 10, dolbyProfile: 8, light: .pq, atmos: true), best, .mpv))
    }
}

@Suite struct AppleBackendTests {
    /// Of a playlist, which says nothing before it is open.
    @Test func readsBitsFromWhatADecoderIsTold() {
        let hevc = Data([1] + [UInt8](repeating: 0, count: 15) + [0xFD, 0xFA, 0, 0])
        #expect(AppleBackend.bits(of: ["hvcC": hevc]) == 10)
        #expect(AppleBackend.bits(of: ["av1C": Data([0x81, 4, 0x4C, 0])]) == 10 && AppleBackend.bits(of: ["av1C": Data([0x81, 4, 0x0C, 0])]) == 8)
        #expect(AppleBackend.bits(of: ["avcC": Data([1, 110, 0, 51])]) == 10 && AppleBackend.bits(of: ["avcC": Data([1, 100, 0, 40])]) == 8)
        #expect(AppleBackend.bits(of: ["hvcC": Data([1])]) == nil && AppleBackend.bits(of: [:]) == nil)
    }

    @Test func seeksExactlyWhereItIsQuick() {
        #expect(AppleBackend.slack(from: 0, to: 600, exact: true, loaded: true) == (0, 0))
        #expect(AppleBackend.slack(from: 0, to: 600, exact: true, loaded: false) == (5, 0))
        #expect(AppleBackend.slack(from: 0, to: 600, exact: false, loaded: false) == (11, 0))
        #expect(AppleBackend.slack(from: 100, to: 96, exact: true, loaded: false, isSkip: true) == (2, 0))       // never past where it was
        #expect(AppleBackend.slack(from: 100, to: 110, exact: true, loaded: false, isSkip: true) == (5, 2))
    }

    @Test func loadsMoreAheadWhereThatCostsLittle() {
        #expect(AppleBackend.loadsAhead(speed: 1, megabits: 8, isDear: false) == 60)
        #expect(AppleBackend.loadsAhead(speed: 2, megabits: 8, isDear: false) == 120)         // gone in a minute at that speed
        #expect(AppleBackend.loadsAhead(speed: 1, megabits: 30, isDear: false) == 40)
        #expect(AppleBackend.loadsAhead(speed: 1, megabits: 90, isDear: false) == 30)         // a third of a gigabyte
        #expect(AppleBackend.loadsAhead(speed: 2, megabits: 100, isDear: false) == 30)         // not 750 megabytes
        #expect(AppleBackend.loadsAhead(speed: 2, megabits: 50, isDear: false) == 60)
        #expect(AppleBackend.loadsAhead(speed: 1, megabits: 8, isDear: true) == 30)
        #expect(AppleBackend.loadsAhead(speed: 0.5, megabits: 0, isDear: false) == 30)
    }

    @Test func namesCodecsShortly() {
        #expect(AppleBackend.codec("A_EAC3") == "EAC3")
        #expect(AppleBackend.codec("S_TEXT/ASS") == "ASS")
    }

    @Test func tellsABrokenConnectionFromABadFilm() {
        let offline = NSError(domain: NSURLErrorDomain, code: NSURLErrorNotConnectedToInternet)
        let wrapped = NSError(domain: "AVFoundationErrorDomain", code: -11800, userInfo: [NSUnderlyingErrorKey: offline])
        #expect(AppleBackend.isConnection(wrapped))
        #expect(!AppleBackend.isConnection(NSError(domain: "AVFoundationErrorDomain", code: -11828)))
        #expect(!AppleBackend.isConnection(nil))
        let name = NSError(domain: "CoreMediaErrorDomain", code: -15517)
        #expect(AppleBackend.isRefusal(NSError(domain: "AVFoundationErrorDomain", code: -11848, userInfo: [NSUnderlyingErrorKey: name])))
        #expect(!AppleBackend.isRefusal(wrapped) && !AppleBackend.isRefusal(nil))
    }
}
