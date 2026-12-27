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

    @Test func ordinaryFilmsUseMPV() {
        #expect(!apple(Film(codec: .h264), best))
        #expect(!apple(Film(codec: .hevc, bits: 10), best))
        #expect(apple(Film(codec: .h264), best, .apple))
    }

    /// As in StremioMPV. It costs less power there, and only what is enlarged a lot looks better in mpv.
    @Test func ordinaryFilmsUseApplesPlayerWhereItLooksAsGood() {
        let full = Film(codec: .h264), large = Film(codec: .hevc, width: 3840, height: 2160, bits: 10)
        let tablet = FilmWish(width: 2752, height: 2064), phone = FilmWish(width: 2556, height: 1179)
        func apple(_ film: Film, _ wish: FilmWish, _ pick: PlayerPick = .automatic) -> Bool { PlayerChooser.usesApple(film, on: best, pick: pick, wish: wish) }
        #expect(apple(full, phone) && !apple(full, tablet) && apple(large, tablet))
        #expect(apple(full, FilmWish(width: 2420, height: 1668)), "an 11-inch iPad hardly enlarges it")
        var wish = tablet
        wish.draws = true
        #expect(apple(full, wish), "its shaders are drawn over Apple's player")
        #expect(!apple(full, wish, .mpv))
        wish.needsMPV = true
        #expect(!apple(full, wish))
        #expect(!apple(large, wish))
        #expect(apple(full, wish, .apple))
        wish = tablet
        wish.savesPower = true
        #expect(apple(full, wish))
        // Nobody can show it as HDR here, so mpv turns it into an ordinary picture.
        #expect(!PlayerChooser.usesApple(Film(codec: .hevc, width: 3840, height: 2160, bits: 10, light: .pq), on: plain, pick: .automatic, wish: tablet))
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

    /// It costs power and a little of the picture, so it isn't for everybody.
    @Test func storesPicturesAgainForWhoWantsApplesPlayer() {
        let film = Film(codec: .other, isRedrawn: true)
        #expect(apple(film, best, .apple))
        #expect(!apple(film, best))
        #expect(!apple(film, best, .mpv))
        #expect(!PlayerChooser.usesApple(film, on: best, pick: .automatic, wish: FilmWish(savesPower: true)))
    }

    /// Anime in ten bits of H.264, with Anime4K.
    @Test func storesPicturesAgainWhereShadersAreDrawnOverThem() {
        func apple(_ film: Film, _ wish: FilmWish, _ pick: PlayerPick = .automatic) -> Bool { PlayerChooser.usesApple(film, on: best, pick: pick, wish: wish) }
        let film = Film(codec: .h264, bits: 10, isRedrawn: true), wish = FilmWish(width: 2420, height: 1668, draws: true)
        #expect(apple(film, wish))
        #expect(!apple(film, wish, .mpv))
        #expect(!apple(Film(codec: .other, width: 3840, height: 2160, isRedrawn: true), wish), "4K is too much for some devices")
        #expect(!apple(Film(codec: .other, light: .pq, isRedrawn: true), wish))
        #expect(!apple(film, FilmWish(draws: true, needsMPV: true)) && !apple(film, FilmWish(draws: true, savesPower: true)))
    }

    @Test func playlistsAreForApplesPlayer() {
        let list = Film(codec: .other, isPlaylist: true)
        #expect(apple(list, best) && apple(list, plain, .apple))
        #expect(!apple(list, best, .mpv))
        #expect(!PlayerChooser.usesApple(list, on: best, pick: .automatic, wish: FilmWish(needsMPV: true)))
    }

    @Test func aPickOfMPVAlwaysWins() {
        #expect(!apple(Film(codec: .hevc, bits: 10, dolbyProfile: 8, light: .pq, atmos: true), best, .mpv))
    }
}

@Suite struct AppleBackendTests {
    @Test func seeksExactlyWhereItIsQuick() {
        #expect(AppleBackend.slack(from: 0, to: 600, exact: true, loaded: true) == 0)
        #expect(AppleBackend.slack(from: 0, to: 600, exact: true, loaded: false) == 5)
        #expect(AppleBackend.slack(from: 0, to: 600, exact: false, loaded: false) == 10)
        #expect(AppleBackend.slack(from: 100, to: 96, exact: true, loaded: false) == 2)       // never past where it was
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
