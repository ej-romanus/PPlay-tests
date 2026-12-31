import SwiftUI

/// What a keyboard does with the film. The keys are StremioMPV's.
enum FilmKey: CaseIterable {
    case play, back, forward, louder, quieter, mute, slower, faster, skip, lastChapter, nextChapter, subtitles, sound, earlier, later, next, episodes
    case fill, window, frame, lastFrame, loop, statistics, take, close

    /// As the list says it that a held Command key shows.
    var name: String {
        switch self {
        case .play: tr("Play or pause")
        case .back: tr("Skip back")
        case .forward: tr("Skip forward")
        case .louder: tr("Louder")
        case .quieter: tr("Quieter")
        case .mute: tr("Sound on or off")
        case .slower: tr("Slower")
        case .faster: tr("Faster")
        case .skip: tr("Skip this part, or next subtitles")
        case .lastChapter: tr("Previous chapter")
        case .nextChapter: tr("Next chapter")
        case .subtitles: tr("Subtitles on or off")
        case .sound: tr("Next audio track")
        case .earlier: tr("Subtitles earlier")
        case .later: tr("Subtitles later")
        case .next: tr("Next episode")
        case .episodes: tr("Episodes")
        case .fill: tr("Fill the screen, or show the whole picture")
        case .window: tr("Picture in Picture")
        case .frame: tr("Next frame")
        case .lastFrame: tr("Previous frame")
        case .loop: tr("Repeat a part")
        case .statistics: tr("Statistics")
        case .take: tr("Use the button on the film")
        case .close: tr("Close")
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
