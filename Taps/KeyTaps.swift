import XCTest

final class KeyTaps: Taps {
    private func say(_ text: String) {
        guard let file = fopen("/tmp/pplay-keys", "a") else { return note("KEYS " + text) }
        fputs("KEYS \(Date().timeIntervalSince1970.truncatingRemainder(dividingBy: 10000)) TEST \(text)\n", file)
        fclose(file)
    }

    func testKinds() {
        continueAfterFailure = true
        for kind in [0, 4] {
            open("settings", isFresh: true, ["-keyKind", "\(kind)"])
            _ = thing("Watching").waitForExistence(timeout: 40)
            rest(3)
            say("settings, kind \(kind)")
            app.typeKey("x", modifierFlags: [])
            rest(3)
            say(thing("Watching").exists ? "stays" : "LEAVES")
        }
        for kind in [0, 4] {
            open("title/movie/tt9000004", ["-stays", "YES", "-keyKind", "\(kind)"])
            _ = button(beginning: "Continue").waitForExistence(timeout: 40)
            rest(3)
            say("title, kind \(kind)")
            app.typeKey("y", modifierFlags: [])
            say(button("Pause").waitForExistence(timeout: 40) ? "PLAYS" : "nothing")
        }
    }
}
