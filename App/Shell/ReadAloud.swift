#if DEBUG && os(iOS)
import UIKit

/// What VoiceOver would read on the page on screen, in its order, as text. `-reads /tmp/home.txt` writes it there every other second, so that
/// a test, or whoever can't listen, can see how a page sounds.
@MainActor enum ReadAloud {
    static func keepWriting(to path: String) async {
        while !Task.isCancelled {
            try? lines().joined(separator: "\n").write(toFile: path, atomically: true, encoding: .utf8)
            try? await Task.sleep(for: .seconds(2))
        }
    }

    static func lines() -> [String] {
        var lines: [String] = []
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        for window in windows where !window.isHidden { read(window, into: &lines) }
        return lines
    }

    private static func read(_ thing: NSObject, into lines: inout [String], depth: Int = 0) {
        guard depth < 80, !thing.accessibilityElementsHidden else { return }
        if let view = thing as? UIView, view.isHidden || view.alpha < 0.01 { return }
        if thing.isAccessibilityElement {
            // VoiceOver doesn't come to what has no place and no name.
            if (thing.accessibilityLabel ?? "").isEmpty, !hasPlace(thing.accessibilityFrame) { return }
            return lines.append(line(thing))
        }
        let before = lines.count, count = thing.accessibilityElementCount()
        // A thing says in one of three ways what is in it, and some say nothing in the first one although there is something.
        let ways: [() -> [NSObject]] = [
            { (thing.accessibilityElements ?? []).compactMap { $0 as? NSObject } },
            { count == NSNotFound || count <= 0 ? [] : (0..<count).compactMap { thing.accessibilityElement(at: $0) as? NSObject } },
            { (thing as? UIView)?.subviews ?? [] },
        ]
        for way in ways where lines.count == before {
            let parts = way()
            // What lies over everything else is all that there is then.
            for modal in parts.reversed() where modal.accessibilityViewIsModal && lines.count == before { read(modal, into: &lines, depth: depth + 1) }
            if lines.count == before { for part in parts { read(part, into: &lines, depth: depth + 1) } }
        }
    }

    private static let kinds: [(UIAccessibilityTraits, String)] = [
        (.header, "heading"), (.button, "button"), (.link, "link"), (.searchField, "search field"), (.image, "picture"), (.adjustable, "adjustable"),
        (.selected, "selected"), (.notEnabled, "dimmed"), (.staticText, "text"), (.toggleButton, "switch"),
    ]

    private static func hasPlace(_ place: CGRect) -> Bool {
        [place.minX, place.minY, place.width, place.height].allSatisfy(\.isFinite) && place.width > 0 && place.height > 0
    }

    private static func spot(_ place: CGRect) -> String {
        hasPlace(place) ? "at \(Int(place.minX)),\(Int(place.minY)) \(Int(place.width))x\(Int(place.height))" : "nowhere"
    }

    private static func line(_ thing: NSObject) -> String {
        let kinds = kinds.filter { thing.accessibilityTraits.contains($0.0) }.map(\.1), place = thing.accessibilityFrame
        func said(_ name: String, _ text: String?) -> String? { text.flatMap { $0.isEmpty ? nil : "\(name)“\($0.replacingOccurrences(of: "\n", with: " / "))”" } }
        let actions = (thing.accessibilityCustomActions ?? []).map(\.name)
        return [said("", thing.accessibilityLabel) ?? "NO NAME", said("= ", thing.accessibilityValue), kinds.joined(separator: ", "), said("hint ", thing.accessibilityHint),
                actions.isEmpty ? nil : "can " + actions.joined(separator: "; "), spot(place)]
            .compactMap { $0 }.joined(separator: " | ")
    }
}
#endif
