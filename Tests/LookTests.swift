import CoreMedia
import Foundation
import Testing
@testable import PPlay

@Suite struct PicturePlanTests {
    private let tablet = PicturePlan.Display(width: 2752, height: 2064, speed: 0.95)
    private let film = PicturePlan.Source(width: 1920, height: 1080, megabits: 8)

    private func with(_ source: PicturePlan.Source, _ change: (inout PicturePlan.Source) -> Void) -> PicturePlan.Source {
        var source = source
        change(&source)
        return source
    }

    @Test func aFilmGetsTheNetworkWhenThereIsTimeForIt() {
        var charging = tablet
        charging.isCharging = true
        #expect(PicturePlan.make(.automatic, for: film, on: tablet).luma == .fine)
        #expect(PicturePlan.make(.automatic, for: film, on: charging).luma == .network)
        // Someone who says what it is gets more.
        #expect(PicturePlan.make(.film, for: film, on: tablet).luma == .network)
    }

    @Test func leavesAloneWhatNeedsNothing() {
        let plain = PicturePlan()
        var saving = tablet
        saving.savesPower = true
        #expect(PicturePlan.make(.film, for: with(film) { $0.hdr = true }, on: tablet) == plain)
        #expect(PicturePlan.make(.film, for: with(film) { ($0.width, $0.height) = (3840, 2160) }, on: tablet) == plain)
        #expect(PicturePlan.make(.plain, for: film, on: tablet) == plain)
        #expect(PicturePlan.make(.automatic, for: film, on: saving) == plain)
        #expect(plain.shaders.isEmpty)
    }

    @Test func animeIsRestoredAndFilmsKeepTheirColours() {
        let anime = with(film) { ($0.width, $0.height, $0.megabits, $0.kind) = (1280, 720, 1.5, .anime) }
        #expect(PicturePlan.make(.automatic, for: anime, on: tablet).chroma == .fromLuma)
        #expect(PicturePlan.make(.automatic, for: film, on: tablet).chroma == .plain)
        let restored = PicturePlan.make(.animeRepair, for: anime, on: tablet)
        #expect(restored.luma == .anime4K && restored.size == 1 && restored.bands == .strong)
        #expect(restored.shaders.contains("Anime4K_Restore_CNN_L.glsl"))
    }

    /// Over Apple's player there is time for more, and a neural engine that does it beside the drawing.
    @Test func appleGetsTheLargeNetworks() {
        var display = tablet
        (display.hasExtras, display.neural) = (true, 1.8)
        let poor = with(film) { $0.megabits = 2 }, anime = with(film) { ($0.width, $0.height, $0.megabits, $0.kind) = (1280, 720, 1.5, .anime) }
        #expect(PicturePlan.make(.film, for: poor, on: display).luma == .artCNN16Sharp)
        #expect(PicturePlan.make(.film, for: poor, on: tablet).luma == .network)
        #expect(PicturePlan.make(.anime, for: anime, on: display).luma == .artCNN32Sharp)
        #expect(PicturePlan.make(.cinema, for: film, on: display).shaders == ["ravu-zoom-ar-r3.glsl"])
        #expect(PicturePlan.make(.saver, for: film, on: display).shaders.isEmpty)
        #expect(PicturePlan.make(.saver, for: anime, on: display).luma == .ravu)
        // It would need more memory than there is.
        #expect(PicturePlan.make(.anime, for: with(film) { ($0.megabits, $0.kind) = (2, .anime) }, on: display).luma == .artCNN16Sharp)
    }

    @Test func whatIsFixedByHandStays() {
        let steps = PictureSteps(luma: .nnedi64, chroma: .bilateral, bands: 0, sharpens: true)
        #expect(PicturePlan.make(.film, for: film, on: tablet, steps: steps).shaders == ["nnedi3-nns64-win8x4.glsl", "KrigBilateral.glsl", "adaptive-sharpen.glsl"])
        #expect(PicturePlan.make(.plain, for: film, on: tablet, steps: steps).shaders.isEmpty)
        #expect(!steps.areAutomatic && PictureSteps().areAutomatic)
    }

