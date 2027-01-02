import CoreMedia
import CoreGraphics
import CoreVideo
import Foundation
import Testing
@testable import PPlay

@Suite struct PicturePresetTests {
    /// Few enough to see at a glance, and never without the one that is on.
    @Test func aFewComeFirst() {
        #expect(PicturePreset.few(for: .film) == [.plain, .automatic, .film, .saver])
        #expect(PicturePreset.few(for: .anime, chosen: .anime) == [.plain, .automatic, .anime, .saver])
        #expect(PicturePreset.few(for: .drawn, chosen: .cinema) == [.plain, .automatic, .drawn, .saver, .cinema])
        #expect(PicturePreset.few(for: .film, chosen: .own).last == .own)
    }

    @Test func onlyThePresetIsOnTheFirstPage() {
        var look = PictureLook(preset: .film)
        #expect(!look.isPlain && look.isPlainApartFromPreset)
        look.upscales = true
        #expect(look.isPlainApartFromPreset)
        for change: (inout PictureLook) -> Void in [{ $0.reducesNoise = true }, { $0.colours.contrast = 5 }, { $0.shape = .wide }, { $0.lift = .off }] {
            var other = look
            change(&other)
            #expect(!other.isPlainApartFromPreset)
        }
    }
}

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
        #expect(PicturePlan.make(.automatic, for: film, on: tablet).luma == .ravu)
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
        #expect(PicturePlan.make(.film, for: poor, on: display).luma == .film && PicturePlan.make(.film, for: film, on: display).luma == .film)
        #expect(PicturePlan.make(.film, for: poor, on: tablet).luma == .network)
        // For anime it is closer than ArtCNN too, and only who wants it repaired gets that.
        #expect(PicturePlan.make(.anime, for: anime, on: display).shaders.filter { !$0.hasPrefix("Deband") } == ["ArtCNN_C4F16_Film.glsl"])
        #expect(PicturePlan.make(.animeRepair, for: anime, on: display).luma == .artCNN32Sharp)
        #expect(PicturePlan.make(.cinema, for: film, on: display).shaders == ["ArtCNN_C4F16_Film.glsl"])
        #expect(PicturePlan.make(.cinema, for: film, on: tablet).shaders == ["ravu-zoom-ar-r3.glsl"])
        #expect(PicturePlan.make(.saver, for: film, on: display).shaders.isEmpty)
        #expect(PicturePlan.make(.saver, for: anime, on: display).luma == .ravu)
        // It would need more memory than there is.
        #expect(PicturePlan.make(.animeRepair, for: with(film) { ($0.megabits, $0.kind) = (2, .anime) }, on: display).luma == .artCNN16Sharp)
    }

    /// It was trained for 1080p on an 11-inch iPad, which is 1.26 times as large. The others begin at 1.3 times.
    @Test func ownNetworkBeginsEarlier() {
        var small = PicturePlan.Display(width: 2420, height: 1668, speed: 0.95)
        (small.hasExtras, small.neural) = (true, 1.8)
        let anime = with(film) { $0.kind = .anime }
        #expect(PicturePlan.make(.film, for: film, on: small).luma == .film && PicturePlan.make(.anime, for: anime, on: small).luma == .film)
        #expect(PicturePlan(luma: .film).cost(film, small) <= PicturePlan.allowance(film, small, chosen: false), "from the battery too")
        #expect(PicturePlan(luma: .film).lighter.luma == .ravu)
        // It makes the colour too, so a drawing needs no shader for that, unless someone asks for one.
        #expect(PicturePlan.make(.anime, for: with(anime) { $0.megabits = 2 }, on: small).chroma == .plain)
        #expect(PicturePlan.make(.anime, for: anime, on: small, steps: PictureSteps(chroma: .bilateral)).chroma == .bilateral)
        small.width = 2240
        #expect(PicturePlan.make(.film, for: film, on: small).luma == .ravu)
        small.neural = 0
        #expect(PicturePlan.make(.film, for: film, on: small).luma == .ravu)
    }

    /// For who turned it on, PPlay's network for anime goes before all else that enlarges.
    @Test func animeGetsItsOwnNetwork() {
        var display = tablet
        (display.hasExtras, display.neural) = (true, 1.8)
        let anime = with(film) { ($0.megabits, $0.kind) = (2, .anime) }, own = Shaders.forAnime
        func make(_ preset: PicturePreset, _ source: PicturePlan.Source, _ display: PicturePlan.Display, steps: PictureSteps = PictureSteps(), on: Bool = true) -> PicturePlan {
            PicturePlan.make(preset, for: source, on: display, steps: steps, upscalesAnime: on)
        }
        let others: [PicturePlan.Source] = [film, with(anime) { $0.hdr = true }, with(anime) { ($0.width, $0.height) = (3840, 2160) },
                                            with(anime) { ($0.width, $0.height) = (2560, 1440) }]
        #expect(own == "ArtCNN_C4F16_Anime.glsl")
        for preset in PicturePreset.allCases {
            let plan = make(preset, anime, display), networks = plan.shaders.filter { Shaders.group(of: $0) == .sharper }
            #expect(networks == [own], "\(preset)")
            #expect(make(preset, anime, display, on: false) == PicturePlan.make(preset, for: anime, on: display) && !make(preset, anime, display, on: false).drawsAnime)
            // What is too much for a device goes on as with the network for films.
            #expect(plan.ladder.first?.shaders == [] && plan.ladder.contains { $0.luma == .ravu && !$0.shaders.contains(own) }, "\(preset)")
            // Whatever isn't drawn, is in HDR, in 4K or as large as the screen stays as it was.
            for other in others {
                #expect(make(preset, other, display) == make(preset, other, display, on: false), "\(preset), \(other)")
            }
        }
        // Nothing else is done where nothing else was chosen, and the rest of a preset stays.
        for preset in [PicturePreset.plain, .own] { #expect(make(preset, anime, display).ladder.map(\.shaders) == [[], ["ravu-zoom-ar-r3.glsl"], [own]]) }
        #expect(make(.animeRepair, anime, display).shaders == ["Deband strong", own])
        // A cartoon that somebody wants it for is like anime.
        #expect(make(.plain, with(anime) { $0.kind = .drawn }, display).shaders == [own])
        let steps = PictureSteps(luma: .nnedi64, chroma: .bilateral, bands: 0)
        #expect(make(.anime, anime, display, steps: steps).shaders == [own, "KrigBilateral.glsl"])
        let small = with(anime) { ($0.width, $0.height) = (1280, 720) }
        #expect(PicturePlan.make(.plain, for: small, on: display, fillsIn: true, upscalesAnime: true).shaders == [Shaders.betweenPictures, own])
        // Pictures in between never take the network away. Whether there is time for both is measured while the film plays, and they go first then.
        for (neural, fps) in [(1.0, 24.0), (1, 30), (1.8, 30)] {
            let plays = with(small) { $0.fps = fps }
            var slower = display
            slower.neural = neural
            let plan = PicturePlan.make(.plain, for: plays, on: slower, fillsIn: true, upscalesAnime: true)
            #expect(plan.shaders == [Shaders.betweenPictures, own], "\(neural), \(fps)")
            #expect(PicturePlan.make(.plain, for: plays, on: slower, upscalesAnime: true).shaders == [own])
        }
        // Low Power Mode takes away what nobody chose, and this was chosen.
        display.savesPower = true
        #expect(make(.automatic, anime, display).shaders == [own] && make(.plain, anime, display).shaders == [own])
        display.neural = 0
        #expect(make(.plain, anime, display).shaders.isEmpty, "it is made for the neural engine")
    }

    /// Each place of the slider has a name of its own, and nothing else changes with it.
    @Test func linesCanBeSofterAndBolder() {
        var display = tablet
        (display.hasExtras, display.neural) = (true, 1.8)
        let anime = with(film) { ($0.megabits, $0.kind) = (2, .anime) }
        let plans = AnimeLines.allCases.map { PicturePlan.make(.plain, for: anime, on: display, upscalesAnime: true, lines: $0) }
        #expect(Set(plans.flatMap(\.shaders)).count == 5 && plans.allSatisfy { $0.shaders.count == 1 && $0.ladder.count == plans[2].ladder.count })
        #expect(plans[2].shaders == [Shaders.forAnime] && plans[2] == PicturePlan.make(.plain, for: anime, on: display, upscalesAnime: true))
        for file in plans.flatMap(\.shaders) {
            #expect(Shaders.isThere(file) && Shaders.isForAnime(file) && Shaders.name(file) == "Upscale anime", "\(file)")
            #expect(Shaders.all().contains(file) == (file == Shaders.forAnime), "one line in the list is enough")
        }
        #expect(!Shaders.isForAnime("ArtCNN_C4F16_Film.glsl") && !Shaders.isForAnime("ArtCNN_C4F16_Anime mine.glsl"), "a viewer's own file stays in the list")
        // All of them use the same network on the neural engine, which finishes its lines in another way for each (KeptTests).
        #expect(plans.flatMap(\.shaders).allSatisfy { SMPVFrameStage.engine(for: [$0]) == "Neural engine " + ($0 as NSString).deletingPathExtension })
        #expect(Bundle.main.urls(forResourcesWithExtension: "mlmodel", subdirectory: "mpv/models")?.filter { $0.lastPathComponent.contains("C4F16_Anime") }.count == 1)
    }

    /// The iPads that people have, from the battery: how fast their graphics chip and their neural engine are.
    @Test(arguments: [(0.55, 1.0), (0.75, 1.2), (0.85, 1.2), (0.95, 1.8)]) func anIPadOnBatteryHasTimeForAnime(speed: Double, neural: Double) {
        let anime = with(film) { ($0.megabits, $0.kind) = (4, .anime) }
        for (width, height) in [(2388.0, 1668.0), (2732, 2048)] {
            let display = PicturePlan.Display(width: width, height: height, speed: speed, neural: neural, hasExtras: true)
            for preset in PicturePreset.allCases { #expect(PicturePlan.make(preset, for: anime, on: display, upscalesAnime: true).drawsAnime, "\(preset)") }
            // There is no time for twice as many pictures, so all is as without it.
            let fast = with(anime) { $0.fps = 60 }
            #expect(PicturePlan.make(.anime, for: fast, on: display, upscalesAnime: true) == PicturePlan.make(.anime, for: fast, on: display))
        }
    }

    /// The neural engine and the graphics chip each have the time for themselves, up to 30 pictures a second.
    @Test(arguments: [24000.0 / 1001, 24, 25, 30000.0 / 1001]) func anM1HasTimeForAnimeOfEveryUsualPace(fps: Double) {
        let anime = with(film) { ($0.megabits, $0.kind, $0.fps) = (4, .anime, fps) }
        func draws(speed: Double, neural: Double) -> Bool {
            PicturePlan.make(.plain, for: anime, on: .init(width: 2388, height: 1668, speed: speed, neural: neural, hasExtras: true), upscalesAnime: true).drawsAnime
        }
        #expect(draws(speed: 0.55, neural: 1))
        #expect(!draws(speed: 0.55, neural: 0.5), "the neural engine is too slow")
        #expect(!draws(speed: 0.1, neural: 1), "the graphics chip is")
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
        names.formUnion(PicturePlan(luma: .film, drawsAnime: true).shaders)
        #expect(names.contains(Shaders.forAnime) && names.subtracting(Shaders.all()).isEmpty)
    }

    @Test func aShaderIsRecognised() {
        #expect(Shaders.isShader(Data("// by me\n//!HOOK LUMA\n".utf8)))
        #expect(!Shaders.isShader(Data("<html>".utf8)))
        #expect(Shaders.name("Anime4K_Restore_CNN_M.glsl") == "Anime4K Restore CNN M")
        #expect(Shaders.name(Shaders.forAnime) == "Upscale anime" && Shaders.title(["Deband", Shaders.forAnime]) == "Upscale anime")
        #expect(PictureState.working([Shaders.forAnime]).short(isAnime: false) == "Upscale cartoon", "the name of the switch that turned it on")
        #expect(Shaders.about(Shaders.forAnime) != Shaders.about("ArtCNN_C4F16.glsl") && Shaders.group(of: Shaders.forAnime) == .sharper)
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
        for state in [PictureState.lighter([]), .lighter(["mine.glsl"]), .withoutBetweens([Shaders.forAnime]), .tooMuch] { #expect(state.easedOff && state.words != nil) }
        // The network itself does all that it can, so it isn't called lighter.
        #expect(PictureState.withoutBetweens([Shaders.forAnime]).short() == "Upscale anime")
        #expect(PictureState.withoutBetweens([Shaders.forAnime]).words == "For this film PPlay enlarges it more finely. This device can’t do more with it.")
        for state in [PictureState.plain, .leftAlone(hdr: true), .preparing([]), .working([]), .working(["mine.glsl"]), .stopped("Too warm"), .elsewhere("")] {
            #expect(!state.easedOff)
        }
    }

    /// Pictures in between give way without a word, and then nothing may say that they are made.
    @Test func doesntNamePicturesInBetweenThatGaveWay() {
        let between = Shaders.betweenPictures, network = "ArtCNN_C4F16_Film.glsl", film = PictureState.working([between, "Deband light", network])
        #expect(film.words == "For this film PPlay enlarges it more finely, smooths bands in the sky and in shadows and makes a picture between every two.")
        #expect(film.leavingOutBetweens == .working(["Deband light", network]))
        #expect(film.leavingOutBetweens.words == "For this film PPlay enlarges it more finely and smooths bands in the sky and in shadows.")
        #expect(film.leavingOutBetweens.short() == film.short())
        // Where they were all there was.
        let alone = PictureState.working([between])
        #expect(alone.short() == "Smoother motion" && alone.leavingOutBetweens.short() == nil)
        #expect(alone.leavingOutBetweens.words == "This was too much work for this device, so the film plays as it was made.")
        // It was eased off before, and stays so.
        #expect(PictureState.lighter([between, network]).leavingOutBetweens == .lighter([network]))
        for state in [PictureState.plain, .preparing([between]), .working([]), .withoutBetweens([Shaders.forAnime]), .tooMuch, .stopped("Too warm")] {
            #expect(state.leavingOutBetweens == state)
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
        #expect(!PictureLook(preset: .film, colours: .init(brightness: 5), shape: .classic, reducesNoise: true).needsMPV(isAnime: false))
        #expect(!PictureLook(preset: .own, shaders: ShaderSet.anime4K(size: 1)).needsMPV(isAnime: false))
        let own = PictureLook(preset: .own, shaders: [remembers])
        #expect(own.needsMPV(isAnime: false) && !PictureLook(preset: .film, shaders: [remembers]).needsMPV(isAnime: false))
        // PPlay's network for anime goes before it, and that is only in Apple's player. It can't take 4K.
        let before = UserDefaults.standard.object(forKey: PictureSettings.Key.anime), film = Film(codec: .h264), large = Film(codec: .hevc, width: 3840, height: 2160, bits: 10)
        defer { UserDefaults.standard.set(before, forKey: PictureSettings.Key.anime) }
        UserDefaults.standard.set(false, forKey: PictureSettings.Key.anime)
        #expect(own.needsMPV(isAnime: true))
        UserDefaults.standard.set(true, forKey: PictureSettings.Key.anime)
        #expect(!own.needsMPV(isAnime: true) && own.needsMPV(isAnime: false) && own.needsMPV(isAnime: true, film: large))
        #expect(own.needsMPV(isAnime: true, film: film) == !Shaders.canUpscaleAnime(film))
        var cartoon = own
        cartoon.upscales = true
        #expect(!cartoon.needsMPV(isAnime: false))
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
        // Max as it was kept until 27 December.
        for soft in [false, true] {
            let max = ShaderSet.anime4K(size: 3, soft: soft), old = max.map { $0.replacingOccurrences(of: "x2_VL", with: "x2_UL") }
            #expect(old != max && ShaderSet.today(old) == max && ShaderSet.today(max) == max)
            #expect(PictureLook(preset: .own, shaders: old).ownShaders == max)
            #expect(ShaderSet.today(old + ["a.glsl"]) == old + ["a.glsl"], "who put it together by hand keeps it")
        }
        #expect(Shaders.title(ShaderSet.anime4K(size: 0)) == "Anime4K Fast" && Shaders.title(["Deband"]) == "Smooth colours" && Shaders.title([]) == nil)
    }
}

/// What is drawn over Apple's player for each kind of film.
@Suite @MainActor struct FilmEffectsTests {
    private let size = CGSize(width: 2752, height: 1548)

    private func wish(_ film: Film, _ look: PictureLook, fps: Double = 24, isAnime: Bool? = nil, isDrawn: Bool? = nil, showsHDR: Bool = false, title: String? = nil, room: FilmRoom = .bright, grain: FilmGrain = .off) -> FilmEffects.Wish {
        let wishes = TrackWishes(title: title)
        wishes.learn(isAnime: isAnime, isDrawn: isDrawn)
        let effects = FilmEffects(film: film, fps: fps, megabits: 8, look: look, wishes: wishes, on: AppleSurface(frame: .init(origin: .zero, size: size)))
        effects.showsHDR = showsHDR
        return effects.wish(on: size, room: room, grain: grain)
    }

    @Test func onlyOrdinaryFilmsGetTheContrastOfTheRoom() {
        let fits = Film(codec: .h264, width: 2752, height: 1548), plain = PictureLook(preset: .plain)
        #expect(wish(fits, plain).isEmpty && wish(fits, plain, room: .dark).sizes == [[]], "it has to be drawn for that")
        #expect(wish(fits, plain, room: .dark).room == .dark && wish(Film(codec: .h264), plain, room: .dim).names == wish(Film(codec: .h264), plain).names)
        #expect(wish(Film(codec: .hevc, bits: 10, light: .pq), plain, room: .dark).isEmpty, "HDR says itself how bright it is")
        #expect(wish(fits, PictureLook(preset: .plain, lift: .natural), showsHDR: true, room: .dark).room == .dark)
        #expect(wish(fits, PictureLook(preset: .plain, lift: .release), showsHDR: true, room: .dark).room == .bright, "releases have their own")
        // The usual one draws no film that is left to Apple for want of time or power. Whoever chose another has it everywhere.
        for (preset, fps, room) in [(PicturePreset.plain, 24.0, FilmRoom.usual), (.plain, 50, .bright), (.saver, 24, .bright)] {
            let effects = FilmEffects(film: fits, fps: fps, megabits: 8, look: PictureLook(preset: preset), wishes: nil, on: AppleSurface(frame: .init(origin: .zero, size: size)))
            #expect(effects.wish(on: size, room: .usual, grain: .off).room == room && effects.wish(on: size, room: .dark, grain: .off).room == .dark)
        }
    }

    /// Whatever draws a film gets it as it is stored, and a phone stores it lying on its side.
    @Test func aTurnedVideoIsNeverDrawn() {
        let turned = Film(codec: .h264, isTurned: true), plain = PictureLook(preset: .plain), own = PictureLook(preset: .own, shaders: ["CfL_Prediction.glsl"])
        #expect(!wish(Film(codec: .h264), plain, room: .dim, grain: .fine).isEmpty)
        #expect(wish(turned, plain, room: .dim, grain: .fine).isEmpty && !wish(turned, plain, room: .dim).isLying, "nobody asked for anything")
        #expect(wish(turned, own).isEmpty && wish(turned, own).isLying && wish(turned, PictureLook(colours: .init(brightness: 30))).isLying)
    }

    @Test func onlyFilmedOnesGetGrain() {
        let fits = Film(codec: .h264, width: 2752, height: 1548), plain = PictureLook(preset: .plain)
        #expect(wish(fits, plain, grain: .fine).grain == .fine && wish(fits, plain, grain: .fine).sizes == [[]], "it has to be drawn for that")
        #expect(wish(Film(codec: .h264), plain, grain: .strong).names == wish(Film(codec: .h264), plain).names)
        #expect(wish(fits, plain, isAnime: true, grain: .fine).isEmpty && wish(fits, plain, isDrawn: true, grain: .fine).isEmpty)
        #expect(wish(Film(codec: .hevc, bits: 10, light: .pq), plain, grain: .fine).isEmpty && wish(fits, plain).grain == .off)
    }

    /// The system has more than one gamma for the same kind of film, so PPlay looks at the colours that a frame comes with.
    @Test func aDarkRoomIsWhatTheStudioSaw() throws {
        let tags = [kCVImageBufferColorPrimariesKey: kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferTransferFunctionKey: kCVImageBufferTransferFunction_ITU_R_709_2,
                    kCVImageBufferYCbCrMatrixKey: kCVImageBufferYCbCrMatrix_ITU_R_709_2] as CFDictionary
        let frames = try #require(CVImageBufferCreateColorSpaceFromAttachments(tags)?.takeRetainedValue())
        let light = try #require(CGColorSpace(name: CGColorSpace.extendedLinearDisplayP3))
        for film in try [frames, #require(CGColorSpace(name: CGColorSpace.itur_709))] {
            let own = Double(SMPVEnhancedHDR.gamma(of: film))
            #expect(own > 1.8 && own < 2.5, "\(own)")
            for grey in [0.1, 0.25, 0.5, 0.75, 1] {
                for room in [FilmRoom.dim, .dark] {
                    let from = try #require(CGColor(colorSpace: film, components: [CGFloat](repeating: pow(grey, room.gamma / own), count: 3) + [1]))
                    let shown = try #require(from.converted(to: light, intent: .relativeColorimetric, options: nil)?.components)[1]
                    #expect(abs(shown - pow(grey, room.gamma)) < 0.004, "\(grey) in a \(room) room: \(shown)")
                }
            }
        }
        // If a system shows films as the studio does by itself, the setting has nothing left to do.
        #expect(abs(SMPVEnhancedHDR.gamma(of: frames) - 1.961) < 0.02, "\(SMPVEnhancedHDR.gamma(of: frames))")
        #expect(FilmRoom.bright.gamma == 0)
    }

    @Test func onlyOrdinaryFilmsAreLiftedToHDR() throws {
        let ordinary = Film(codec: .h264), bright = Film(codec: .hevc, bits: 10, light: .pq), natural = PictureLook(preset: .plain, lift: .natural)
        #expect(wish(ordinary, natural, showsHDR: true).lift == .natural && !wish(ordinary, natural, showsHDR: true).isEmpty)
        #expect(wish(ordinary, natural).lift == .off, "this screen can't")
        #expect(wish(ordinary, PictureLook(preset: .plain, lift: .release), showsHDR: true).lift == .release)
        // What was once a choice of its own, kept from an earlier version.
        #expect(HDRLift(kept: "adaptive") == .release && HDRLift(kept: "?") == nil)
        #expect(try JSONDecoder().decode([HDRLift].self, from: Data(#"["adaptive", "strong"]"#.utf8)) == [.release, .strong])
        let left = wish(bright, natural, isAnime: true, showsHDR: true)
        #expect(left.isEmpty && left.lift == .off && left.isDrawn, "it is in HDR already")
        // What was filmed is treated with more care, also while nobody knows what it is.
        #expect(wish(ordinary, natural, isAnime: true, showsHDR: true).isDrawn && wish(ordinary, natural, isDrawn: true, showsHDR: true).isDrawn)
        #expect(!wish(ordinary, natural, showsHDR: true).isDrawn && !wish(ordinary, natural, isAnime: false, isDrawn: false, showsHDR: true).isDrawn)
        for lift in [HDRLift.natural, .strong] { #expect(lift.peak(isDrawn: false) < lift.peak(isDrawn: true)) }
        // It goes on top of shaders.
        let both = wish(ordinary, PictureLook(preset: .own, shaders: ["CfL_Prediction.glsl"], lift: .strong), showsHDR: true)
        #expect(both.lift == .strong && both.names == ["CfL_Prediction.glsl"])
    }

    /// By the title where its two versions, or those of its studio's other films, were compared, or else by whether it is anime.
    @Test func eachTitleGetsTheRecipeThatComesClosest() throws {
        let list = Data(#"[{"imdb": "tt0000007", "recipe": [2.3, 0.85, 0.02, 0.13, 4, 2.7]}, {"imdb": "tt0000008", "recipe": [2.3, 1]}, {"imdb": "tt0000009", "recipe": [2.2, 5, 0, 1, -4.5, 1]}, {"imdb": "tt0000010", "studio": true, "recipe": [2.4, 1, 0, 1, 0, 1]}]"#.utf8)
        let titles = HDRRecipe.read(list)
        #expect(titles.keys.sorted() == ["tt0000007", "tt0000010"], "the others are broken: figures missing, and white darker than grey")
        #expect(HDRRecipe.best(imdb: "tt0000007", isAnime: true, titles: titles).kind == .title)
        #expect(HDRRecipe.best(imdb: "tt0000010", isAnime: false, titles: titles).kind == .studio, "borrowed from other films of its studio")
        #expect(HDRRecipe.best(imdb: "tt0000001", isAnime: true, titles: titles) == .anime && HDRRecipe.best(imdb: nil, isAnime: false, titles: titles) == .others)
        // Its colours come as text, and are left out where some are missing.
        let whole = Data(repeating: 3, count: 6591)
        for (tints, kept) in [(whole, whole), (whole.dropLast(), nil)] as [(Data, Data?)] {
            let one = HDRRecipe.read(Data(#"[{"imdb": "tt0000007", "recipe": [2.3, 0.85, 0.02, 0.13, 4, 2.7], "tints": "\#(tints.base64EncodedString())"}]"#.utf8))
            #expect(one["tt0000007"].map { $0.tints == kept } == true)
        }
        #expect(HDRRecipe.read(Data()).isEmpty && HDRRecipe.anime.isSound && HDRRecipe.others.isSound)
        let film = Film(codec: .h264), look = PictureLook(preset: .plain, lift: .release)
        #expect(wish(film, look, isAnime: true, showsHDR: true).recipe == .anime)
        #expect(wish(film, look, isDrawn: true, showsHDR: true).recipe == .others && wish(film, look, showsHDR: true).recipe == .others)
        // The app's own list isn't in the public copy that is tested at GitHub.
        guard let own = Bundle.main.url(forResource: "HDRRecipes", withExtension: "json") else { return }
        let all = try JSONSerialization.jsonObject(with: Data(contentsOf: own)) as? [[String: Any]]
        #expect(HDRRecipe.titles.count == all?.count && !HDRRecipe.titles.isEmpty)
        let (title, recipe) = try #require(HDRRecipe.titles.first)
        #expect(wish(film, look, isAnime: true, showsHDR: true, title: title).recipe == recipe)
    }

    /// Nobody knows how bright the HDR version of a title would be that has none, so the viewer says it.
    @Test func hdrGoesAsFarAsTheViewerWants() throws {
        func near(_ one: Float, _ other: Float) -> Bool { abs(one / other - 1) < 0.01 }
        for recipe in [HDRRecipe.anime, .others] {
            #expect(recipe.with(HDRGlow()) == recipe)
            let bright = recipe.with(HDRGlow(brightness: 50)), dim = recipe.with(HDRGlow(brightness: -50))
            for tone in [Float(0.2), 0.5, 1] { #expect(near(bright.light(tone), 2 * recipe.light(tone)) && near(dim.light(tone), recipe.light(tone) / 2)) }
            let lights = recipe.with(HDRGlow(highlights: 50)), soft = recipe.with(HDRGlow(highlights: -50))
            #expect(near(lights.light(1), 2 * recipe.light(1)) && near(soft.light(1), recipe.light(1) / 2))
            #expect(abs(lights.light(0.25) / recipe.light(0.25) - 1) < 0.05, "shade stays as it was")
            for one in HDRGlow.range where one % 10 == 0 {
                for other in HDRGlow.range where other % 10 == 0 { #expect(recipe.with(HDRGlow(brightness: one, highlights: other)).isSound) }
            }
        }
        #expect(HDRLift.natural.peak(isDrawn: true, glow: HDRGlow(highlights: 50)) == 3 && HDRLift.natural.peak(isDrawn: true, glow: HDRGlow(brightness: 50)) == 2)
        let film = Film(codec: .h264), glow = HDRGlow(brightness: 20)
        let made = wish(film, PictureLook(preset: .plain, lift: .release, glow: glow), showsHDR: true)
        #expect(made.glow == glow && made.recipe == HDRRecipe.others.with(glow))
        // What was kept before there was such a thing.
        let old = Data(#"{"preset":"plain","colours":{"brightness":0,"contrast":0,"saturation":0,"gamma":0,"hue":0},"shape":"auto","reducesNoise":false,"lift":"release"}"#.utf8)
        #expect(try JSONDecoder().decode(PictureLook.self, from: old).glow == nil)
    }

    /// Titles open under the numbers of other sites too.
    @Test func whatATitleIsCalledAtIMDbIsLearnedOnce() {
        #expect(TrackWishes(title: "tt0000007").now.imdb == "tt0000007" && TrackWishes().now.imdb == nil)
        let wishes = TrackWishes(title: "kitsu:7442")
        var news = 0
        let listener = NSObject()
        wishes.tell(listener) { news += 1 }
        #expect(wishes.now.imdb == nil)
        wishes.learn(imdb: "tt0000008")
        wishes.learn(imdb: "tt0000009")
        withExtendedLifetime(listener) { #expect(wishes.now.imdb == "tt0000008" && news == 1) }
    }

    @Test func stepsAreSmoothedWhereEightBitsLeaveThem() {
        let mine = PictureLook(preset: .own, shaders: ShaderSet.anime4K(size: 2)), film = Film(codec: .h264)
        #expect(wish(film, mine).isSmooth && wish(film, PictureLook(preset: .plain, colours: .init(hue: 3))).isSmooth)
        #expect(wish(film, PictureLook(preset: .plain)).isSmooth, "enlarged that much it is drawn here")
        #expect(!wish(Film(codec: .h264, width: 2752, height: 1548), PictureLook(preset: .plain)).isSmooth, "nothing is drawn")
        #expect(wish(Film(codec: .h264, width: 2560, height: 1440), PictureLook(preset: .plain)).isSmooth, "sized here, it gets that too")
        #expect(!wish(film, PictureLook(preset: .cinema)).isSmooth, "as it was made")
        #expect(!wish(film, PictureLook(preset: .own, shaders: ["Deband"])).isSmooth, "it is done already")
        #expect(!wish(Film(codec: .hevc, bits: 10), mine).isSmooth && !wish(Film(codec: .hevc, bits: 10, light: .pq), mine).isSmooth)
    }

    @Test func onlyDrawingsAreHeld() {
        let film = Film(codec: .h264), mine = PictureLook(preset: .own, shaders: ShaderSet.anime4K(size: 3))
        #expect(wish(film, mine).isHeld && wish(film, PictureLook(preset: .plain), isAnime: true).isHeld && wish(film, PictureLook(preset: .anime)).isHeld)
        #expect(!wish(film, PictureLook(preset: .film)).isHeld && !wish(film, PictureLook(preset: .plain, reducesNoise: true)).isHeld)
        #expect(!wish(Film(codec: .hevc, bits: 10, light: .pq), mine).isHeld)
    }

    @Test func theSettingIsForAllOrdinaryFilms() {
        let before = PictureSettings.lift, look = PictureLook()
        defer { PictureSettings.lift = before }
        PictureSettings.lift = .natural
        #expect(look.lifted(savesPower: false) == .natural && look.lifted(savesPower: true) == .off)
        #expect(PictureLook(lift: .off).lifted(savesPower: false) == .off)
        #expect(PictureLook(lift: .strong).lifted(savesPower: true) == .strong)
        #expect(wish(Film(codec: .h264), look, isAnime: false, showsHDR: true).lift == .natural)
        PictureSettings.lift = .off
        #expect(look.lifted(savesPower: false) == .off)
    }

    @Test func filmsIn4KAreMadeSmallerHere() {
        let before = UserDefaults.standard.object(forKey: PictureSettings.Key.sharpHDR)
        defer { UserDefaults.standard.set(before, forKey: PictureSettings.Key.sharpHDR) }
        UserDefaults.standard.set(false, forKey: PictureSettings.Key.sharpHDR)
        func film(_ light: Film.Light, dolby: Int = 0) -> Film { Film(codec: .hevc, width: 3840, height: 2160, bits: 10, dolbyProfile: dolby, light: light) }
        for preset in [PicturePreset.plain, .automatic, .film] {
            let wish = wish(film(.sdr), PictureLook(preset: preset))
            #expect(wish.sizes == [[]] && wish.isQuiet && !wish.isLeftAlone, "\(preset)")
        }
        #expect(wish(film(.sdr), PictureLook(preset: .saver)).isEmpty)
        UserDefaults.standard.set(true, forKey: PictureSettings.Key.sharpHDR)
        // Then Apple still shows them, so nothing is drawn.
        for dolby in [0, 8] {
            #expect(wish(film(.pq, dolby: dolby), PictureLook(preset: .plain)).isEmpty)
            let effects = FilmEffects(film: film(.pq, dolby: dolby), fps: 24, megabits: 30, look: PictureLook(), wishes: nil, on: AppleSurface(frame: .init(origin: .zero, size: size)))
            #expect(effects.shrinks(to: size) && !effects.shrinks(to: CGSize(width: 3840, height: 2160)))
            UserDefaults.standard.set(false, forKey: PictureSettings.Key.sharpHDR)
            #expect(!effects.shrinks(to: size), "not for who turned it off")
            UserDefaults.standard.set(true, forKey: PictureSettings.Key.sharpHDR)
        }
    }

    /// Close to the size of the screen Apple's way is at its softest.
    @Test func filmsOfNearlyTheRightSizeAreSizedHere() {
        for (width, height) in [(2560, 1440), (2880, 1620), (4096, 2304)] {
            let film = Film(codec: .h264, width: width, height: height), wish = wish(film, PictureLook(preset: .plain))
            #expect(wish.sizes == [[]] && wish.isQuiet && !wish.isLeftAlone, "\(width)")
            #expect(self.wish(film, PictureLook(preset: .saver)).isEmpty, "\(width)")
        }
        #expect(wish(Film(codec: .h264, width: 2752, height: 1548), PictureLook(preset: .plain)).isEmpty, "it fits as it is")
        // On an iPad with 3.3 million dots: an M1 Pro and an M1 have the time for 60 pictures a second in HDR and SDR, a phone from 2020 hasn't.
        for isHDR in [true, false] {
            for speed in [1, 0.55] { #expect(FilmEffects.hasTime(fps: 60, isHDR: isHDR, dots: 3.3e6, speed: speed)) }
            #expect(!FilmEffects.hasTime(fps: 60, isHDR: isHDR, dots: 3.3e6, speed: 0.25) && !FilmEffects.hasTime(fps: 120, isHDR: isHDR, dots: 3.3e6, speed: 1))
            #expect(FilmEffects.hasTime(fps: 24, isHDR: isHDR, dots: 3.3e6, speed: 0.25))
        }
        // A screen with 5K is for an M1 Pro, one with 4K for any.
        #expect(FilmEffects.hasTime(fps: 24, isHDR: true, dots: 14.7e6, speed: 1) && !FilmEffects.hasTime(fps: 24, isHDR: true, dots: 14.7e6, speed: 0.55))
        #expect(FilmEffects.hasTime(fps: 24, isHDR: true, dots: 8.3e6, speed: 0.25))
    }

    /// Strong downscales (portrait phones and small Mac windows) stay on PPlay's downscaler down to ratio 0.08, and shader-free 50/60 fps SDR
    /// uses the lightweight YUV-to-YUV path rather than SMPVEnhancedHDR.
    @Test func strongDownscalesAndHighRateSDRAreCovered() {
        let uhd = Film(codec: .hevc, width: 3840, height: 2160, bits: 8)
        let effects = FilmEffects(film: uhd, fps: 24, megabits: 20, look: PictureLook(preset: .plain), wishes: nil, on: AppleSurface(frame: .init(origin: .zero, size: size)))
        let can = !ProcessInfo.processInfo.isLowPowerModeEnabled && !PictureDisplay.hasTelevision
        #expect(effects.shrinks(to: CGSize(width: 1178, height: 662)) == can, "iPhone portrait (0.307)")
        #expect(effects.shrinks(to: CGSize(width: 692, height: 388)) == can, "small Mac window (0.180)")
        #expect(!effects.shrinks(to: CGSize(width: 300, height: 168)), "below 0.08 floor")
        #expect(!effects.shrinks(to: CGSize(width: 3810, height: 2144)), "at native size")

        // Shader-free 60 fps 4K SDR leaves wish empty so PPSecondLayer sizes it in YUV; shaders or look effects still run through SMPVEnhancedHDR.
        let highRate = FilmEffects(film: uhd, fps: 60, megabits: 25, look: PictureLook(preset: .plain), wishes: nil, on: AppleSurface(frame: .init(origin: .zero, size: size)))
        if highRate.shrinks(to: size) {
            #expect(wish(uhd, PictureLook(preset: .plain), fps: 60, room: .usual).isEmpty)
            #expect(!wish(uhd, PictureLook(preset: .plain), fps: 60, room: .dark).isEmpty)
            #expect(!wish(uhd, PictureLook(preset: .plain), fps: 60, grain: .fine).isEmpty)
            #expect(!wish(uhd, PictureLook(preset: .plain, colours: .init(brightness: 5)), fps: 60).isEmpty)
            #expect(!wish(uhd, PictureLook(preset: .plain, reducesNoise: true), fps: 60).isEmpty)
            #expect(!wish(uhd, PictureLook(preset: .own, shaders: ["CfL_Prediction.glsl"]), fps: 60).isEmpty)
        }
    }

    @Test func filmsWithFewerBitsGetMoreOfLightsDetail() {
        func detail(_ megabits: Double, _ codec: Film.Codec = .hevc, _ light: Film.Light = .pq, width: Int = 3840) -> Double {
            FilmEffects.colourDetail(Film(codec: codec, width: width, height: width * 9 / 16, bits: 10, light: light), fps: 24, megabits: megabits)
        }
        #expect(detail(0) == 1 && detail(80) == 1, "nobody said how many, or there are many")
        #expect(abs(detail(15) - 2.3) < 0.001 && detail(50) > 1.2 && detail(50) < 1.9)
        #expect(abs(detail(5, .h264, .sdr, width: 1920) - 3) < 0.001 && detail(110, .h264, .sdr, width: 1920) == 1)
    }

    @Test func filmsInHDRBelow4KAreEnlargedHere() {
        let before = UserDefaults.standard.object(forKey: PictureSettings.Key.sharpHDR)
        defer { UserDefaults.standard.set(before, forKey: PictureSettings.Key.sharpHDR) }
        func grows(_ film: Film, fps: Double = 24, to width: Double = 2420) -> Bool {
            let size = CGSize(width: width, height: width * Double(film.height) / Double(film.width))
            return FilmEffects(film: film, fps: fps, megabits: 8, look: PictureLook(), wishes: nil, on: AppleSurface(frame: .init(origin: .zero, size: size))).enlargesHDR(to: size)
        }
        let film = Film(codec: .hevc, width: 1920, height: 804, bits: 10, light: .pq), can = SMPVFrameStage.engineSpeed > 0 && !ProcessInfo.processInfo.isLowPowerModeEnabled
        UserDefaults.standard.set(true, forKey: PictureSettings.Key.sharpHDR)
        #expect(grows(film) == can)
        #expect(!grows(film, fps: 50) && !grows(film, to: 2000))
        // What the network can't take gets larger in the plain way, and a film with as many dots as its place gets better colour.
        for (width, light, to) in [(1920, Film.Light.pq, 2420.0), (2560, .hlg, 3840), (3840, .pq, 3840), (1920, .sdr, 2420), (3840, .pq, 2420)] {
            let size = CGSize(width: to, height: to * 9 / 16), film = Film(codec: .hevc, width: width, height: width * 9 / 16, bits: 10, light: light)
            let effects = FilmEffects(film: film, fps: 24, megabits: 8, look: PictureLook(), wishes: nil, on: AppleSurface(frame: .init(origin: .zero, size: size)))
            #expect(effects.growsHDR(to: size) == (light != .sdr && to >= Double(width)) || ProcessInfo.processInfo.isLowPowerModeEnabled, "\(width) to \(to)")
        }
        #expect(!grows(Film(codec: .hevc, width: 1920, height: 804, bits: 10, light: .sdr)) && !grows(Film(codec: .hevc, width: 2560, height: 1440, bits: 10, light: .pq), to: 3840))
        UserDefaults.standard.set(false, forKey: PictureSettings.Key.sharpHDR)
        #expect(!grows(film), "not for who turned it off")
        UserDefaults.standard.removeObject(forKey: PictureSettings.Key.sharpHDR)
        #expect(grows(film) == can, "on at first")
    }

    @Test func eachKindOfFilmGetsWhatItCanHave() {
        let ordinary = Film(codec: .h264), bright = Film(codec: .hevc, width: 3840, height: 2160, bits: 10, light: .pq)
        let dolby = Film(codec: .hevc, width: 3840, height: 2160, bits: 10, dolbyProfile: 8, light: .pq), mine = ["CfL_Prediction.glsl"]
        #expect(wish(ordinary, PictureLook(preset: .film)).names.isEmpty == false)
        // As it was made, it is still enlarged better than Apple does, and one that needs no enlarging is left to Apple.
        let plain = wish(ordinary, PictureLook(preset: .plain))
        #expect(plain.sizes.prefix(2) == [[], ["ravu-zoom-ar-r3.glsl"]] && plain.isQuiet)
        #expect(plain.sizes.count == 2 || plain.sizes.count == 3 && plain.names == ["ArtCNN_C4F16_Film.glsl"] && SMPVFrameStage.engineSpeed > 0)
        #expect(!wish(ordinary, PictureLook(preset: .film)).isQuiet && !wish(ordinary, PictureLook(preset: .own, shaders: mine)).isQuiet)
        #expect(wish(Film(codec: .h264, width: 2752, height: 1548), PictureLook(preset: .plain)).isEmpty)
        #expect(wish(Film(codec: .h264, width: 2752, height: 1548), PictureLook(preset: .plain, colours: .init(hue: 3))).sizes == [[]])
        // Presets leave it alone, and what the viewer picks by hand counts.
        #expect(wish(bright, PictureLook(preset: .film)).isEmpty && wish(bright, PictureLook(preset: .film)).isLeftAlone)
        #expect(wish(bright, PictureLook(preset: .own, shaders: mine)).names == mine)
        #expect(wish(bright, PictureLook(preset: .own, shaders: ["Strong detail"])).effect == 1)
        #expect(wish(bright, PictureLook(preset: .plain, colours: .init(brightness: 5))).effect == 3)
        #expect(wish(dolby, PictureLook(preset: .plain)).isEmpty && wish(dolby, PictureLook(preset: .plain)).dolby == nil)
        #expect(wish(dolby, PictureLook(preset: .own, shaders: mine)).dolby == PictureSettings.dolby)
        #expect(wish(dolby, PictureLook(preset: .own, shaders: ["not there.glsl"])).isEmpty)
        // In HDR the noise comes off where the film is made smaller, unless something is drawn anyway.
        let quiet = wish(dolby, PictureLook(preset: .plain, reducesNoise: true))
        #expect(quiet.isEmpty == quiet.quiets && (quiet.quiets || quiet.names == [Shaders.lessNoise]))
        #expect(wish(dolby, PictureLook(preset: .own, reducesNoise: true, shaders: mine)).names == [Shaders.lessNoise] + mine)
        #expect(wish(ordinary, PictureLook(preset: .plain, reducesNoise: true)).names == [Shaders.lessNoise])
    }

    /// One switch for all anime. Where no neural engine runs the network, nothing changes with it.
    @Test func upscaleAnimeIsOnlyForAnime() {
        let keys = [PictureSettings.Key.anime, PictureSettings.Key.animeLines], before = keys.map { UserDefaults.standard.object(forKey: $0) }
        defer { for (key, value) in zip(keys, before) { UserDefaults.standard.set(value, forKey: key) } }
        UserDefaults.standard.removeObject(forKey: keys[1])
        let ordinary = Film(codec: .h264), mine = PictureLook(preset: .own, shaders: ShaderSet.anime4K(size: 1)), own = Shaders.forAnime
        let looks = [PictureLook(preset: .plain), PictureLook(preset: .automatic), mine, PictureLook(preset: .animeRepair), PictureLook(preset: .plain, reducesNoise: true)]
        let others = [Film(codec: .hevc, bits: 10, light: .pq), Film(codec: .hevc, width: 3840, height: 2160, bits: 10)]
        let unsure: [Bool?] = [nil, false]
        func all(_ film: Film, isAnime: Bool?) -> [FilmEffects.Wish] { looks.map { wish(film, $0, isAnime: isAnime) } }

        UserDefaults.standard.removeObject(forKey: PictureSettings.Key.anime)
        #expect(PictureSettings.upscalesAnime == PictureSettings.usuallyUpscalesAnime)
        UserDefaults.standard.set(false, forKey: PictureSettings.Key.anime)
        let off = all(ordinary, isAnime: true), films = unsure.map { all(ordinary, isAnime: $0) }, left = others.map { all($0, isAnime: true) }
        #expect(!off.contains { $0.sizes.joined().contains(own) })
        #expect(off[2].names == mine.shaders)

        UserDefaults.standard.set(true, forKey: PictureSettings.Key.anime)
        #expect(unsure.map { all(ordinary, isAnime: $0) } == films, "not anime, or nobody knows")
        #expect(others.map { all($0, isAnime: true) } == left, "in HDR and in 4K")
        let on = all(ordinary, isAnime: true)
        #expect(Shaders.canUpscaleAnime(ordinary) == (SMPVFrameStage.engineSpeed > 0))
        guard Shaders.canUpscaleAnime(ordinary) else {
            #expect(on == off)
            return
        }
        for index in [0, 2] { #expect(on[index].sizes == [[], ["ravu-zoom-ar-r3.glsl"], [own]] && !on[index].isQuiet && on[index].isHeld) }
        for index in [1, 3] { #expect(on[index].names.last == own && on[index].names.dropLast().allSatisfy { $0.hasPrefix("Deband") }) }
        #expect(on[4].names == [Shaders.lessNoise, own])
        // Colours only go back to their place where the network draws the film.
        #expect(on.allSatisfy(\.upscales) && !(off + films.joined() + left.joined()).contains(where: \.upscales))
        #expect(wish(ordinary, PictureLook(preset: .own, reducesNoise: true, shaders: mine.shaders), isAnime: true).names == [Shaders.lessNoise, own])
    }

    /// Nobody says of a link what it is. What is known goes before the preset.
    @Test func thePresetSaysWhatNobodyKnows() {
        let film = Film(codec: .h264), kinds: [(PicturePreset, PicturePlan.Kind)] = [(.anime, .anime), (.animeRepair, .anime), (.drawn, .drawn), (.film, .film), (.plain, .film)]
        for (preset, kind) in kinds {
            let look = PictureLook(preset: preset), wanted = PictureLook(preset: preset, upscales: true)
            #expect(look.kind(nil) == kind && look.kind(TrackWish()) == kind, "\(preset)")
            #expect(!wish(film, look).isDrawn, "as before while it is off")
            #expect(look.kind(TrackWish(isAnime: true)) == .anime && look.kind(TrackWish(isDrawn: true)) == .drawn && look.kind(TrackWish(isDrawn: false)) == .film)
            #expect(!wish(film, wanted, isAnime: false).upscales, "a film with actors")
            // One that leaves it open doesn't take the network away again.
            let on = wish(film, wanted)
            #expect(on.upscales == (preset != .film && Shaders.canUpscaleAnime(film)) && on.isDrawn == on.upscales, "\(preset)")
        }
    }

    /// Nobody knows of a cartoon whether it is drawn with lines, so it only gets the network for anime if the viewer says so for it.
    @Test func aCartoonIsUpscaledWhenItIsWanted() throws {
        let keys = [PictureSettings.Key.anime, PictureSettings.Key.animeLines], before = keys.map { UserDefaults.standard.object(forKey: $0) }
        defer { for (key, value) in zip(keys, before) { UserDefaults.standard.set(value, forKey: key) } }
        UserDefaults.standard.set(true, forKey: keys[0])
        UserDefaults.standard.removeObject(forKey: keys[1])
        let film = Film(codec: .h264), wanted = PictureLook(preset: .plain, upscales: true), plain = PictureLook(preset: .plain)
        #expect(try JSONDecoder().decode(PictureLook.self, from: JSONEncoder().encode(wanted)) == wanted && !wanted.isPlain && !wanted.needsMPV(isAnime: false))
        let usual = wish(film, plain, isAnime: false, isDrawn: true)
        #expect(!usual.sizes.joined().contains(Shaders.forAnime), "the switch for anime isn't for it")
        #expect(Shaders.canUpscaleAnime(film) == (SMPVFrameStage.engineSpeed > 0))
        guard Shaders.canUpscaleAnime(film) else {
            #expect(wish(film, wanted, isAnime: false, isDrawn: true) == usual)
            return
        }
        for on in [true, false] {
            UserDefaults.standard.set(on, forKey: keys[0])
            #expect(wish(film, wanted, isAnime: false, isDrawn: true).names == [Shaders.forAnime])
        }
        #expect(wish(film, wanted, isAnime: false, isDrawn: false).names == wish(film, plain, isAnime: false, isDrawn: false).names, "a film with actors")
        for lines in AnimeLines.allCases {
            UserDefaults.standard.set(lines.rawValue, forKey: keys[1])
            #expect(PictureSettings.animeLines == lines && wish(film, wanted, isAnime: false, isDrawn: true).names == [Shaders.forAnime(lines)])
        }
        UserDefaults.standard.set(9, forKey: keys[1])
        #expect(PictureSettings.animeLines == .natural)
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

@Suite struct ShaderTrialTests {
    private func answer(_ seconds: (Int) -> ShaderTrial.Second) -> Int? {
        var trial = ShaderTrial()
        while true {
            if case .done(let best) = trial.count(seconds(trial.size)) { return best }
        }
    }

    @Test func findsTheMostThatRunsWell() {
        #expect(answer { _ in .init(share: 0.3) } == 3)
        #expect(answer { .init(share: 0.3 * Double($0 + 1)) } == 1)
        #expect(answer { .init(share: 0.3, skipped: $0 == 3 ? 2 : 0) } == 2)
        #expect(answer { .init(gaveUp: $0 == 2) } == 1)
        #expect(answer { _ in .init(gaveUp: true) } == nil)
        #expect(answer { _ in .init(share: 2) } == nil)
    }

    @Test func theFirstPicturesAreSlowForEveryone() {
        var trial = ShaderTrial()
        for _ in 0..<2 { #expect(trial.count(.init(share: 3, skipped: 9)) == .goOn) }
        #expect(trial.count(.init(share: 0.9)) == .goOn)       // one bad second is no reason either
        for _ in 3..<7 { #expect(trial.count(.init(share: 0.2)) == .goOn) }
        #expect(trial.count(.init(share: 0.2)) == .next(1) && trial.size == 1 && trial.part == 0.25)
    }
}

@Suite struct SubtitleLookTests {
    @Test func bothWaysToHoldItHaveTheirOwnPlace() {
        var look = SubtitleLook()
        look[true].scale = 90
        look[false].up = 400
        #expect(look.upright.scale == 12 && look.sideways.scale == 1 && look.sideways.up == 100 && look.upright.up == 0)
    }

    @Test func height() {
        #expect(SubtitleLook.Place().position(isUpright: false, hasSecond: false) == 96)
        #expect(SubtitleLook.Place(up: 100).position(isUpright: false, hasSecond: false) == 16)
        #expect(SubtitleLook.Place(up: -100).position(isUpright: false, hasSecond: false) == 100)
        #expect(SubtitleLook.Place().position(isUpright: false, hasSecond: true) == 84)
        #expect(SubtitleLook.Place(up: 100).position(isUpright: true, hasSecond: false) == 96)
        for up in [-100, -25, 0, 25, 60, 100] { #expect(SubtitleLook.Place.up(for: Double(SubtitleLook.Place(up: up).rest(isUpright: false))) == up) }
    }

    @Test func theyGoToTheSideOnlySideways() {
        var look = SubtitleLook()
        look[false].side = 400
        look[true].side = 40
        #expect(look.sideways.side == 100 && look.sideways.aside(isUpright: false) == 0.25)
        #expect(look.engine(isUpright: false, hasSecond: false).side == 0.25 && look.engine(isUpright: true, hasSecond: false).side == 0)
        look[false].side = -20
        #expect(look.sideways.sideWords == "20 left" && SubtitleLook.Place().sideWords == "Middle")
    }

    @Test func theyGoAnywhereInApplesPlayer() throws {
        var place = SubtitleLook.Place(scale: 1.234)
        place.put(x: 0.912, y: 0.337, isUpright: false)
        #expect(place.x == 0.912 && place.y == 0.337 && place.side == 100 && place.up > 50)       // mpv comes as near as it can
        var look = SubtitleLook()
        look[false] = place
        let free = look.engine(isUpright: false, hasSecond: true, covered: 20, area: 0...1), mpv = look.engine(isUpright: false, hasSecond: true, covered: 20)
        #expect(free.anywhere && free.x == 0.912 && free.y == 0.337 && free.roof == 0 && free.floor == 0 && free.hasSecond && free.covered == 20)
        #expect(!mpv.anywhere && mpv.side == 0.25)
        // It is kept to the last digit, also for another way to hold the device.
        let kept = try #require(Saved.read(try JSONEncoder().encode(look), like: SubtitleLook()))
        #expect(kept == look && kept.sideways == place && !kept.upright.isFree)
        place.put(x: 7, y: -3, isUpright: true)
        #expect(place.x == 1 && place.y == 0 && place.up == 0 && place.side == 0)
        place.wide = 0.4
        place.leave()
        #expect(!place.isFree && place.wide == nil && SubtitleLook.Place(up: 3).heightWords == "+3")
    }

    @Test func anySize() {
        var look = SubtitleLook()
        look[false].scale = 8
        #expect(look.engine(isUpright: false, hasSecond: false, area: 0...1).scale == 8 && look.engine(isUpright: false, hasSecond: false).scale == 3)
        look[false].scale = 0
        #expect(look.sideways.scale == 0.1)
        for _ in 0..<60 { look[false].grow(1) }
        #expect(look.sideways.scale > 8)
        for _ in 0..<200 { look[false].grow(-1) }
        #expect(look.sideways.scale == 0.1)
    }

    /// Upright they stay in the black below the picture until someone puts them somewhere else, and get smaller where that is too little.
    @Test func betweenWhichHeights() throws {
        let phone = CGSize(width: 390, height: 844), wide = CGSize(width: 844, height: 390)
        func between(_ place: SubtitleLook.Place, _ size: CGSize) -> ClosedRange<Double>? {
            SubtitleArea.between(shape: 16 / 9, in: size, below: 34, place: place, hasSecond: false, fills: false)
        }
        #expect(between(.init(), wide) == nil && between(.init(x: 0.5, y: 0.2), wide) == 0...1 && between(.init(x: 0.5, y: 0.2), phone) == 0...1)
        let black = try #require(between(.init(), phone)), large = try #require(between(.init(scale: 5), wide))
        #expect(abs(black.lowerBound - (844 + 390 * 9 / 16) / 2 / 844) < 0.001 && black.upperBound > black.lowerBound + 0.05 && black.upperBound < 1)
        #expect(large.lowerBound == 0 && large.upperBound > 0.85 && large.upperBound < 1)
    }

    /// Like a ball that is pressed against a wall.
    @Test func nearASideTheyGetNarrowerAndHigher() {
        let screen = CGSize(width: 844, height: 390), words = [70, 40, 25, 60, 50, 75, 45, 25, 45].map { CGSize(width: $0, height: 28) }
        var last: (fit: SubtitleSpread, middle: CGPoint)?
        for step in 0...422 {
            let wanted = CGPoint(x: 422 + Double(step), y: 200)
            let fit = SubtitleSpread.of(words, breaks: [4], space: 7, middle: wanted.x, screen: screen), middle = fit.middle(near: wanted, in: screen)
            let box = fit.box(at: middle, in: screen)
            #expect(middle.x + box.width / 2 <= 844 && box.width >= fit.size.width && fit.small == 1)
            #expect(fit.lines.flatMap { $0 } == Array(words.indices))
            if let last {
                // The middle never jumps, and nothing gets wider again on the way.
                #expect(abs(middle.x - last.middle.x) <= 1.001 && middle.y == last.middle.y)
                #expect(fit.size.width <= last.fit.size.width && fit.size.height >= last.fit.size.height)
            } else { #expect(fit.lines == [[0, 1, 2, 3], [4, 5, 6, 7, 8]] && !fit.isPressed) }
            // What is kept leads back to the same place.
            let share = fit.share(of: middle, in: screen), again = fit.middle(x: wanted.x / 844, y: share.y, in: screen)
            #expect(abs(again.x - middle.x) < 0.01 && abs(again.y - middle.y) < 0.01)
            last = (fit, middle)
        }
        #expect((last?.fit.lines.count ?? 0) >= 4 && last?.fit.isPressed == true)
    }

    /// Pulled at a side they fit on one line, although the film breaks them and a corner had pressed them together.
    @Test func aPullAtASidePutsThemOnOneLine() {
        let screen = CGSize(width: 844, height: 390), words = [70, 40, 25, 60, 50, 75].map { CGSize(width: $0, height: 28) }
        let start = SubtitleSpread.of(words, breaks: [3], space: 7, middle: 60, screen: screen), at = start.middle(near: CGPoint(x: 60, y: 350), in: screen)
        #expect(start.lines.count > 2 && start.isPressed)
        let half = Double(start.box(at: at, in: screen).width) / 2, sides = (Double(at.x) - half)...(Double(at.x) + half)
        let edge = 844 - SubtitleSpread.gap(in: screen)
        var lines = start.lines.count
        for by in stride(from: 0.0, through: 1000, by: 5) {
            let next = start.stretched(from: sides, by: by, isRight: true, in: screen)
            let fit = SubtitleSpread.of(words, breaks: [3], space: 7, middle: next.middle, wide: next.wide, screen: screen)
            #expect(fit.lines.count <= lines && fit.small == 1)
            lines = fit.lines.count
            // The other side stays, and the box follows the finger to the edge of the screen.
            let box = Double(fit.box(at: CGPoint(x: next.middle, y: 200), in: screen).width)
            let left = next.middle - next.wide / 2, right = next.middle + next.wide / 2, wanted = max(next.wide, Double(fit.size.width))
            #expect(abs(left - sides.lowerBound) < 0.01)
            #expect(right <= edge + 0.01)
            #expect(abs(box - wanted) < 1)
        }
        #expect(lines == 1)
        // The left side goes the other way, and no further than words need.
        let narrow = start.stretched(from: 300...600, by: 900, isRight: false, in: screen)
        #expect(abs(narrow.middle + narrow.wide / 2 - 600) < 0.01 && abs(narrow.wide - 4.5 * 28) < 0.01)
        #expect(SubtitleSpread.of(words, breaks: [3], space: 7, middle: 422, wide: narrow.wide, screen: screen).lines.count > 2)
    }

    @Test func aWidthOfTheViewersOwn() throws {
        var look = SubtitleLook()
        look[false].widen(1, isUpright: false)
        #expect(look.sideways.wide == nil)          // only where they have been put somewhere
        look[false].put(x: 0.1, y: 1, isUpright: false)
        #expect(look.engine(isUpright: false, hasSecond: false, area: 0...1).wide == 0)
        for _ in 0..<6 { look[false].widen(1, isUpright: false) }
        let wide = try #require(look.sideways.wide), x = try #require(look.sideways.x)
        #expect(abs(wide - 0.5) < 0.001 && abs(x - 0.26) < 0.001)
        #expect(look.engine(isUpright: false, hasSecond: false, area: 0...1).wide == wide)
        #expect(try #require(Saved.read(try JSONEncoder().encode(look), like: SubtitleLook())) == look)
        // Larger letters take their width along, so they stay on one line.
        let start = look.sideways
        look[false].size(1.5, from: start)
        #expect(abs((look.sideways.wide ?? 0) - 0.75) < 0.001 && look.sideways.scale == 1.5)
        look[false].size(1, from: start)
        #expect(look.sideways == start)
        for _ in 0..<60 { look[false].widen(1, isUpright: false) }
        #expect(look.sideways.wide == 1 && look.sideways.x == 0.5)
    }

    @Test func linesThatAreTooLargeForTheScreenGetSmaller() {
        let screen = CGSize(width: 390, height: 844)
        for size in [1.0, 5, 40] {
            let fit = SubtitleSpread.of([90, 60, 120].map { CGSize(width: $0 * size, height: 28 * size) }, space: 7 * size, middle: 195, screen: screen)
            #expect(fit.size.width <= 390 && fit.size.height <= 844 && (fit.small < 1) == (size > 1))
        }
    }

    @Test func wordsThatCanGoToAnotherLine() {
        let english = SubtitleWords("That’s not an echo.\nIt’s asking."), japanese = SubtitleWords("こだま。\n誰だ")
        #expect(english.all == ["That’s", "not", "an", "echo.", "It’s", "asking."] && english.breaks == [4])
        #expect(japanese.all == ["こ", "だ", "ま。", "誰", "だ"] && japanese.breaks == [3] && japanese.space == 0)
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
        // Above the sheet with the tracks there is only room on an iPad on its side, and in a window like it.
        #expect(PlayerLayout(size: CGSize(width: 1280, height: 674), safe: .init(top: 40)).tracksLeaveSubtitles)
        let pad = PlayerLayout(size: CGSize(width: 1210, height: 834), safe: .init(bottom: 20))
        #expect(pad.tracksLeaveSubtitles && pad.covered(byDock: true, tracks: true) == 50)
        #expect(!phone.tracksLeaveSubtitles && phone.covered(byDock: true, tracks: true) == 29)
        #expect(Double(phone.covered(byDock: true, bar: .speed)) / 100 * 390 >= phone.dockTop + phone.speedGap + 58)
        #expect(pad.covered(byDock: true, bar: .speed) == pad.covered(byDock: true))
        let upright = PlayerLayout(size: CGSize(width: 834, height: 1210), safe: .init(bottom: 20))
        #expect(Double(upright.covered(byDock: true, bar: .speed)) / 100 * 1210 >= upright.dockTop + upright.speedGap + 58)
        // Whoever moves the lines in time has to see them, so they stand above all four rows of that bar.
        #expect(Double(pad.covered(byDock: true, bar: .timing)) / 100 * 834 >= pad.barGap + 230)
        #expect(Double(pad.covered(byDock: true, bar: .glow)) / 100 * 834 >= pad.dockTop + 14 + 150)
    }

    /// Decided: upright they never stand on the picture.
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

    @Test func theLettersCanDifferFromTheStyle() {
        var look = SubtitleLook()
        look.set(\.colour, to: "7CE8FF")
        look.set(\.edge, to: 3)
        look.set(\.isSlanted, to: true)
        look.set(\.opacity, to: 0.7)
        look.set(\.edgeOpacity, to: 0.4)
        look.set(\.blur, to: 2.5)
        look.set(\.shadowColour, to: "14142E")
        var engine = look.engine(isUpright: false, hasSecond: false)
        #expect(engine.textColorHex == "#7CE8FF" && engine.borderSize == 3 && engine.italic && engine.bold)
        #expect(engine.textOpacity == 0.7 && engine.borderOpacity == 0.4 && engine.blur == 2.5 && engine.backColorHex == "#14142E")
        #expect(engine.shadowOffset == 1.6 && engine.borderStyle == "outline-and-shadow" && engine.borderColorHex == "#000000")
        // Another style starts afresh, and a box takes the edge's colour.
        look.choose(.boxed)
        look.set(\.edgeColour, to: "FFFFFF")
        look.set(\.box, to: 0.5)
        engine = look.engine(isUpright: false, hasSecond: false)
        #expect(engine.textColorHex == "#FFFFFF" && engine.borderStyle == "background-box" && engine.borderSize == 0)
        #expect(engine.backColorHex == "#FFFFFF" && engine.backOpacity == 0.5 && !engine.italic)
        // The style without a shadow gets one that can be seen.
        look.choose(.bold)
        #expect(look.engine(isUpright: false, hasSecond: false).backOpacity == 0)
        look.set(\.shadow, to: 2)
        #expect(look.engine(isUpright: false, hasSecond: false).backOpacity == 0.6)
    }

    @Test func subtitlesWithALookOfTheirOwnCanTakeOurs() {
        var look = SubtitleLook()
        #expect(look.engine(isUpright: false, hasSecond: false).assOverride == "no" && !look.shapes(.styled) && look.shapes(.plain))
        #expect(SubtitleKind.styled.words(look)?.contains("height") == true)
        look.styled = .mine
        #expect(look.engine(isUpright: false, hasSecond: false).assOverride == "spoken" && look.shapes(.styled) && !look.shapes(.pictures))
        #expect(SubtitleKind.styled.words(look) == nil && SubtitleKind.pictures.words(look) != nil)
        look.styled = .plain
        #expect(look.engine(isUpright: false, hasSecond: false).assOverride == "strip")
    }

    /// From before the letters could be changed.
    @Test func anOlderLookIsStillRead() throws {
        let name = "SubtitleLookTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        let old = #"{"style":"yellow","font":"Georgia","brightness":0.5,"sideways":{"scale":1.5,"up":10},"upright":{"scale":1,"up":0}}"#
        store.set(Data(old.utf8), forKey: SubtitleSettings.key)
        var look = SubtitleSettings.look(in: store)
        #expect(look.style == .yellow && look.font == "Georgia" && look.sideways.scale == 1.5 && look.sideways.up == 10 && look.sideways.side == 0 && look.own == nil && look.styled == nil)
        look.set(\.spacing, to: 1)
        look.styled = .mine
        SubtitleSettings.keep(look, in: store)
        #expect(SubtitleSettings.look(in: store) == look)
    }

    @Test func animeCanHaveALookOfItsOwn() throws {
        let name = "SubtitleLookTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        let usual = SubtitleLook(style: .yellow, font: "Georgia")
        SubtitleSettings.keep(usual, in: store)
        // Nobody asked for one, so a change counts for all.
        #expect(!SubtitleSettings.animeDiffers(in: store, given: nil) && SubtitleSettings.look(isAnime: true, in: store, given: nil) == usual)
        // It starts as the others are, but for what people say.
        SubtitleSettings.setAnimeDiffers(true, in: store)
        var anime = SubtitleSettings.look(isAnime: true, in: store, given: nil)
        #expect(anime.styled == .mine && anime.style == .yellow && anime.font == "Georgia")
        anime.choose(.bold)
        SubtitleSettings.keep(anime, isAnime: true, in: store, given: nil)
        #expect(SubtitleSettings.look(isAnime: true, in: store, given: nil) == anime && SubtitleSettings.look(in: store) == usual)
        SubtitleSettings.setAnimeDiffers(false, in: store)
        #expect(SubtitleSettings.look(isAnime: true, in: store, given: nil) == usual)
        SubtitleSettings.setAnimeDiffers(true, in: store)
        #expect(SubtitleSettings.look(isAnime: true, in: store, given: nil) == anime)
    }

    /// Someone who builds the app for their own devices can put a look into it.
    @Test func aGivenLookForAnimeCountsUntilItIsChanged() throws {
        let name = "SubtitleLookTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        let file = #"{"style":"bold","font":"Georgia","brightness":1,"sideways":{"scale":0.924,"up":-50,"side":0},"upright":{"scale":0.924,"up":0,"side":0},"own":{"edge":2.6,"shadow":0.6},"styled":"mine"}"#
        let given = try #require(Saved.read(Data(file.utf8), like: SubtitleLook()))
        #expect(given.sideways.scale == 0.924 && given.letters.edge == 2.6 && given.letters.isBold && given.styled == .mine)
        #expect(SubtitleSettings.look(isAnime: true, in: store, given: given) == given && SubtitleSettings.look(in: store, given: given) == SubtitleLook())
        var changed = given
        changed.set(\.colour, to: "FFE45C")
        SubtitleSettings.keep(changed, isAnime: true, in: store, given: given)
        #expect(SubtitleSettings.look(isAnime: true, in: store, given: given) == changed)
        SubtitleSettings.setAnimeDiffers(false, in: store)
        #expect(SubtitleSettings.look(isAnime: true, in: store, given: given) == SubtitleLook())
    }

    @Test func aFontOfTheViewersOwn() throws {
        let bundled = try #require(Bundle.main.urls(forResourcesWithExtension: "ttf", subdirectory: nil)?.first
            ?? Bundle.main.urls(forResourcesWithExtension: "otf", subdirectory: nil)?.first)
        let family = try #require(OwnFonts.family(of: bundled))
        let file = URL.temporaryDirectory.appending(path: "Test \(UUID().uuidString).\(bundled.pathExtension)")
        try FileManager.default.copyItem(at: bundled, to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        #expect(try OwnFonts.add(from: file) == family)
        #expect(OwnFonts.families().contains(family))
        OwnFonts.delete(family)
        #expect(!OwnFonts.families().contains(family))
        let text = URL.temporaryDirectory.appending(path: "Test \(UUID().uuidString).ttf")
        try Data("no font".utf8).write(to: text)
        defer { try? FileManager.default.removeItem(at: text) }
        #expect(throws: OwnFonts.Problem.self) { try OwnFonts.add(from: text) }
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

    /// Only Apple's player can show it, so the film is read again.
    @Test func hdrMovesAnOrdinaryFilmToApplesPlayer() throws {
        final class Made { var all: [StandIn] = [] }
        let made = Made(), reader = StandInReader()
        let model = PlayerModel(item: item, mpv: { let one = StandIn(); made.all.append(one); return one }, reader: { reader }, wishes: TrackWishes())
        model.screenShowsHDR = { true }
        model.start()
        defer { model.close() }
        reader.say(.mpv)
        made.all.last?.say(.ready)
        #expect(!model.usesApple && reader.reads == 1)
        model.setPicture(PictureLook(lift: .natural))
        #expect(reader.reads == 2 && model.lift == .natural)
        // It can't play this one, and isn't asked over and over.
        reader.say(.mpv)
        made.all.last?.say(.ready)
        model.setPicture(PictureLook(lift: .strong))
        #expect(reader.reads == 2 && !model.usesApple)
    }

    @Test func applesPlayerHearsWhatKindOfFilmItIs() throws {
        let (model, _, apple, _) = try playing(Film(codec: .h264))
        defer { model.close() }
        for isAnime in [true, true, nil] { model.wishes.learn(isAnime: isAnime, isDrawn: nil) }
        #expect(apple.settingsChanges == 1)
        model.wishes.learn(isAnime: nil, isDrawn: true)
        #expect(apple.settingsChanges == 2)
    }

    @Test func thePresetForAnimeBringsTheSwitchWhereNobodyKnows() throws {
        let film = Film(codec: .h264), (model, _, _, _) = try playing(film)
        defer { model.close() }
        model.setPicture(PictureLook(preset: .film))
        #expect(!model.canUpscaleAnime)
        model.setPicture(PictureLook(preset: .anime))
        #expect(model.canUpscaleAnime == Shaders.canUpscaleAnime(film))
        model.wishes.learn(isAnime: false, isDrawn: nil)
        #expect(!model.canUpscaleAnime)
    }

    /// Or nobody could turn it on again without a preset for anime.
    @Test func theSwitchStaysWhereItWasTurnedOff() throws {
        let film = Film(codec: .h264), (model, _, _, _) = try playing(film), can = Shaders.canUpscaleAnime(film)
        defer { model.close() }
        model.setPicture(PictureLook(preset: .plain))
        #expect(!model.canUpscaleAnime, "nobody asked for it")
        model.setPicture(PictureLook(preset: .plain, upscales: true))
        #expect(model.canUpscaleAnime == can)
        model.setUpscaling(false)
        #expect(model.choices.picture.upscales == false && model.canUpscaleAnime == can)
        #expect(model.choices.picture.kind(model.wishes.now) == .film && !model.choices.picture.wantsUpscaling(isAnime: false), "it is off")
        model.setUpscaling(true)
        #expect(model.choices.picture.upscales == true && model.canUpscaleAnime == can)
        // A preset for anime brings the switch by itself.
        model.setPicture(PictureLook(preset: .anime, upscales: true))
        model.setUpscaling(false)
        #expect(model.choices.picture.upscales == nil && model.canUpscaleAnime == can)
        model.setPicture(PictureLook(preset: .film, upscales: false))
        #expect(!model.canUpscaleAnime)
    }

    /// Each size takes a quarter of the time more than the one before, so the third is too much.
    @Test @MainActor func theTestFindsTheMostThatRunsWell() async throws {
        let (model, _, apple, _) = try playing()
        defer { model.close() }
        let before = ShaderTrial.last
        defer { ShaderTrial.last = before }
        let sizes = ShaderSet.sizes.indices.map { ShaderSet.anime4K(size: $0) }
        let run = ShaderTrialRun()
        let device = Task { @MainActor in
            while !Task.isCancelled {
                if let names = apple.pictures.last?.shaders, let size = sizes.firstIndex(of: names) {
                    apple.pictureLoad = PictureLoad(milliseconds: 12 * Double(size + 1), limit: 40, skipped: 0, usesNeuralEngine: false)
                    apple.say(.pictureState(.working(names)))
                }
                try? await Task.sleep(for: .milliseconds(2))
            }
        }
        await run.run(model, soft: false, every: .milliseconds(10))
        device.cancel()
        #expect(run.state == .found(1) && ShaderTrial.last == 1)
        #expect(model.choices.picture == PictureLook(preset: .own, shaders: sizes[1]) && apple.pictures.last == model.choices.picture)
    }

    @Test @MainActor func aStoppedTestLeavesTheFilmAsItWas() async throws {
        let (model, _, apple, _) = try playing()
        defer { model.close() }
        let look = PictureLook(preset: .film), run = ShaderTrialRun()
        model.setPicture(look)
        let task = Task { @MainActor in await run.run(model, soft: true, every: .seconds(5)) }
        while apple.pictures.last?.shaders != ShaderSet.anime4K(size: 0, soft: true) { try await Task.sleep(for: .milliseconds(2)) }
        #expect(model.choices.picture == look)
        task.cancel()
        await task.value
        #expect(apple.pictures.last == look && model.choices.picture == look)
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
        #expect(rule[kCMTextMarkupAttribute_ItalicStyle as String] == nil, "the film's own slant stays")
        #expect(SubtitleStyle.allCases.allSatisfy { style in
            var look = SubtitleLook()
            look.style = style
            return look.appleRules.count == 1
        })
        look.set(\.colour, to: "00FF00")
        look.set(\.isSlanted, to: true)
        let changed = try #require(look.appleRules.first).textMarkupAttributes
        #expect(changed[kCMTextMarkupAttribute_ForegroundColorARGB as String] as? [Double] == [1, 0, 1, 0])
        #expect(changed[kCMTextMarkupAttribute_ItalicStyle as String] as? Bool == true)
    }
}

@Suite struct DolbyModeTests {
    @Test func theFilmsOwnDataStaysUntilSomeonePicksAnother() throws {
        let name = "DolbyModeTests-\(UUID().uuidString)", store = try #require(UserDefaults(suiteName: name))
        defer { store.removePersistentDomain(forName: name) }
        #expect(DolbyMode.usual == .own)
        #expect(PictureSettings.pickedDolby(in: store) == nil)
        store.set(DolbyMode.edges.rawValue, forKey: PictureSettings.Key.dolby)
        #expect(PictureSettings.pickedDolby(in: store) == .edges)
    }
}
