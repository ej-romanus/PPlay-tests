import Foundation
import Testing
@testable import PPlay

/// What the viewer kept has to survive an update that adds something to it, and going back to an earlier version.
@Suite(.serialized) @MainActor struct SavedDataTests {
    private let store = UserDefaults(suiteName: "SavedDataTests-\(UUID().uuidString)")!

    /// Changes what is stored, as another version of PPlay would have written it.
    private func rewrite(_ key: String, in store: UserDefaults? = nil, _ change: (inout Any) -> Void) throws {
        let store = store ?? self.store
        var stored = try JSONSerialization.jsonObject(with: try #require(store.data(forKey: key)), options: .fragmentsAllowed)
        change(&stored)
        store.set(try JSONSerialization.data(withJSONObject: stored, options: .fragmentsAllowed), forKey: key)
    }

    /// Without this name, wherever it is.
    private static func without(_ name: String, _ stored: Any) -> Any {
        if let list = stored as? [Any] { return list.map { without(name, $0) } }
        guard var object = stored as? [String: Any] else { return stored }
        object[name] = nil
        return object.mapValues { without(name, $0) }
    }

    @Test(arguments: ["hidesSubtitles", "shape", "colours", "hue", "isAdded", "kind"])
    func whatWasChosenForATitleSurvivesAnUpdate(missing: String) throws {
        var tracks = KeptTracks()
        tracks.sound = TrackLabel(language: "ja", title: "Surround")
        tracks.picture = PictureLook(preset: .anime)
        KeptTracks.keep(tracks, for: "tt1", in: store)
        try rewrite("KeptTracks") { $0 = Self.without(missing, $0) }
        #expect(KeptTracks.of("tt1", in: store) == tracks)
    }

    @Test func aChoiceFromANewerVersionCostsOnlyItself() throws {
        var tracks = KeptTracks()
        tracks.sound = TrackLabel(language: "ja", title: "Surround")
        tracks.picture = PictureLook(preset: .anime, reducesNoise: true)
        KeptTracks.keep(tracks, for: "tt1", in: store)
        KeptTracks.keep(tracks, for: "tt2", in: store)
        let text = String(decoding: try #require(store.data(forKey: "KeptTracks")), as: UTF8.self)
        store.set(Data(text.replacing("\"anime\"", with: "\"hologram\"", maxReplacements: 1).utf8), forKey: "KeptTracks")
        #expect(KeptTracks.of("tt2", in: store) == tracks)
        tracks.picture?.preset = nil
        #expect(KeptTracks.of("tt1", in: store) == tracks)
    }

    @Test func whatCannotBeMadeUpIsNot() throws {
        var tracks = KeptTracks()
        tracks.sound = TrackLabel(language: "ja", title: "Surround")
        for title in ["tt1", "tt2"] { KeptTracks.keep(tracks, for: title, in: store) }
        try rewrite("KeptTracks") {
            guard var list = $0 as? [[String: Any]] else { return }
            list[0]["tracks"] = nil
            $0 = list
        }
        #expect(KeptTracks.of("tt1", in: store) == KeptTracks(), "and not the example's")
        #expect(KeptTracks.of("tt2", in: store) == tracks)

        let one = Download(id: UUID(), title: TitleRef(type: "movie", id: "tt1", name: "A"), about: FilmAbout(title: "A"), origin: .init(source: "1", saved: ""))
        var stored = try #require(JSONSerialization.jsonObject(with: JSONEncoder().encode(one)) as? [String: Any])
        stored["origin"] = nil
        let read = try #require(Saved.read(JSONSerialization.data(withJSONObject: stored), like: Download.example, needed: Download.needed))
        #expect(read.id == one.id && read.origin.magnet == nil && read.origin.offered.isEmpty)
    }

    @Test func soundAndSubtitleSettingsSurviveAnUpdate() throws {
        let sound = SoundLook(night: true, delay: 0.25)
        SoundSettings.keep(sound, for: .wired, in: store)
        try rewrite("SoundFor.wired") { $0 = Self.without("boost", $0) }
        #expect(SoundSettings.look(for: .wired, in: store) == sound)

        var look = SubtitleLook(style: .yellow, font: "Georgia")
        look.sideways.scale = 1.4
        SubtitleSettings.keep(look, in: store)
        for missing in ["upright", "up", "brightness"] {
            try rewrite(SubtitleSettings.key) { $0 = Self.without(missing, $0) }
            #expect(SubtitleSettings.look(in: store) == look, "without \(missing)")
        }
    }

    @Test func linksOpenedLatelySurviveAnUpdate() throws {
        let links = RecentLinks(defaults: store, seal: { Seal(nil) })
        for name in ["a", "b", "c"] { _ = links.open(URL(string: "https://example.com/\(name).mkv")!) }
        try rewrite("RecentLinks") {
            guard var list = $0 as? [[String: Any]] else { return }
            for index in list.indices { list[index]["duration"] = nil }
            list[1]["url"] = 7
            $0 = list
        }
        #expect(RecentLinks(defaults: store, seal: { Seal(nil) }).links.map(\.url.lastPathComponent) == ["c.mkv", "a.mkv"], "only the damaged one is gone")
    }

    @Test func setsAndStepsSurviveAnUpdate() throws {
        let (sets, steps) = (ShaderSet.saved, PictureSettings.steps)
        defer { (ShaderSet.saved, PictureSettings.steps) = (sets, steps) }
        ShaderSet.saved = [ShaderSet(id: "1", name: "A", files: ["a.glsl"]), ShaderSet(id: "2", name: "B", files: ["b.glsl"])]
        try rewrite("ShaderSets", in: .standard) {
            guard var list = $0 as? [[String: Any]] else { return }
            list[0]["files"] = nil
            $0 = list
        }
        #expect(ShaderSet.saved.map(\.id) == ["2"])
        PictureSettings.steps = PictureSteps(luma: .anime4K, bands: 2)
        try rewrite("PictureSteps", in: .standard) { $0 = Self.without("sharpens", $0) }
        #expect(PictureSettings.steps == PictureSteps(luma: .anime4K, bands: 2))
    }
}
