#if os(macOS)
import Foundation
import Testing
@testable import PPlay

@MainActor struct MacUpdatesTests {
    @Test func aNewVersionWaitsForARestart() {
        let updates = MacUpdates()
        #expect(updates.ready == nil)
        updates.restart()
        var restarts = 0
        updates.wait(for: "900") { restarts += 1 }
        #expect(updates.ready == "900" && restarts == 0)
        // Saving can take a moment or go wrong, and then the viewer asks again.
        updates.restart()
        updates.restart()
        #expect(restarts == 2)
    }

    @Test func anAppThatWasNeverMovedIsHidden() {
        #expect(MacUpdates.isHidden("/private/var/folders/x/T/AppTranslocation/1A2B/d/PPlay.app"))
        #expect(!MacUpdates.isHidden("/Applications/PPlay.app") && !MacUpdates.isHidden())
    }

    @Test func itOnlyRestartsWhenNobodyNotices() {
        #expect(QuietMoment.isQuiet(.init(idle: 11 * 60)))
        #expect(!QuietMoment.isQuiet(.init(idle: 9 * 60)))
        #expect(!QuietMoment.isQuiet(.init(isBusy: true, idle: 10 * 3600)))
        // Longer while PPlay is what they look at.
        #expect(!QuietMoment.isQuiet(.init(isInFront: true, idle: 11 * 60)))
        #expect(QuietMoment.isQuiet(.init(isInFront: true, idle: 31 * 60)))
    }

    @Test func aQuietRestartStaysBehind() throws {
        let defaults = try #require(UserDefaults(suiteName: "MacUpdatesTests \(UUID())")), now = Date()
        #expect(!QuietMoment.cameQuietly(defaults, now: now))
        QuietMoment.leave(defaults, isInFront: false, now: now)
        #expect(QuietMoment.cameQuietly(defaults, now: now + 10))
        // Once only, and not when it was opened by hand much later.
        #expect(!QuietMoment.cameQuietly(defaults, now: now + 11))
        QuietMoment.leave(defaults, isInFront: false, now: now)
        #expect(!QuietMoment.cameQuietly(defaults, now: now + 3600))
        QuietMoment.leave(defaults, isInFront: true, now: now)
        #expect(!QuietMoment.cameQuietly(defaults, now: now + 1))
    }

    @Test func theDockShowsWhatRuns() {
        func download(_ bytes: Int64, of size: Int64?, _ state: Download.State = .running) -> Download {
            var download = Download.example
            (download.bytes, download.size, download.state) = (bytes, size, state)
            return download
        }
        #expect(DockProgress.share(of: [download(30, of: 100), download(30, of: 300)]) == 0.15)
        #expect(DockProgress.share(of: [download(30, of: 100), download(5, of: nil), download(0, of: 900, .paused)]) == 0.3)
        #expect(DockProgress.share(of: [download(30, of: 100, .done), download(5, of: nil)]) == nil)
        #expect(DockProgress.share(of: []) == nil)
    }

    /// Without these no version could ever be replaced, and nobody would notice before the next one.
    @Test func theAppKnowsWhereToLookAndWhomToTrust() throws {
        let info = try #require(Bundle.main.infoDictionary)
        let feed = try #require((info["SUFeedURL"] as? String).flatMap { URL(string: $0) })
        #expect(feed.scheme == "https" && feed.lastPathComponent == "appcast.xml")
        #expect((info["SUPublicEDKey"] as? String).flatMap { Data(base64Encoded: $0) }?.count == 32)
        #expect(info["SUEnableAutomaticChecks"] as? Bool == true && info["SUAutomaticallyUpdate"] as? Bool == true)
        #expect(info["SUVerifyUpdateBeforeExtraction"] as? Bool == true)
    }
}
#endif
