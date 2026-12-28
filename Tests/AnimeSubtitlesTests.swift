#if os(iOS)
import Foundation
import Testing
import UIKit
@testable import PPlay

/// Has the real mpv show styled subtitles, and looks at the colours: only what people say may get the look for anime.
@Suite(.serialized) @MainActor struct AnimeSubtitlesTests {
    private let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/anime.mkv")
    /// Speech is red at the bottom, the opening green at the top and the sign blue in the middle.
    private let script = """
        [Script Info]
        ScriptType: v4.00+
        PlayResX: 1920
        PlayResY: 1080

        [V4+ Styles]
        Format: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
        Style: Default,Arial,90,&H000000FF,&H00000000,0,0,1,0,0,2,20,20,40,1
        Style: OP-Romaji,Arial,90,&H0000FF00,&H00000000,0,0,1,0,0,8,20,20,40,1
        Style: Signs,Arial,90,&H00FF0000,&H00000000,0,0,1,0,0,5,20,20,40,1

        [Events]
        Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
        Dialogue: 0,0:00:05.00,0:00:09.00,Default,,0,0,0,,MMMM MMMM
        Dialogue: 0,0:00:05.00,0:00:09.00,OP-Romaji,,0,0,0,,MMMM MMMM
        Dialogue: 0,0:00:05.00,0:00:09.00,Signs,,0,0,0,,MMMM MMMM

        """

    @Test func onlySpeechGetsTheLookForAnime() async throws {
        let defaults = UserDefaults.standard, keys = [SubtitleSettings.key, SubtitleSettings.animeKey, SubtitleSettings.animeDiffersKey]
        let kept = keys.map { defaults.object(forKey: $0) }
        defer { for (key, value) in zip(keys, kept) { defaults.set(value, forKey: key) } }
        SubtitleSettings.keep(SubtitleLook())
        SubtitleSettings.setAnimeDiffers(true)
        var anime = SubtitleLook(style: .bold)
        anime.styled = .mine
        anime.set(\.colour, to: "FFFF00")
        SubtitleSettings.keep(anime, isAnime: true)

        let lines = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString + ".ass")
        try Data(script.utf8).write(to: lines)
        defer { try? FileManager.default.removeItem(at: lines) }
        let player = MPVBackend(), wishes = TrackWishes(title: "tt1", store: try #require(UserDefaults(suiteName: "AnimeSubtitlesTests-\(UUID().uuidString)")))
        let item = PlayerItem(url: film, title: "A", subtitles: [.init(url: lines, title: "Lines", language: "eng")], start: 6)
        let model = PlayerModel(item: item, mpv: { player }, wishes: wishes)
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let window = try #require(scenes.first?.windows.first)
        player.view.frame = CGRect(x: 0, y: 0, width: 960, height: 540)
        window.addSubview(player.view)
        defer {
            model.close()
            player.view.removeFromSuperview()
        }
        model.start(outOfSight: false)
        let end = ContinuousClock.now + .seconds(40)
        while !(model.showing && model.phase == .ready && model.subtitles.count == 3), ContinuousClock.now < end { try await Task.sleep(for: .milliseconds(50)) }
        try #require(model.subtitles.count == 3)
        model.pause()
        model.seek(to: 6)
        model.selectSubtitles(3)
        #expect(try await colours(of: player.view, become: ["green", "blue", "red"]), "as the file has them")
        // Nobody knew that when the film began.
        wishes.learn(isAnime: true, isDrawn: nil)
        #expect(model.choices.subtitleLook == anime && model.hasAnimeSubtitles)
        #expect(try await colours(of: player.view, become: ["green", "blue", "yellow"]), "only speech changes")
        // And back, which has to bring the file's own look again.
        anime.styled = .own
        model.setSubtitleLook(anime)
        #expect(try await colours(of: player.view, become: ["green", "blue", "red"]), "as the file has them again")
        #expect(SubtitleSettings.look() == SubtitleLook(), "other films keep theirs")
    }

    private func colours(of view: UIView, become wanted: [String]) async throws -> Bool {
        var seen: [String] = []
        for _ in 0..<40 {
            try await Task.sleep(for: .milliseconds(250))
            seen = try colours(of: view)
            if seen == wanted { return true }
        }
        Issue.record("They are \(seen)")
        return false
    }

    /// What there is most of in the upper, the middle and the lower third. The film itself is grey.
    private func colours(of view: UIView) throws -> [String] {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let image = UIGraphicsImageRenderer(size: view.bounds.size, format: format).image { _ in view.drawHierarchy(in: view.bounds, afterScreenUpdates: false) }
        let picture = try #require(image.cgImage), (width, height) = (picture.width, picture.height)
        var dots = [UInt8](repeating: 0, count: width * height * 4)
        let context = try #require(CGContext(data: &dots, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                             space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        context.draw(picture, in: CGRect(x: 0, y: 0, width: width, height: height))
        return (0..<3).map { third in
            var counts: [String: Int] = [:]
            for dot in (height * third / 3 * width)..<(height * (third + 1) / 3 * width) {
                let (red, green, blue) = (dots[dot * 4] > 150, dots[dot * 4 + 1] > 150, dots[dot * 4 + 2] > 150)
                switch (red, green, blue) {
                case (true, false, false): counts["red", default: 0] += 1
                case (false, true, false): counts["green", default: 0] += 1
                case (false, false, true): counts["blue", default: 0] += 1
                case (true, true, false): counts["yellow", default: 0] += 1
                default: break
                }
            }
            return counts.filter { $0.value > 40 }.max { $0.value < $1.value }?.key ?? "none"
        }
    }
}
#endif
