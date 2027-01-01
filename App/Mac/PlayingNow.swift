#if os(macOS)
import SwiftUI

/// The film that is open, for the menu bar and for when the app quits.
@MainActor @Observable
final class PlayingNow {
    static let shared = PlayingNow()

    private(set) var model: PlayerModel?
    /// Shows the controls for a moment, because something changed without them.
    @ObservationIgnored var touch: (() -> Void)?
    @ObservationIgnored var close: (() -> Void)?
    /// What follows and what can be skipped now.
    var companion: Companion?
    @ObservationIgnored var press: ((FilmKey) -> Void)?
    /// Into a field in a panel, so keys are letters.
    var isWriting = false

    /// The film is in the small window.
    var isAside: Bool { model?.smallWindow == .open }

    /// Comes before the film starts, because the last one may still be in the small window.
    func opens(_ model: PlayerModel) {
        guard self.model !== model else { return }
        self.model?.close()
        self.model = model
        isWriting = false
    }

    /// Another film may have opened first.
    func closes(_ model: PlayerModel) {
        guard self.model === model else { return }
        self.model = nil
        touch = nil
        close = nil
        companion = nil
        press = nil
        isWriting = false
    }
}

/// How loud films are, from 0 to 1. Kept for the next one.
@MainActor
enum Volume {
    private static var beforeMute = 1.0

    static var saved: Double {
        get { UserDefaults.standard.object(forKey: "Volume") as? Double ?? 1 }
        set { UserDefaults.standard.set(newValue, forKey: "Volume") }
    }

    static func set(_ volume: Double, for model: PlayerModel) {
        model.setVolume(volume)
        saved = model.choices.volume
    }

    static func toggleMute(for model: PlayerModel) {
        if model.choices.volume > 0 {
            beforeMute = model.choices.volume
            set(0, for: model)
        } else { set(beforeMute, for: model) }
    }
}

/// The Playback menu.
struct PlaybackCommands: Commands {
    var body: some Commands {
        CommandMenu("Playback") { PlaybackMenu(now: .shared) }
    }
}

private struct PlaybackMenu: View {
    let now: PlayingNow

    /// While the film is in the small window or below a sheet, or someone writes, the keys are for something else.
    private var plainKeys: Bool { now.model != nil && !now.isAside && !now.isWriting && !MainWindow.shared.hasSheet }

    var body: some View {
        let model = now.model, companion = now.companion, showing = companion?.showing, isAside = now.isAside
        let hasSubtitles = model?.subtitles.isEmpty == false, hasChapters = (model?.chapters.count ?? 0) > 1
        Group {
            Button(model?.phase == .ended ? tr("Play Again") : model?.paused == false ? tr("Pause") : tr("Play")) { act { $0.togglePlay() } }
                .keyboardShortcut(plain(.space))
            Button("Skip Forward") { now.press?(.forward) }.keyboardShortcut(plain(.rightArrow))
            Button("Skip Back") { now.press?(.back) }.keyboardShortcut(plain(.leftArrow))
            Divider()
            Button("Louder") { now.press?(.louder) }.keyboardShortcut(plain(.upArrow))
            Button("Quieter") { now.press?(.quieter) }.keyboardShortcut(plain(.downArrow))
            Button(model?.choices.volume == 0 ? tr("Unmute") : tr("Mute")) { act { Volume.toggleMute(for: $0) } }.keyboardShortcut(plain("m"))
            Divider()
            Picker("Speed", selection: Binding(get: { model?.choices.speed ?? 1 }, set: { speed in act { $0.setSpeed(speed) } })) {
                ForEach(PlayerModel.speeds, id: \.self) { Text("\($0.formatted())×").tag($0) }
            }
            Picker("Sound", selection: Binding(get: { model?.audio.first(where: \.selected)?.id ?? 0 }, set: { id in act { $0.selectAudio(id) } })) {
                ForEach(model?.audio ?? []) { Text($0.name).tag($0.id) }
            }
            .disabled(model?.audio.isEmpty ?? true)
            Picker("Subtitles", selection: Binding(get: { model?.subtitles.first(where: \.selected)?.id ?? 0 },
                                                   set: { id in act { $0.selectSubtitles(id) } })) {
                Text("Off").tag(0)
                ForEach(model?.subtitles ?? []) { Text($0.name).tag($0.id) }
            }
            Divider()
            Button("Slower") { now.press?(.slower) }.keyboardShortcut(plain("["))
            Button("Faster") { now.press?(.faster) }.keyboardShortcut(plain("]"))
            item(tr("Next Audio Track"), .sound, "a", (model?.audio.count ?? 0) > 1)
            item(tr("Turn Subtitles On or Off"), .subtitles, "v", hasSubtitles)
            item(tr("Subtitles Earlier"), .earlier, "z", hasSubtitles)
            item(tr("Subtitles Later"), .later, "x", hasSubtitles)
            Divider()
            item(tr("Skip This Part"), .skip, "s", companion?.skipper.offer != nil)
            item(tr("Next Chapter"), .nextChapter, .pageDown, hasChapters)
            item(tr("Previous Chapter"), .lastChapter, .pageUp, hasChapters)
            item(tr("Next Episode"), .next, "n", showing?.next != nil)
            // These open something in the player, or need its picture.
            item(tr("Episodes"), .episodes, "e", !isAside && showing?.title?.isSeries == true)
            item(tr("Next Frame"), .frame, ".", !isAside)
            item(tr("Previous Frame"), .lastFrame, ",", !isAside)
            item(tr("Repeat a Part"), .loop, "b", !isAside)
            item(tr("Statistics"), .statistics, "i", !isAside)
            Divider()
            Button(model?.smallWindow == .open ? tr("Close Picture in Picture") : tr("Open Picture in Picture")) { model?.toggleSmallWindow() }
                .keyboardShortcut("p", modifiers: [.command, .control])
            Button(MainWindow.shared.fillsScreen ? tr("Exit Full Screen") : tr("Enter Full Screen")) { MainWindow.shared.toggleFullScreen() }
                .keyboardShortcut(plain("f"))
            Toggle("Fill the Window", isOn: Binding { model?.choices.fills == true } set: { _ in now.press?(.fill) })
                .keyboardShortcut("f", modifiers: [.command, .option]).disabled(isAside)
            Button("Fit Window to Film") { if let model { MainWindow.shared.fit(model.shape) } }
                .keyboardShortcut("0").disabled(isAside || MainWindow.shared.fillsScreen || !MainWindow.canFit(model?.shape ?? 0))
            Button("Close Film") { now.close?() }
        }
        .disabled(model == nil)
    }

    /// A grey one gives its key away, so that the player can still say why nothing happens.
    private func item(_ name: String, _ key: FilmKey, _ letter: KeyEquivalent, _ isPossible: Bool) -> some View {
        Button(name) { now.press?(key) }.keyboardShortcut(isPossible ? plain(letter) : nil).disabled(!isPossible)
    }

    private func act(_ action: (PlayerModel) -> Void) {
        guard let model = now.model else { return }
        action(model)
        now.touch?()
    }

    private func plain(_ key: KeyEquivalent) -> KeyboardShortcut? { plainKeys ? KeyboardShortcut(key, modifiers: []) : nil }
}
#endif
