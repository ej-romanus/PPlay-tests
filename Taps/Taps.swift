import XCTest

/// Taps through the app as a viewer does, with the demo's account and titles. The demo server has to be running:
/// scripts/demo/cloud-taps.sh starts it, and `scripts/cloud.sh start taps` does all of it on GitHub's Macs.
class Taps: XCTestCase {
    static let series = "tt9000001", film = "tt9000004"

    let app = XCUIApplication()
    /// Where pictures and findings go, or `nil` when nobody wants them.
    private static let folder = ProcessInfo.processInfo.environment["PPLAY_TAPS"].map { URL(filePath: $0, directoryHint: .isDirectory) }

    override func setUp() {
        continueAfterFailure = false
        XCUIDevice.shared.orientation = .portrait
    }

    override func tearDown() {
        // How it looked is worth more than the words of the failure.
        if (testRun?.failureCount ?? 0) > 0 { keepPicture("failed-" + name.filter { $0.isLetter || $0.isNumber }) }
        app.terminate()
    }

    var isPhone: Bool { UIDevice.current.userInterfaceIdiom == .phone }

    /// - Parameter page: opens at once, as `-show` says in Showcase.swift. Without one it is Home, as for anybody.
    /// - Parameter isGuest: nobody is signed in and there is no add-on, as on the first day.
    func open(_ page: String? = nil, theme: String = "cinema", isFresh: Bool = false, isGuest: Bool = false, _ more: [String] = []) {
        app.launchArguments = ["-demo", "http://127.0.0.1:\(isGuest ? 7778 : 7777)", "-silent", "YES", "-Theme", theme] + (isFresh ? ["-demoReset", "YES"] : [])
            + (page.map { ["-show", $0] } ?? []) + more
        app.launch()
    }

    /// Something with this name, whatever it is.
    func thing(_ name: String) -> XCUIElement { app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", name)).firstMatch }
    func thing(beginning name: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", name)).firstMatch
    }
    func button(_ name: String) -> XCUIElement { app.buttons.matching(NSPredicate(format: "label == %@", name)).firstMatch }
    func button(beginning name: String) -> XCUIElement { app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", name)).firstMatch }

    @discardableResult
    func see(_ element: XCUIElement, within seconds: TimeInterval = 20, _ what: String = "", file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        XCTAssert(element.waitForExistence(timeout: seconds), "Not there: \(what.isEmpty ? element.description : what)", file: file, line: line)
        return element
    }

    /// Moves the page until a finger can reach it.
    func reach(_ element: XCUIElement, _ what: String = "", file: StaticString = #filePath, line: UInt = #line) {
        see(element, what, file: file, line: line)
        // It may still be coming in, or below a keyboard that is going.
        for _ in 0..<6 where !isFree(element) { rest(0.5) }
        for _ in 0..<12 where !isFree(element) {
            app.swipeUp(velocity: .slow)
            // Where it is counts once the page has come to rest.
            rest(1)
        }
        XCTAssert(isFree(element), "Out of reach: \(what.isEmpty ? element.description : what)", file: file, line: line)
    }

    /// Moves the page until something is made at all: the rows of a page are only made once they come near.
    func find(_ element: XCUIElement) {
        for _ in 0..<12 where !element.exists { app.swipeUp(velocity: .slow); rest(1) }
    }

    /// What lies behind the bar at the bottom says that it can be touched, but there the bar takes the touch.
    private func isFree(_ element: XCUIElement) -> Bool {
        guard element.isHittable else { return false }
        if ["Home", "Search", "Calendar", "Library"].contains(element.label) { return true }
        let screen = app.frame, place = element.frame
        // One that a film covers is still there, but doesn't take a touch.
        let bar = app.buttons.matching(NSPredicate(format: "label == %@", "Library")).allElementsBoundByIndex.filter(\.isHittable).map(\.frame.minY).max() ?? 0
        guard bar > screen.midY else { return true }
        // Something large is touched in its middle.
        return place.maxY <= bar || place.height > screen.height / 4 && place.midY < bar - 8
    }

    func tap(_ element: XCUIElement, _ what: String = "", file: StaticString = #filePath, line: UInt = #line) {
        reach(element, what, file: file, line: line)
        element.tap()
    }

    /// Not with a waiter, which ends the whole run when a slow Mac stands still for a while.
    func rest(_ seconds: TimeInterval) { Thread.sleep(forTimeInterval: seconds) }

    // MARK: What stays

    func keepPicture(_ name: String) {
        guard let folder = Self.folder else { return }
        try? XCUIScreen.main.screenshot().pngRepresentation.write(to: folder.appending(path: name.replacingOccurrences(of: "/", with: "-") + ".png"))
    }

    /// `nil` when nobody wants to keep anything.
    func file(_ name: String) -> URL? { Self.folder?.appending(path: name.replacingOccurrences(of: "/", with: "-")) }

    func note(_ text: String) {
        guard let place = Self.folder?.appending(path: "found.txt") else { return }
        let line = Data((text + "\n").utf8)
        guard let file = try? FileHandle(forWritingTo: place) else { return (try? line.write(to: place)) ?? () }
        file.seekToEndOfFile()
        file.write(line)
        try? file.close()
    }

    // MARK: What Apple's own check finds

    /// Names for everything, room for a finger, contrast, words that grow and aren't cut off.
    /// - Returns: what it found, one line each.
    @discardableResult
    func audit(_ page: String, for kinds: XCUIAccessibilityAuditType = .all) -> [String] {
        var found: [String] = []
        do {
            try app.performAccessibilityAudit(for: kinds) { issue in
                let element = issue.element, frame = element.map { "\(Int($0.frame.minX)),\(Int($0.frame.minY)) \(Int($0.frame.width))x\(Int($0.frame.height))" }
                found.append([page, Self.name(of: issue.auditType), issue.compactDescription, element.map { "“\($0.label)”" } ?? "?", frame ?? "?"].joined(separator: " | "))
                return true
            }
        } catch { found.append("\(page) | the check itself failed | \(error)") }
        found.forEach(note)
        return found
    }

    private static func name(of kind: XCUIAccessibilityAuditType) -> String {
        switch kind {
        case .contrast: "contrast"
        case .elementDetection: "not found by VoiceOver"
        case .hitRegion: "small for a finger"
        case .sufficientElementDescription: "name"
        case .dynamicType: "doesn’t grow"
        case .textClipped: "cut off"
        case .trait: "kind"
        default: "\(kind.rawValue)"
        }
    }
}