    /// What a device that can't keep up goes through.
    @Test func everyStepIsLighterUntilNothingIsLeft() {
        let sources = [film, with(film) { ($0.width, $0.height, $0.kind) = (1280, 720, .anime) }, with(film) { ($0.width, $0.height, $0.kind) = (720, 480, .drawn) }]
        var large = tablet
        (large.hasExtras, large.neural) = (true, 1.8)
        for (source, tablet) in sources.flatMap({ [($0, tablet), ($0, large)] }) {
            for preset in PicturePreset.allCases {
                let plan = PicturePlan.make(preset, for: source, on: tablet)
                #expect(plan.lighter(by: 12).shaders.isEmpty)
                #expect(plan.ladder.first?.shaders == [] && plan.ladder.last == plan)
                for step in 0..<12 { #expect(plan.lighter(by: step + 1).cost(source, tablet) <= plan.lighter(by: step).cost(source, tablet)) }
            }
        }
    }

    /// A name that isn't in the app would silently do nothing.
    @Test func allShadersAreThere() {
        var names = Set(ShaderSet.ready.flatMap(\.files))
        for luma in PicturePlan.Luma.allCases where !luma.needsApple { names.formUnion(PicturePlan(luma: luma, keepsTexture: true, sharpens: true).shaders) }
        for chroma in PicturePlan.Chroma.allCases { names.formUnion(PicturePlan(chroma: chroma).shaders) }
        #expect(names.subtracting(Shaders.all()).isEmpty)
    }

    @Test func aShaderIsRecognised() {
        #expect(Shaders.isShader(Data("// by me\n//!HOOK LUMA\n".utf8)))
        #expect(!Shaders.isShader(Data("<html>".utf8)))
        #expect(Shaders.name("Anime4K_Restore_CNN_M.glsl") == "Anime4K Restore CNN M")
    }

    @Test func chips() {
        #expect(PicturePlan.speed(ofChip: "Apple M4 GPU") == 0.95)
        #expect(PicturePlan.speed(ofChip: "Apple A17 Pro GPU") == 0.45)
        #expect(PicturePlan.speed(ofChip: "Apple A12 GPU") == 0.2)
    }

    @Test func saysWhatItDoes() {
        #expect(PictureState.plain.words == nil)
        #expect(PictureState.working(["Deband", "FSRCNNX_x2_16-0-4-1.glsl"]).words
            == "For this film PPlay enlarges it more finely and smooths bands in the sky and in shadows.")
        #expect(PictureState.working(["mine.glsl"]).words == "Your shaders are on.")
    }

    /// Only what was left out for being much work can be kept on anyway.
    @Test func saysWhereTheDeviceEasedOff() {
        for state in [PictureState.lighter([]), .lighter(["mine.glsl"]), .tooMuch] { #expect(state.easedOff && state.words != nil) }
        for state in [PictureState.plain, .leftAlone(hdr: true), .preparing([]), .working([]), .working(["mine.glsl"]), .stopped("Too warm"), .elsewhere("")] {
            #expect(!state.easedOff)
        }
    }

    /// In mpv, for presets as well as for the viewer's own.
    @Test(arguments: [nil, ["ArtCNN_C4F32.glsl"]] as [[String]?]) func allOfItStaysForWhoWantsThat(own: [String]?) {
        let film = PPFilmFacts()
        (film.width, film.height, film.bits, film.fps, film.megabits) = (1280, 720, 8, 24, 4)
        (film.screenWidth, film.screenHeight) = (2752, 1548)
        func shaders(_ lighter: Int, easesOff: Bool) -> ([String], PictureState) {
            film.lighter = lighter
            return MPVBackend.shaders(own == nil ? .film : .own, for: film, kind: .film, own: own, steps: PictureSteps(), on: tablet, easesOff: easesOff)
        }
        let all = shaders(0, easesOff: true).0
        #expect(!all.isEmpty)
        #expect(shaders(12, easesOff: true).0 != all && shaders(12, easesOff: true).1.easedOff)
        #expect(shaders(12, easesOff: false).0 == all && shaders(12, easesOff: false).1 == .working(all))
    }
}

@Suite struct PictureLookTests {
    private let dark = Film(codec: .hevc, width: 3840, height: 2160, bits: 10, dolbyProfile: 8, light: .pq)
    private let ordinary = Film(codec: .h264, atmos: true)

