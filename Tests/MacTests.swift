#if os(macOS)
import AppKit
import MediaPlayer
import Testing
@testable import PPlay

@Suite(.serialized) @MainActor struct MacTests {
    private func playing(_ name: String = "a") -> (PlayerModel, StandIn) {
        let player = StandIn()
        let model = PlayerModel(item: PlayerItem(url: URL(string: "https://example.com/\(name).mkv")!, title: name), mpv: { player })
        model.start()
        player.say(.ready)
        return (model, player)
    }

    @Test func theSmallWindowIsThereFromTheStart() {
        let (model, player) = playing()
        #expect(model.smallWindow == .ready)
        model.toggleSmallWindow()
        #expect(model.smallWindow == .open)
        // Another player for the same film doesn't close it.
        player.say(.handsOver)
        #expect(model.smallWindow == .open)
        model.toggleSmallWindow()
        #expect(model.smallWindow == .ready)
        model.close()
    }

    /// Its title or picture would go into the menu bar of every space, and the film would stutter meanwhile.
    @Test func theMacOnlyHearsWhetherTheFilmPlays() {
        let (model, player) = playing(), center = MPNowPlayingInfoCenter.default()
        player.say(.paused(false))
        #expect(center.playbackState == .playing)
        model.lockScreen = LockScreen(detail: "S1 E2", art: nil, onNext: {})
        player.say(.time(60, duration: 100, buffered: 80))
        #expect(MPRemoteCommandCenter.shared().nextTrackCommand.isEnabled)
        player.say(.paused(true))
        #expect(center.playbackState == .paused)
        #expect(center.nowPlayingInfo == nil)
        model.close()
        #expect(center.playbackState == .stopped)
    }

    @Test func theSmallWindowClosesWithTheFilm() {
        let (model, _) = playing()
        model.toggleSmallWindow()
        model.close()
        #expect(model.smallWindow == .ready)
    }

    @Test func aSecondFilmClosesTheFirst() {
        let now = PlayingNow.shared
        let (first, player) = playing("a"), (second, _) = playing("b")
        now.opens(first)
        first.toggleSmallWindow()
        #expect(now.isAside)
        now.opens(second)
        #expect(player.closed)
        #expect(!now.isAside)
        now.closes(first)       // its screen goes away later
        #expect(now.model === second)
        now.closes(second)
        #expect(now.model == nil)
        second.close()
    }

    @Test func theVolumeGoesToThePlayerAndIsKept() {
        let before = Volume.saved
        defer { Volume.saved = before }
        let (model, player) = playing()
        defer { model.close() }
        Volume.set(0.5, for: model)
        Fingers(model: model, levels: nil, isLocked: false).press(.louder)
        #expect(player.volumes == [0.5, 0.5625])
        #expect(Volume.saved == 0.5625)
        Volume.toggleMute(for: model)
        #expect(player.volumes.last == 0)
        Volume.toggleMute(for: model)
        #expect(player.volumes.last == 0.5625)
        Volume.set(3, for: model)
        #expect(Volume.saved == 1)
    }

    /// Unmuting after a launch that began muted.
    @Test func unmutesToSomethingThatCanBeHeard() {
        let before = Volume.saved
        defer { Volume.saved = before }
        let (model, _) = playing()
        defer { model.close() }
        Volume.set(0, for: model)
        Volume.toggleMute(for: model)
        #expect(model.choices.volume > 0)
    }

    @Test func theSmallWindowTakesTheShapeOfTheFilm() {
        let (model, player) = playing()
        defer { model.close() }
        player.say(.shape(2.4))
        #expect(model.shape == 2.4)
        let panel = SmallWindowPanel(model: model, near: nil, back: {}, close: {})
        #expect(abs(panel.frame.width / panel.frame.height - 2.4) < 0.05)
        let width = panel.frame.width
        panel.fit(4.0 / 3)
        #expect(panel.frame.width == width)
        #expect(abs(panel.frame.width / panel.frame.height - 4.0 / 3) < 0.05)
        panel.fit(0)        // nothing is known yet
        #expect(abs(panel.frame.width / panel.frame.height - 4.0 / 3) < 0.05)
    }

