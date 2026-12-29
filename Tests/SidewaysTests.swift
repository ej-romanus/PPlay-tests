#if os(iOS)
import Foundation
import Testing
import UIKit
@testable import PPlay

/// Has the real mpv show subtitles to the left and right of the middle, and looks where they are.
@Suite(.serialized) @MainActor struct SidewaysTests {
    private let film = URL(filePath: #filePath).deletingLastPathComponent().appending(path: "Films/anime.mkv")

    private enum Kind: CaseIterable { case plain, plainWithColours, styled, styledAsText }

    @Test(arguments: Kind.allCases) private func mpvShowsThemWhereTheyWereMoved(kind: Kind) async throws {
        let kept = SubtitleSettings.look()
        defer { SubtitleSettings.keep(kept) }
        SubtitleSettings.keep(SubtitleLook())
        let lines = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString + ".srt")
        try Data("1\n00:00:05,000 --> 00:00:09,000\nA line\n".utf8).write(to: lines)
        defer { try? FileManager.default.removeItem(at: lines) }
        let store = try #require(UserDefaults(suiteName: "SidewaysTests-\(UUID().uuidString)"))
        let player = MPVBackend()
        let item = PlayerItem(url: film, title: "A", subtitles: [.init(url: lines, title: "Lines", language: "eng")], start: 6)
        let model = PlayerModel(item: item, mpv: { player }, wishes: TrackWishes(title: "tt1", store: store))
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
        let isStyled = kind == .styled || kind == .styledAsText
        model.selectSubtitles(isStyled ? 1 : 3)
        // mpv then draws the film itself, and we the lines over it.
        if kind == .plainWithColours { model.setPicture(PictureLook(colours: .init(brightness: 5))) }
        var look = SubtitleLook()
        if kind == .styledAsText { look.styled = .plain }
        for (side, place) in [(0, 0.5), (100, 0.75), (-100, 0.25), (0, 0.5)] {
            look[false].side = side
            model.setSubtitleLook(look)
            var found: Double?
            for _ in 0..<40 {
                try await Task.sleep(for: .milliseconds(250))
                found = try middle(of: player.view)
                if let found, abs(found - place) < 0.03 { break }
            }
            #expect(abs((found ?? -1) - place) < 0.03, "\(kind) at \(side): \(found.map { "\($0)" } ?? "nothing")")
        }
    }

    /// The middle of what is white in the lower part, or `nil` without any. The film itself is grey there.
    private func middle(of view: UIView) throws -> Double? {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let image = UIGraphicsImageRenderer(size: view.bounds.size, format: format).image { _ in view.drawHierarchy(in: view.bounds, afterScreenUpdates: false) }
        let picture = try #require(image.cgImage), (width, height) = (picture.width, picture.height)
        var dots = [UInt8](repeating: 0, count: width * height)
        let context = try #require(CGContext(data: &dots, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width,
                                             space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue))
        context.draw(picture, in: CGRect(x: 0, y: 0, width: width, height: height))
        var left = width, right = -1
        for y in (height * 7 / 10)..<height { for x in 0..<width where dots[y * width + x] > 190 { (left, right) = (min(left, x), max(right, x)) } }
        return right < left ? nil : Double(left + right) / 2 / Double(width)
    }
}
#endif
