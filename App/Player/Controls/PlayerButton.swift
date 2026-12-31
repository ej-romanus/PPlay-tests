import SwiftUI

/// A button that the viewer can put on the player or take off it. Whatever isn't there is in More.
enum PlayerButton: String, CaseIterable {
    // In the row below the timeline, in this order.
    case speed, lock, episodes, tracks, picture, chapters, moment, sleep, sources, next
    // At the top.
    case airplay, window, fill, turn

    var name: String {
        switch self {
        case .speed: tr("Speed")
        case .tracks: tr("Audio & subtitles")
        case .picture: tr("Picture")
        case .chapters: tr("Chapters")
        case .moment: tr("Repeat")
        case .sleep: tr("Sleep timer")
        case .sources: tr("Sources")
        case .lock: tr("Lock")
        case .episodes: tr("Episodes")
        case .next: tr("Next episode")
        case .airplay: "AirPlay"
        case .window: tr("Picture in Picture")
        case .fill: tr("Fill the screen")
        case .turn: tr("Turn the picture")
        }
    }

    var icon: Icon {
        switch self {
        case .speed: .speed
        case .tracks: .subs
        case .picture: .picture
        case .chapters: .chapters
        case .moment: .repeat
        case .sleep: .moon
        case .sources: .film
        case .lock: .lock
        case .episodes: .list
        case .next: .next
        case .airplay: .airplay
        case .window: .pip
        case .fill: .fill
        case .turn: .turn
        }
    }

    /// Where there is little room.
    var shortName: String {
        switch self {
        case .tracks: tr("Audio & subs")
        case .next: tr("Next")
        case .sleep: tr("Sleep")
        default: name
        }
    }

    /// What holding it does, or `nil` for nothing.
    var held: String? {
        switch self {
        case .speed: tr("Normal speed and back")
        case .tracks: tr("Subtitles on or off")
        case .picture: tr("See the original")
        case .chapters: tr("Next chapter")
        case .moment: tr("Start or end the part")
        case .sleep: tr("30 minutes, or off")
        case .sources, .lock, .episodes, .next, .airplay, .window, .fill, .turn: nil
        }
    }

    static let top: [PlayerButton] = [.airplay, .window, .fill, .turn]
    static let row = allCases.filter { !top.contains($0) }

    /// What this device can do anything with.
    static var all: [PlayerButton] {
        #if os(macOS)
        // The window has a button for the whole screen, and nobody touches it by accident.
        allCases.filter { $0 != .lock && $0 != .fill && $0 != .airplay }
        #else
        allCases
        #endif
    }
}

/// Which of them the viewer wants to see.
struct PlayerButtons: Equatable {
    static let key = "PlayerButtons"
    static let usual: Set<PlayerButton> = [.speed, .lock, .episodes, .tracks, .picture, .chapters, .next, .airplay, .window, .fill]

    private(set) var shown = usual

    /// - Parameter kept: as it is on the device, or nothing for the usual ones.
    init(_ kept: String = "") {
        guard !kept.isEmpty else { return }
        // Sound and subtitles had a button each once.
        shown = Set(kept.split(separator: ",").compactMap { ["sound", "subtitles"].contains($0) ? .tracks : PlayerButton(rawValue: String($0)) })
    }

    var kept: String {
        // Without any it still has to be more than nothing, or the usual ones would come back.
        shown == Self.usual ? "" : "own," + PlayerButton.allCases.filter(shown.contains).map(\.rawValue).joined(separator: ",")
    }

    mutating func set(_ button: PlayerButton, _ on: Bool) { if on { shown.insert(button) } else { shown.remove(button) } }

    /// These give way first where there isn't room for all.
    private static let weakest: [PlayerButton] = [.sources, .sleep, .moment, .chapters, .lock, .picture, .speed]

    /// - Parameters:
    ///   - possible: what this film has any use for.
    ///   - most: how many there is room for.
    func row(of possible: Set<PlayerButton>, most: Int) -> [PlayerButton] {
        var row = PlayerButton.row.filter { shown.contains($0) && possible.contains($0) }
        for weak in Self.weakest where row.count > most { row.removeAll { $0 == weak } }
        return Array(row.prefix(most))
    }
}

/// The switches, for the player and for Settings.
struct ButtonSwitches: View {
    let buttons: [PlayerButton]
    var isInCard = false
    @AppStorage(PlayerButtons.key) private var kept = ""

    var body: some View {
        ForEach(buttons, id: \.self) { button in
            if isInCard, button != buttons.first { Rule() }
            Toggle(button.name, isOn: Binding {
                PlayerButtons(kept).shown.contains(button)
            } set: { on in
                var buttons = PlayerButtons(kept)
                buttons.set(button, on)
                kept = buttons.kept
            })
            .toggleStyle(isInCard ? SwitchLook() : SwitchLook(inset: 0, height: 44))
        }
    }
}

struct ButtonsPanel: View {
    let layout: PlayerLayout
    let close: () -> Void

    var body: some View {
        PanelShell(name: tr("Buttons"), layout: layout, note: tr("Whatever isn’t here is in More."), tallest: 560, close: close) {
            PanelParts(layout: layout, gap: 44) {
                PanelHead(tr("Below the timeline"))
                ButtonSwitches(buttons: PlayerButton.row.filter(PlayerButton.all.contains))
            } second: {
                PanelHead(tr("At the top"))
                ButtonSwitches(buttons: PlayerButton.top.filter(PlayerButton.all.contains))
            }
        }
    }
}
