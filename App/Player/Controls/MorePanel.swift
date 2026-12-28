import SwiftUI

/// Which player has the film, and what is needed less often.
struct MorePanel: View {
    let model: PlayerModel
    let sleep: SleepTimer
    let layout: PlayerLayout
    /// Those that the viewer sees on the player already, and those that this film has a use for.
    let buttons: [PlayerButton]
    let possible: Set<PlayerButton>
    @Binding var open: PlayerPanel?
    @Binding var showsStatistics: Bool
    let sourceCount: Int?
    let download: (name: String, act: () -> Void)?
    let act: (PlayerButton) -> Void
    let fromStart: () -> Void
    let touch: () -> Void
    let close: () -> Void
    /// Where the film came from, with what plays after it. A link has none.
    var showing: Showing?
    @AppStorage(PlayerButtons.key) private var kept = ""
    /// Looked up once, or the list would be made anew several times a second.
    @State private var isUnderWay = false

    var body: some View {
        PanelShell(name: tr("More"), layout: layout, tallest: 640, close: close) {
            PanelParts(layout: layout, gap: 52) {
                PanelHead(tr("Player"))
                ForEach(PlayerPick.allCases, id: \.self) { pick in PickLine(text: pick.name, isOn: model.pick == pick) { choose(pick) } }
                PlaysIn(model: model)
                if hasFilmLines { PanelHead(tr("This film")).padding(.top, 12) }
                line(.sources, tr("Other sources"), sourceCount.map(String.init) ?? "")
                if let download { ActLine(text: download.name, icon: .drop) { download.act(); touch() } }
                if model.videos.count > 1 { ActLine(text: tr("Choose another video"), icon: .list) { close(); model.choosesVideo = true } }
                if !buttons.contains(.next) { line(.next, showing?.nextName ?? PlayerButton.next.name) }
                if let showing {
                    let count = showing.waiting.films.count
                    ActLine(text: showing.title?.isSeries == true ? tr("Up next and queue") : tr("Queue"), icon: .rows, value: count > 0 ? "\(count)" : "") { open = .upNext }
                }
            } second: {
                PanelHead(tr("While you watch"))
                if isUnderWay { ActLine(text: tr("Play from the start"), icon: .refresh, action: fromStart) }
                // Those that had to give way in the row, or that the viewer took off.
                ForEach([PlayerButton.speed, .tracks, .episodes].filter { !buttons.contains($0) }, id: \.self) { line($0, $0.name) }
                line(.picture, tr("Picture"), model.pictureWords)
                line(.chapters, tr("Chapters"), "\(model.chapters.count)")
                line(.moment, tr("Repeat, frames and saving one"), model.repeats ? tr("Repeats") : "")
                line(.sleep, tr("Sleep timer"), sleep.words)
                if !PlayerButtons(kept).shown.contains(.window) { line(.window, PlayerButton.window.name, model.smallWindow == .open ? tr("On") : "") }
                #if os(iOS)
                if !PlayerButtons(kept).shown.contains(.airplay) {
                    // Only the system's own button opens its list of televisions and speakers.
                    ActLine(text: PlayerButton.airplay.name, icon: .airplay) {}
                        .accessibilityHidden(true)
                        .overlay { AirPlayButton(isOpen: .constant(false), isClear: true).accessibilityLabel(PlayerButton.airplay.name) }
                }
                #endif
                line(.fill, tr("Fill the screen"), model.choices.fills ? tr("On") : tr("Off"))
                line(.turn, tr("Turn the picture"))
                line(.lock, tr("Lock the screen"))
                ActLine(text: tr("Choose the buttons"), icon: .grip) { open = .buttons }
                ActLine(text: tr("Statistics"), icon: .stats, value: showsStatistics ? tr("On") : tr("Off")) {
                    showsStatistics.toggle()
                    close()
                }
            }
        }
        .onAppear { isUnderWay = model.duration > 0 && model.time > 60 }
    }

    /// A film opened from a link has none.
    private var hasFilmLines: Bool {
        possible.contains(.sources) || showing != nil || download != nil || model.videos.count > 1
    }

    @ViewBuilder private func line(_ button: PlayerButton, _ text: String, _ value: String = "") -> some View {
        if possible.contains(button) {
            ActLine(text: text, icon: button.icon, value: value) {
                if let opens = PlayerPanel(button) { open = opens; touch() } else { act(button) }
            }
        }
    }

    private func choose(_ pick: PlayerPick) {
        PlayerPick.saved = pick
        model.setPick(pick)
        touch()
    }
}

/// Which player has the film, and why. The figures this comes from change every second, so only this reads them. The whole panel would be made anew
/// with them, on the thread that hands the film's pictures to the screen, and the film would stutter.
private struct PlaysIn: View {
    let model: PlayerModel
    @Environment(\.theme) private var theme

    private struct Change: Equatable {
        var pick: PlayerPick
        var isLent, usesApple: Bool
        var sound: Int?
    }

    var body: some View {
        // Something has to be there for the task to begin.
        ZStack(alignment: .leading) {
            Color.clear.frame(height: 0)
            if let now { Text(now).lettering(14).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true).padding(.vertical, 6) }
        }
        // The players only say what they do when they are asked. The sound can start a moment after the picture.
        .task(id: Change(pick: model.pick, isLent: model.isLent, usesApple: model.usesApple, sound: model.audio.first(where: \.selected)?.id)) {
            while !Task.isCancelled {
                model.refreshInfo()
                try? await Task.sleep(for: .seconds(3))
            }
        }
    }

    private var now: String? {
        let rows = model.info?.rows ?? []
        func value(_ name: String) -> String? { rows.first { $0.name == name }?.value }
        return PlayerWords.now(player: value(tr("Player")), range: value(tr("Range")), sound: value(tr("Sound")), pick: model.pick, isLent: model.isLent)
    }
}