    @Test(arguments: [(2.39, 1200, 502), (4.0 / 3, 1067, 800), (0.56, 800, 800), (1.78, 1200, 674)])
    func theWindowTakesTheShapeOfTheFilm(shape: Double, width: Double, height: Double) {
        let space = CGRect(x: 0, y: 50, width: 1440, height: 800)
        let frame = MainWindow.frame(CGRect(x: 100, y: 100, width: 1200, height: 700), for: shape, in: space)
        #expect(frame.size == CGSize(width: width, height: height))
        #expect(space.contains(frame) && frame.minX == 100)
    }

    /// MoltenVK sets this when a covered window never showed its last picture.
    @Test func thePictureKeepsItsSize() {
        let layer = IMPVMetalLayer()
        layer.drawableSize = CGSize(width: 1920, height: 1080)
        layer.drawableSize = CGSize(width: 1, height: 1)
        #expect(layer.drawableSize == CGSize(width: 1920, height: 1080))
    }

    @Test func thePictureOnlyGrowsWhileTheWindowIsDragged() {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 200), styleMask: .borderless, backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let surface = MPVSurface(direct: nil)
        window.contentView = surface
        surface.place()
        let before = surface.metal.drawableSize
        #expect(before.width == 400 * window.backingScaleFactor)
        surface.setFrameSize(NSSize(width: 800, height: 600))
        surface.stretch()
        #expect(surface.metal.drawableSize == before)
        #expect(surface.metal.frame == CGRect(x: 0, y: 100, width: 800, height: 400))
        surface.place()
        #expect(surface.metal.frame == surface.bounds)
        #expect(surface.metal.drawableSize.height == 600 * window.backingScaleFactor)
    }

    @Test func theLicencesAreInTheApp() throws {
        let folder = try #require(Bundle.main.resourceURL).appending(path: "Licences")
        let files = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)?.compactMap { ($0 as? URL)?.lastPathComponent } ?? []
        #expect(files.contains("mpv-Copyright.txt"))
        #expect(files.contains("LGPL-3.0.txt"))
        #expect(files.count > 5)
    }

    // MARK: Files

    @Test func aFileBringsTheSubtitlesBesideIt() throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        for name in ["The.Film.mkv", "The.Film.srt", "The.Film.de.srt", "The.Film.forced.ass", "The.Film 2.srt", "Other.srt", "The.Film.txt"] {
            try Data().write(to: folder.appending(path: name))
        }
        let item = FilmFile.item(folder.appending(path: "The.Film.mkv"), start: 12)
        #expect(item.title == "The Film")
        #expect(item.start == 12)
        #expect(item.subtitles.map(\.title) == ["The.Film.de.srt", "The.Film.forced.ass", "The.Film.srt"])
        #expect(item.subtitles.map(\.language) == ["de", "", ""])
    }

    /// GitHub's Macs have no trackpad, so there the thick ones would be what everyone gets.
    @Test func listsHaveThinScrollBars() {
        #expect(ScrollBars.own(for: nil) == "WhenScrolling" && ScrollBars.own(for: "Automatic") == "WhenScrolling" && ScrollBars.own(for: "Always") == nil)
        let wish = UserDefaults(suiteName: UserDefaults.globalDomain)?.string(forKey: "AppleShowScrollBars")
        if wish != "Always" { #expect(NSScroller.preferredScrollerStyle == .overlay) }
    }

    @Test func theDockLeadsToThePages() {
        let names = DockMenu.shared.menu().items.map(\.title)
        #expect(names.suffix(3) == ["Search", "New Episodes", "Downloads"])
    }
}
#endif
