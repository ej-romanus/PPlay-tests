import SwiftUI

/// What is needed less often: for this film, while it plays, and which player has it.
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
    /// Opened to see which player has the film, so that comes first.
    var asksPlayer = false
    @AppStorage(PlayerButtons.key) private var kept = ""
    /// Looked up once, or the list would be made anew several times a second.
    @State private var isUnderWay = false

    /// On an upright iPhone the parts stand below each other, and the player comes last there.
    private var isSheet: Bool { layout.panel == .sheet }
    /// Those at the top of the player.
    private var atTheTop: Set<PlayerButton> { PlayerButtons(kept).shown }

    var body: some View {
        // A link has no lines of its own, and nothing stands in for them.
        let watchesFirst = isSheet && !asksPlayer && !hasFilmLines
        PanelShell(name: tr("More"), layout: layout, tallest: 640, close: close) {
            PanelParts(layout: layout, gap: 52) {
                if asksPlayer { player }
                if hasFilmLines { film.padding(.top, asksPlayer ? 12 : 0) }
                if watchesFirst { whileWatching } else if !isSheet, !asksPlayer { player.padding(.top, hasFilmLines ? 12 : 0) }
            } second: {
                if !watchesFirst { whileWatching }
                if isSheet, !asksPlayer { player.padding(.top, watchesFirst ? 0 : 18) }
            }
        }
        .onAppear { isUnderWay = model.duration > 0 && model.time > 60 }
    }

    private var player: some View {
        VStack(alignment: .leading, spacing: 0) {
            PanelHead(tr("Player"))
            ForEach(PlayerPick.allCases, id: \.self) { pick in PickLine(text: pick.name, isOn: model.pick == pick) { choose(pick) } }
            PlaysIn(model: model)
        }
    }

    private var isEpisode: Bool { showing?.title?.isSeries == true }

    private var film: some View {
        VStack(alignment: .leading, spacing: 0) {
            PanelHead(isEpisode ? tr("This episode", "heading") : tr("This film", "heading"))
            if isUnderWay { ActLine(text: tr("Play from the start"), icon: .refresh, action: fromStart) }
            line(.sources, tr("Other sources"), sourceCount.map(String.init) ?? "")
            if let download { ActLine(text: download.name, icon: .drop) { download.act(); touch() } }
            if model.videos.count > 1 { ActLine(text: tr("Choose another video"), icon: .list) { close(); model.choosesVideo = true } }
            if !buttons.contains(.next) { line(.next, showing?.nextName ?? PlayerButton.next.name) }
            if let showing {
                let count = showing.waiting.films.count
                ActLine(text: isEpisode ? tr("Up next and queue") : tr("Queue"), icon: .rows, value: count > 0 ? "\(count)" : "") { open = .upNext }
            }
        }
    }

    /// Without what the viewer sees on the player already.
    private var whileWatching: some View {
        VStack(alignment: .leading, spacing: 0) {
            PanelHead(tr("While you watch"))
            ForEach([PlayerButton.speed, .tracks, .episodes].filter { !buttons.contains($0) }, id: \.self) { line($0, $0.name) }
            // Always, because it is looked for here too.
            line(.picture, tr("Picture"), model.pictureWords)
            if !buttons.contains(.chapters) { line(.chapters, tr("Chapters"), "\(model.chapters.count)") }
            if !buttons.contains(.moment) { line(.moment, tr("Repeat, or save a frame"), model.repeats ? tr("Repeats") : "") }
            if !buttons.contains(.sleep) { line(.sleep, tr("Sleep timer"), sleep.words) }
            screenLines
            if !buttons.contains(.lock) { line(.lock, tr("Lock the screen")) }
            ActLine(text: tr("Choose the buttons"), icon: .grip) { open = .buttons }
            ActLine(text: tr("Statistics"), icon: .stats, value: showsStatistics ? tr("On") : tr("Off")) {
                showsStatistics.toggle()
                close()
            }
        }
    }

    /// Where the film is seen, and how it stands there.
    @ViewBuilder private var screenLines: some View {
        if !atTheTop.contains(.window) { line(.window, PlayerButton.window.name, model.smallWindow == .open ? tr("On") : "") }
        #if os(iOS)
        if !atTheTop.contains(.airplay) {
            // Only the system's own button opens its list of televisions and speakers.
            ActLine(text: PlayerButton.airplay.name, icon: .airplay) {}
                .accessibilityHidden(true)
                .overlay { AirPlayButton(isOpen: .constant(false), isClear: true).accessibilityLabel(PlayerButton.airplay.name) }
        }
        // On the player it stands where a sideways one fills the screen.
        if isSheet, !Device.canHavePointer, !atTheTop.contains(.fill) {
            ActLine(text: tr("Watch sideways"), icon: .fill) { close(); Sideways.shared.turn() }
        }
        #endif
        if !atTheTop.contains(.fill) || layout.isTall { line(.fill, tr("Fill the screen"), model.choices.fills ? tr("On") : tr("Off")) }
        if !atTheTop.contains(.turn) { line(.turn, tr("Turn the picture")) }
    }

    private var hasFilmLines: Bool {
        isUnderWay || possible.contains(.sources) || showing != nil || download != nil || model.videos.count > 1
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

/// Which player has the film, and why.
private struct PlaysIn: View {
    let model: PlayerModel
    @State private var words: String?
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
            if let words { Text(words).lettering(14).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true).padding(.vertical, 6) }
        }
        .background { PlaysInReader(model: model, words: $words) }
        // The players only say what they do when they are asked. The sound can start a moment after the picture.
        .task(id: Change(pick: model.pick, isLent: model.isLent, usesApple: model.usesApple, sound: model.audio.first(where: \.selected)?.id)) {
            while !Task.isCancelled {
                model.refreshInfo()
                try? await Task.sleep(for: .seconds(3))
            }
        }
    }
}

/// The figures those words come from change every second, so only this reads them, and it takes no room. Whatever takes some makes a Mac measure
/// the whole panel anew, on the thread that hands the film's pictures to the screen, and the film would stutter.
private struct PlaysInReader: View {
    let model: PlayerModel
    @Binding var words: String?

    var body: some View { Color.clear.onChange(of: now, initial: true) { words = now } }

    private var now: String? {
        let rows = model.info?.rows ?? []
        func value(_ name: String) -> String? { rows.first { $0.name == name }?.value }
        return PlayerWords.now(player: value(tr("Player")), range: value(tr("Range")), sound: value(tr("Sound")), pick: model.pick, isLent: model.isLent)
    }
}
