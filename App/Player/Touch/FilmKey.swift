import SwiftUI

/// What a keyboard does with the film. The keys are StremioMPV's.
enum FilmKey: CaseIterable {
    case play, back, forward, louder, quieter, mute, slower, faster, skip, lastChapter, nextChapter, subtitles, sound, earlier, later, next, episodes
    case fill, window, frame, lastFrame, loop, statistics, take, close

    /// As the list says it that a held Command key shows.
    var name: String {
        switch self {
        case .play: "Play or pause"
        case .back: "Skip back"
        case .forward: "Skip forward"
        case .louder: "Louder"
        case .quieter: "Quieter"
        case .mute: "Sound on or off"
        case .slower: "Slower"
        case .faster: "Faster"
        case .skip: "Skip this part, or next subtitles"
        case .lastChapter: "Previous chapter"
        case .nextChapter: "Next chapter"
        case .subtitles: "Subtitles on or off"
        case .sound: "Next sound track"
        case .earlier: "Subtitles earlier"
        case .later: "Subtitles later"
        case .next: "Next episode"
        case .episodes: "Episodes"
        case .fill: "Fill the screen, or show the whole picture"
        case .window: "Picture in Picture"
        case .frame: "Next frame"
        case .lastFrame: "Previous frame"
        case .loop: "Repeat a part"
        case .statistics: "Statistics"
        case .take: "Use the button on the film"
        case .close: "Close"
        }
    }

    /// The first one is in the list.
    var keys: [KeyEquivalent] {
        switch self {
        case .play: [.space, "k"]
        case .back: [.leftArrow, "j"]
        case .forward: [.rightArrow, "l"]
        case .louder: [.upArrow]
        case .quieter: [.downArrow]
        case .mute: ["m"]
        case .slower: ["["]
        case .faster: ["]"]
        case .skip: ["s"]
        case .lastChapter: [.pageUp]
        case .nextChapter: [.pageDown]
        case .subtitles: ["v"]
        case .sound: ["a"]
        case .earlier: ["z"]
        case .later: ["x"]
        case .next: ["n"]
        case .episodes: ["e"]
        case .fill: ["f"]
        case .window: ["p"]
        case .frame: ["."]
        case .lastFrame: [","]
        case .loop: ["b"]
        case .statistics: ["i"]
        case .take: [.return]
        case .close: [.escape]
        }
    }

    /// Goes on for as long as it is held.
    var repeats: Bool {
        switch self {
        case .back, .forward, .louder, .quieter, .frame, .lastFrame, .earlier, .later: true
        default: false
        }
    }

    /// "7" goes to seven tenths of the film.
    static func tenth(_ key: KeyEquivalent) -> Int? { key.character.isASCII ? key.character.wholeNumberValue : nil }

    static func of(_ key: KeyEquivalent) -> FilmKey? { allCases.first { $0.keys.contains { $0.character == key.character } } }
}
