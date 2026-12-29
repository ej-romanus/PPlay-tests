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