    @Test func onlyAShaderThatRemembersNeedsMPV() throws {
        let remembers = try Shaders.add(Data("//!HOOK MAIN\n//!BIND HOOKED\n//!BIND kept\n//!DESC r\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n//!TEXTURE kept\n//!SIZE 8 8\n//!FORMAT rgba16f\n//!STORAGE\n".utf8), as: "test remembers.glsl")
        defer { Shaders.delete(remembers) }
        #expect(!PictureLook(preset: .film, colours: .init(brightness: 5), shape: .classic, reducesNoise: true).needsMPV)
        #expect(!PictureLook(preset: .own, shaders: ShaderSet.anime4K(size: 1)).needsMPV)
        #expect(PictureLook(preset: .own, shaders: [remembers]).needsMPV)
        #expect(!PictureLook(preset: .film, shaders: [remembers]).needsMPV)
        #expect(Shaders.problem(remembers)?.needsMPV == true && Shaders.problem("FSRCNNX_x2_16-0-4-1.glsl") == nil)
    }

    @Test func aTitleKeepsItsOwnShaders() throws {
        let look = PictureLook(preset: .own, shaders: ["a.glsl"])
        #expect(try JSONDecoder().decode(PictureLook.self, from: JSONEncoder().encode(look)) == look)
        #expect(look.ownShaders == ["a.glsl"] && PictureLook(preset: .film, shaders: ["a.glsl"]).ownShaders == nil)
        // From before there were any to keep.
        let old = Data(#"{"preset":"own","colours":{"brightness":0,"contrast":0,"saturation":0,"gamma":0,"hue":0},"shape":"auto","reducesNoise":false}"#.utf8)
        #expect(try JSONDecoder().decode(PictureLook.self, from: old) == PictureLook(preset: .own))
    }
}

@Suite(.serialized) struct ShaderLibraryTests {
    private let text = Data("//!HOOK LUMA\n//!BIND HOOKED\n//!DESC t\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n".utf8)

    @Test func addsRenamesAndDeletes() throws {
        let first = try Shaders.add(text, as: "test mine.glsl")
        defer { Shaders.delete(first) }
        #expect(try Shaders.add(text, as: "test mine.glsl") == first)
        let other = try Shaders.add(text + Data("// 2".utf8), as: "test mine.glsl")
        #expect(other == "test mine 2.glsl" && Shaders.isOwn(other) && !Shaders.isOwn("CfL_Prediction.glsl"))
        #expect(throws: Shaders.Problem.nameTaken) { try Shaders.rename(other, to: "test mine") }
        let next = try Shaders.rename(other, to: "test other")
        #expect(Shaders.isThere(next) && !Shaders.isThere(other) && Shaders.group(of: next) == .yours)
        Shaders.delete(next)
        #expect(!Shaders.isThere(next))
        // The app's own stay.
        Shaders.delete("CfL_Prediction.glsl")
        #expect(Shaders.isThere("CfL_Prediction.glsl"))
        #expect(throws: Shaders.Problem.notShader) { try Shaders.add(Data("<html>".utf8), as: "a.glsl") }
    }

    @Test func aPageOnGitHubLeadsToItsFile() {
        #expect(Shaders.link(from: "https://github.com/a/b/blob/main/x/y.glsl")?.absoluteString == "https://raw.githubusercontent.com/a/b/main/x/y.glsl")
        #expect(Shaders.link(from: "https://example.com/y.glsl")?.absoluteString == "https://example.com/y.glsl")
        #expect(Shaders.link(from: "hello") == nil)
    }

    @Test func lighterFormsAreTheSameShaders() {
        #expect(ShaderSet.ladder(ShaderSet.anime4K(size: 2, soft: true)).count == 3)
        #expect(ShaderSet.ladder(["ArtCNN_C4F32_DS.glsl", "a.glsl"]) == [["ArtCNN_C4F16_DS.glsl", "a.glsl"], ["ArtCNN_C4F32_DS.glsl", "a.glsl"]])
        #expect(ShaderSet.ladder(["a.glsl"]) == [["a.glsl"]])
        #expect(Shaders.title(ShaderSet.anime4K(size: 0)) == "Anime4K Fast" && Shaders.title(["Deband"]) == "Smooth colours" && Shaders.title([]) == nil)
    }
}

/// What is drawn over Apple's player for each kind of film.
@Suite @MainActor struct FilmEffectsTests {
    private let size = CGSize(width: 2752, height: 1548)

    private func wish(_ film: Film, _ look: PictureLook) -> FilmEffects.Wish {
        FilmEffects(film: film, fps: 24, megabits: 8, look: look, wishes: nil, on: AppleSurface(frame: .init(origin: .zero, size: size))).wish(on: size)
    }

