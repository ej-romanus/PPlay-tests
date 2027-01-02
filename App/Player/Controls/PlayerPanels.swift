import SwiftUI

enum PlayerPanel: String {
    case speed, tracks, sound, findSubtitles, secondSubtitles, timing, moveSubtitles, letters, episodes, more, sleep, picture, morePicture, colours, glow, shaders, trial, steps, kept
    case chapters, moment, upNext, addFilms, buttons

    /// A low bar above the lower edge. The others are a card at the side or a sheet from below, see `PlayerLayout.panel`, and `tracks` has a sheet of its own.
    var isBar: Bool { [.speed, .timing, .moveSubtitles, .sleep, .colours, .glow, .trial, .moment].contains(self) }

    /// The film moves up on an upright screen, so that it stands above the sheet.
    func lifts(in layout: PlayerLayout) -> Bool { layout.isTall && !isBar }

    /// Subtitles would stand behind its words. They go above the low ones.
    func coversSubtitles(in layout: PlayerLayout) -> Bool {
        switch self {
        case .speed, .timing, .moveSubtitles, .trial: false
        // On an upright iPhone there is no room above them, only the picture.
        case .moment, .colours, .glow: layout.isCompact
        case .tracks: !layout.tracksLeaveSubtitles
        default: true
        }
    }

    /// `nil` for a button that does something at once.
    init?(_ button: PlayerButton) {
        switch button {
        case .speed: self = .speed
        case .tracks: self = .tracks
        case .picture: self = .picture
        case .chapters: self = .chapters
        case .moment: self = .moment
        case .sleep: self = .sleep
        case .episodes: self = .episodes
        case .sources, .lock, .next, .airplay, .window, .fill, .turn: return nil
        }
    }
}

/// The panel that is open. What is beside it is in `PlayerControls`: a tap there closes it, or opens another one at once.
struct PlayerPanels: View {
    let model: PlayerModel
    let companion: Companion
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    @Binding var showsStatistics: Bool
    @Binding var dragging: Bool
    let onAddFile: () -> Void
    let onAddLink: () -> Void
    let buttons: [PlayerButton]
    let possible: Set<PlayerButton>
    let act: (PlayerButton) -> Void
    let download: (name: String, act: () -> Void)?
    /// Hands out a picture of the film, to keep or send.
    let onPicture: (URL) -> Void
    let fingers: Fingers
    /// The viewer writes, so keys are letters.
    @Binding var isWriting: Bool
    /// How many sources there are, if that is known.
    let sourceCount: Int?
    /// More was opened to see which player has the film.
    let asksPlayer: Bool
    let touch: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        ZStack {
            if let open {
                panel(open)
                    .environment(\.theme, open == .tracks ? theme : theme.onPanel)
                    .accessibilityElement(children: .contain)
                    .accessibilityAddTraits(.isModal)
                    .accessibilityAction(.escape, close)
                    .transition(reducesMotion ? AnyTransition.fade : AnyTransition.opacity.combined(with: AnyTransition.offset(way(open))))
            }
        }
        .animation(Motion.quick(reduced: reducesMotion), value: open)
    }

    /// Each comes from the edge that it stands on.
    private func way(_ open: PlayerPanel) -> CGSize {
        if open.isBar { return CGSize(width: 0, height: 14) }
        return open == .tracks || layout.panel == .sheet ? CGSize(width: 0, height: 60) : CGSize(width: 24, height: 0)
    }

    @ViewBuilder private func panel(_ open: PlayerPanel) -> some View {
        switch open {
        case .speed: SpeedBar(model: model, layout: layout, touch: touch)
        case .tracks:
            TracksPanel(model: model, layout: layout, note: kept, found: companion.showing?.found, open: $open, touch: touch,
                        onAddFile: onAddFile, onAddLink: onAddLink, close: close)
        case .sound: SoundPanel(model: model, layout: layout, open: $open, touch: touch, close: close)
        case .secondSubtitles: SecondSubtitlesPanel(model: model, layout: layout, open: $open, touch: touch, close: close)
        case .timing: TimingBar(model: model, layout: layout, touch: touch, close: close)
        case .moveSubtitles: SubtitleMover(model: model, layout: layout, open: $open, close: close)
        case .letters: LettersPanel(model: model, layout: layout, open: $open, touch: touch, close: close)
        case .picture: PicturePanel(model: model, layout: layout, note: kept, open: $open, touch: touch, close: close)
        case .morePicture: MorePicturePanel(model: model, layout: layout, note: kept, open: $open, touch: touch, close: close)
        case .colours: ColoursBar(model: model, layout: layout, touch: touch, close: close)
        case .glow: GlowBar(model: model, layout: layout, touch: touch, close: close)
        case .shaders: ShadersPanel(model: model, layout: layout, note: kept, open: $open, isWriting: $isWriting, touch: touch, close: close)
        case .trial: TrialBar(model: model, layout: layout, open: $open, touch: touch, close: close)
        case .kept: KeptPanel(model: model, layout: layout, open: $open, touch: touch, close: close)
        case .steps: StepsPanel(model: model, layout: layout, open: $open, touch: touch, close: close)
        case .findSubtitles:
            FindSubtitlesPanel(model: model, search: companion.search, layout: layout, file: companion.fileName,
                               isAsking: companion.showing?.found.isSeeking ?? false, open: $open, isWriting: $isWriting, touch: touch, close: close)
        case .sleep: SleepBar(timer: companion.sleep, isEpisode: companion.showing?.title?.isSeries ?? false, layout: layout, close: close)
        case .episodes:
            if let showing = companion.showing, let title = showing.title, let details = showing.details {
                EpisodesPanel(title: title, details: details, current: title.video, layout: layout, isWriting: $isWriting, play: companion.goOn, playNext: showing.playNext, close: close)
            }
        case .chapters: ChaptersPanel(model: model, skipper: companion.skipper, previews: companion.previews, layout: layout, touch: touch, close: close)
        case .moment: MomentBar(model: model, fingers: fingers, companion: companion, dragging: $dragging, layout: layout, onPicture: onPicture, touch: touch, close: close)
        case .upNext: if let showing = companion.showing { UpNextPanel(showing: showing, layout: layout, open: $open, touch: touch, close: close) }
        case .addFilms: if let showing = companion.showing { AddFilmsPanel(showing: showing, layout: layout, open: $open, isWriting: $isWriting, touch: touch, close: close) }
        case .buttons: ButtonsPanel(layout: layout, close: close)
        case .more:
            MorePanel(model: model, sleep: companion.sleep, layout: layout, buttons: buttons, possible: possible, open: $open, showsStatistics: $showsStatistics,
                      sourceCount: sourceCount, download: download, act: act, fromStart: fromStart, touch: touch, close: close,
                      showing: companion.showing, asksPlayer: asksPlayer)
        }
    }

    private var kept: String? {
        companion.showing?.title.map { $0.isSeries ? tr("What you pick is kept for this series.") : tr("What you pick is kept for this film.") }
    }

    private func fromStart() {
        fingers.jump(toTenth: 0)
        if model.paused { model.togglePlay() }
        close()
    }

    private func close() {
        open = nil
        touch()
    }
}