    @Test func eachKindOfFilmGetsWhatItCanHave() {
        let ordinary = Film(codec: .h264), bright = Film(codec: .hevc, width: 3840, height: 2160, bits: 10, light: .pq)
        let dolby = Film(codec: .hevc, width: 3840, height: 2160, bits: 10, dolbyProfile: 8, light: .pq), mine = ["CfL_Prediction.glsl"]
        #expect(wish(ordinary, PictureLook(preset: .film)).names.isEmpty == false)
        #expect(wish(ordinary, PictureLook(preset: .plain, colours: .init(hue: 3))).sizes == [[]])
        // Presets leave it alone, and what the viewer picks by hand counts.
        #expect(wish(bright, PictureLook(preset: .film)).isEmpty && wish(bright, PictureLook(preset: .film)).isLeftAlone)
        #expect(wish(bright, PictureLook(preset: .own, shaders: mine)).names == mine)
        #expect(wish(bright, PictureLook(preset: .own, shaders: ["Strong detail"])).effect == 1)
        #expect(wish(bright, PictureLook(preset: .plain, colours: .init(brightness: 5))).effect == 3)
        #expect(wish(dolby, PictureLook(preset: .plain)).isEmpty && wish(dolby, PictureLook(preset: .plain)).dolby == nil)
        #expect(wish(dolby, PictureLook(preset: .own, shaders: mine)).dolby == PictureSettings.dolby)
        #expect(wish(dolby, PictureLook(preset: .own, shaders: ["not there.glsl"])).isEmpty)
        #expect(wish(dolby, PictureLook(preset: .plain, reducesNoise: true)).names == ["Anime4K_Denoise_Bilateral_Mode.glsl"])
    }
}

@Suite struct SoundLookTests {
    @Test func stepsLeaveNoCrumbs() {
        var look = SoundLook()
        for _ in 0..<3 { look.delay(by: 0.05) }
        #expect(look.delay == 0.15)
        for _ in 0..<3 { look.delay(by: -0.05) }
        #expect(look.delay == 0 && !look.changesSound)
        for _ in 0..<50 { look.delay(by: -0.05) }
        #expect(look.delay == -1)
        for _ in 0..<20 { look.boost(by: 0.1) }
        #expect(look.boost == 1 && look.engine.boost == 2)
    }

    @Test func eachOutputKeepsItsOwn() throws {
        let name = "SoundLookTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        SoundSettings.keep(SoundLook(night: true, delay: 0.2), for: .bluetooth, in: store)
        #expect(SoundSettings.look(for: .bluetooth, in: store) == SoundLook(night: true, delay: 0.2))
        #expect(SoundSettings.look(for: .speakers, in: store) == SoundLook())
        #expect(SoundLook().spatial && !SoundLook().changesSound)
    }

    #if os(iOS)
    @Test func outputs() {
        #expect(SoundOutput.of(.bluetoothA2DP) == .bluetooth && SoundOutput.of(.headphones) == .wired)
        #expect(SoundOutput.of(.HDMI) == .screen && SoundOutput.of(.builtInSpeaker) == .speakers && SoundOutput.of(nil) == .speakers)
    }
    #endif
}

@Suite struct SubtitleLookTests {
    @Test func bothWaysToHoldItHaveTheirOwnPlace() {
        var look = SubtitleLook()
        look[true].scale = 9
        look[false].up = 400
        #expect(look.upright.scale == 3 && look.sideways.scale == 1 && look.sideways.up == 100 && look.upright.up == 0)
    }

    @Test func height() {
        #expect(SubtitleLook.Place().position(isUpright: false, hasSecond: false) == 96)
        #expect(SubtitleLook.Place(up: 100).position(isUpright: false, hasSecond: false) == 16)
        #expect(SubtitleLook.Place(up: -100).position(isUpright: false, hasSecond: false) == 100)
        #expect(SubtitleLook.Place().position(isUpright: false, hasSecond: true) == 84)
        #expect(SubtitleLook.Place(up: 100).position(isUpright: true, hasSecond: false) == 96)
        for up in [-100, -25, 0, 25, 60, 100] { #expect(SubtitleLook.Place.up(for: Double(SubtitleLook.Place(up: up).rest(isUpright: false))) == up) }
    }

    /// Nobody can read what is behind the timeline.
    @Test func standsAboveTheControls() {
        let usual = SubtitleLook.Place(), high = SubtitleLook.Place(up: 60)
        #expect(usual.position(isUpright: false, hasSecond: false, covered: 29) == 71)
        #expect(usual.position(isUpright: false, hasSecond: true, covered: 29) == 59 && usual.rest(isUpright: false, covered: 29) == 71)
        #expect(high.rest(isUpright: false, covered: 29) == high.rest(isUpright: false))        // it is above them already
        #expect(usual.rest(isUpright: true, covered: 29) == 96)      // there they are above the dock from the start
        let phone = PlayerLayout(size: CGSize(width: 844, height: 390), safe: .init(bottom: 21))
        #expect(phone.covered(byDock: false) == 0 && phone.covered(byDock: true) == 29)
        #expect(phone.covered(byDock: true, card: .pill) == 46 && phone.covered(byDock: false, card: .box) == 50)
        #expect(PlayerLayout(size: .zero).covered(byDock: true) == 0)
    }

    /// EJ's decision: upright they never stand on the picture.
    @Test(arguments: [4.0 / 3, 16.0 / 9, 2.39], [1.0, 1.5])
    func uprightTheHighestIsStillBelowThePicture(shape: Double, scale: Double) {
        let size = CGSize(width: 390, height: 844), picture = size.width / shape
        for hasSecond in [false, true] {
            var last = -Double.infinity
            for up in stride(from: 100, through: -100, by: -20) {
                let area = SubtitleArea.canvas(shape: shape, in: size, below: 34, place: .init(scale: scale, up: up), hasSecond: hasSecond, fills: false)
                let place = SubtitleLook.Place(scale: scale, up: up)
                let lowest = area.minY + area.height * Double(place.position(isUpright: true, hasSecond: hasSecond)) / 100 - picture * 28 / 720
                #expect(lowest - 2 * picture * 52 / 720 * scale > size.height / 2 + picture / 2)
                #expect(area.maxY >= last && area.maxY <= size.height)
                last = area.maxY
            }
        }
    }

    @Test func kinds() {
        #expect(SubtitleKind.of("ass") == .styled && SubtitleKind.of("S_TEXT/ASS") == .styled)
        #expect(SubtitleKind.of("hdmv_pgs_subtitle") == .pictures && SubtitleKind.of("S_VOBSUB") == .pictures && SubtitleKind.of("sup") == .pictures)
        #expect(SubtitleKind.of("subrip") == .plain && SubtitleKind.of("srt") == .plain && SubtitleKind.of("") == .plain)
    }

    @Test func theSecondLanguageIsKeptForTheTitle() throws {
        let name = "SubtitleLookTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        let english = TrackLabel(language: "eng", title: ""), french = TrackLabel(language: "fre", title: "")
        let wishes = TrackWishes(title: "tt1", store: store)
        #expect(wishes.now.second(among: [english, french], first: 0) == nil)
        wishes.keep(second: french)
        #expect(wishes.now.second(among: [english, french], first: 0) == 1)
        #expect(wishes.now.second(among: [english, french], first: 1) == nil)       // it is the first already
        #expect(wishes.now.second(among: [english, french], first: nil) == nil)
    }

    /// From before there was a look to keep.
    @Test func olderChoicesStillCount() throws {
        let old = Data(#"[{"title":"tt1","tracks":{"hidesSubtitles":true}}]"#.utf8)
        let name = "SubtitleLookTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        store.set(old, forKey: "KeptTracks")
        #expect(KeptTracks.of("tt1", in: store).hidesSubtitles)
    }
}

/// Which player has the film when the viewer changes its picture or sound.
@Suite @MainActor struct LookInPlayerTests {
    private let item = PlayerItem(url: URL(string: "https://example.com/a.mkv")!, title: "A")

    /// A film that Apple's player got.
    private func playing(_ film: Film = Film(codec: .hevc, dolbyProfile: 8, light: .pq), kept: PictureLook? = nil)
        throws -> (model: PlayerModel, made: () -> [StandIn], apple: StandIn, reader: StandInReader) {
        let store = try #require(UserDefaults(suiteName: "LookInPlayerTests-\(UUID().uuidString)"))
        let wishes = TrackWishes(title: "tt1", store: store)
        if let kept { wishes.keep(picture: kept) }
        final class Made { var all: [StandIn] = [] }
        let made = Made(), reader = StandInReader(), apple = StandIn()
        apple.film = film
        let model = PlayerModel(item: item, mpv: { let one = StandIn(); made.all.append(one); return one }, reader: { reader }, wishes: wishes)
        model.start()
        reader.say(.apple(apple))
        if model.usesApple { apple.say(.ready) }
        return (model, { made.all }, apple, reader)
    }

    @Test func aLookStaysInApplesPlayer() throws {
        let (model, _, apple, _) = try playing()
        defer { model.close() }
        for look in [PictureLook(preset: .film), PictureLook(colours: .init(brightness: 10)), PictureLook(shape: .classic, reducesNoise: true),
                     PictureLook(preset: .own, shaders: ["CfL_Prediction.glsl"])] {
            model.setPicture(look)
            #expect(model.usesApple && !apple.closed && apple.pictures.last == look)
        }
    }

    @Test func aShaderThatRemembersMovesTheFilmToMPVAndBack() throws {
        let remembers = try Shaders.add(Data("//!HOOK MAIN\n//!BIND HOOKED\n//!DESC r\nvec4 hook() { return HOOKED_tex(HOOKED_pos); }\n//!TEXTURE kept\n//!SIZE 8 8\n//!FORMAT rgba16f\n//!STORAGE\n".utf8), as: "test moves.glsl")
        defer { Shaders.delete(remembers) }
        let (model, made, apple, reader) = try playing()
        defer { model.close() }
        model.setPicture(PictureLook(preset: .own, shaders: [remembers]))
        #expect(!model.usesApple && apple.closed && model.notice != nil)
        #expect(made().last?.opened.last?.choices.picture.shaders == [remembers])
        #expect(reader.reads == 1)
        made().last?.say(.ready)
        model.setPicture(PictureLook())
        #expect(reader.reads == 2)       // so Apple's player can get it again
    }

    @Test func whatWasKeptCountsFromTheStart() throws {
        let (model, _, apple, _) = try playing(kept: PictureLook(shape: .classic))
        defer { model.close() }
        #expect(model.usesApple && apple.opened.last?.choices.picture.shape == .classic)
    }

    @Test func onlySoundThatAppleCannotPlayMovesIt() throws {
        let output = SoundOutput.current, before = SoundSettings.look(for: output)
        defer { SoundSettings.keep(before, for: output) }
        let (model, made, apple, _) = try playing()
        defer { model.close() }
        model.setSound(SoundLook(night: true))
        #expect(model.usesApple && apple.sounds.last == SoundLook(night: true))
        apple.playsSound = false
        model.setSound(SoundLook(delay: 0.1))
        #expect(!model.usesApple && made().last?.opened.last?.choices.sound.delay == 0.1)
    }

    @Test func subtitlesOffEndsTheSecondLanguageToo() throws {
        let (model, _, apple, _) = try playing()
        defer { model.close() }
        apple.say(.tracks(audio: [], subtitles: [PlayerTrack(id: 1, name: "a", selected: true), PlayerTrack(id: 2, name: "b", selected: false)]))
        model.selectSecondSubtitles(2)
        #expect(apple.seconds == [2] && model.choices.secondSubtitles == 2)
        model.selectSubtitles(0)
        #expect(model.choices.secondSubtitles == 0)
    }

    @Test func thePlayerHearsOfTheControlsOnce() throws {
        let (model, _, apple, _) = try playing()
        defer { model.close() }
        for part in [29, 29, 0] { model.setCovered(part) }
        #expect(apple.covers == [29, 0] && model.choices.covered == 0)
    }

    @Test func aLinkHasToBeOne() throws {
        let (model, _, apple, _) = try playing()
        defer { model.close() }
        #expect(!model.addSubtitles(at: "hello") && !model.addSubtitles(at: "file:///etc/hosts"))
        #expect(model.addSubtitles(at: " https://example.com/My%20film.srt "))
        #expect(apple.addedSubtitles == ["My film"])
    }

    @Test func appleDrawsTheChosenLookToo() throws {
        var look = SubtitleLook()
        look.style = .yellow
        look.sideways.scale = 1.4
        look.font = "Georgia"
        let rule = try #require(look.appleRules.first).textMarkupAttributes
        #expect(rule[kCMTextMarkupAttribute_ForegroundColorARGB as String] as? [Double] == [1, 1, 228.0 / 255, 92.0 / 255])
        #expect(rule[kCMTextMarkupAttribute_BaseFontSizePercentageRelativeToVideoHeight as String] as? Double == 7)
        #expect(rule[kCMTextMarkupAttribute_FontFamilyName as String] as? String == "Georgia")
        #expect(SubtitleStyle.allCases.allSatisfy { style in
            var look = SubtitleLook()
            look.style = style
            return look.appleRules.count == 1
        })
    }
}
