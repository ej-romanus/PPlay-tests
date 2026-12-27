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
    @ObservationIgnored var press: ((FilmKey) -> Void)?

    /// The film is in the small window.
    var isAside: Bool { model?.smallWindow == .open }

    /// Comes before the film starts, because the last one may still be in the small window.
    func opens(_ model: PlayerModel) {
        guard self.model !== model else { return }
        self.model?.close()
        self.model = model
    }

    /// Another film may have opened first.
    func closes(_ model: PlayerModel) {
        guard self.model === model else { return }
        self.model = nil
        touch = nil
        close = nil
        press = nil
    }
}

/// How loud films are, from 0 to 1. Kept for the next one.
@MainActor
enum Volume {
    private static var beforeMute = 1.0
    /// In steps of the menu's Louder and Quieter.
    private static func step(_ volume: Double) -> Double { (volume * 20).rounded() / 20 }

    static var saved: Double {
        get { UserDefaults.standard.object(forKey: "Volume") as? Double ?? 1 }
        set { UserDefaults.standard.set(newValue, forKey: "Volume") }
    }

    static func set(_ volume: Double, for model: PlayerModel) {
        model.setVolume(volume)
        saved = model.choices.volume
    }

    static func change(by step: Double, for model: PlayerModel) { set(self.step(model.choices.volume + step), for: model) }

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
    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep

    /// While the film is in the small window, or below a sheet, the keys are for something else.
    private var plainKeys: Bool { now.model != nil && !now.isAside && !MainWindow.shared.hasSheet }

    var body: some View {
        let model = now.model
        Group {
            Button(model?.phase == .ended ? "Play Again" : model?.paused == false ? "Pause" : "Play") { act { $0.togglePlay() } }
                .keyboardShortcut(plain(.space))
            Button("Skip Forward") { act { $0.skip(TimeInterval(step)) } }.keyboardShortcut(plain(.rightArrow))
            Button("Skip Back") { act { $0.skip(-TimeInterval(step)) } }.keyboardShortcut(plain(.leftArrow))
            Divider()
            Button("Louder") { act { Volume.change(by: 0.05, for: $0) } }.keyboardShortcut(plain(.upArrow))
            Button("Quieter") { act { Volume.change(by: -0.05, for: $0) } }.keyboardShortcut(plain(.downArrow))
            Button(model?.choices.volume == 0 ? "Unmute" : "Mute") { act { Volume.toggleMute(for: $0) } }.keyboardShortcut(plain("m"))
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
            Button("Next Sound Track") { now.press?(.sound) }.keyboardShortcut(plain("a"))
            Button("Turn Subtitles On or Off") { now.press?(.subtitles) }.keyboardShortcut(plain("v"))
            Button("Subtitles Earlier") { now.press?(.earlier) }.keyboardShortcut(plain("z"))
            Button("Subtitles Later") { now.press?(.later) }.keyboardShortcut(plain("x"))
            Divider()
            Button("Skip This Part") { now.press?(.skip) }.keyboardShortcut(plain("s"))
            Button("Next Chapter") { now.press?(.nextChapter) }.keyboardShortcut(plain(.pageDown))
            Button("Previous Chapter") { now.press?(.lastChapter) }.keyboardShortcut(plain(.pageUp))
            Button("Next Episode") { now.press?(.next) }.keyboardShortcut(plain("n"))
            Button("Episodes") { now.press?(.episodes) }.keyboardShortcut(plain("e"))
            Button("Next Picture") { now.press?(.frame) }.keyboardShortcut(plain("."))
            Button("Previous Picture") { now.press?(.lastFrame) }.keyboardShortcut(plain(","))
            Button("Start or End a Loop") { now.press?(.loop) }.keyboardShortcut(plain("b"))
            Button("Statistics") { now.press?(.statistics) }.keyboardShortcut(plain("i"))
            Divider()
            Button(model?.smallWindow == .open ? "Close Small Window" : "Open Small Window") { model?.toggleSmallWindow() }
                .keyboardShortcut("p", modifiers: [.command, .control])
            Button(MainWindow.shared.fillsScreen ? "Leave Full Screen" : "Fill the Screen") { MainWindow.shared.toggleFullScreen() }
                .keyboardShortcut(plain("f"))
            Button("Close Film") { now.close?() }
        }
        .disabled(model == nil)
    }

    private func act(_ action: (PlayerModel) -> Void) {
        guard let model = now.model else { return }
        action(model)
        now.touch?()
    }

    private func plain(_ key: KeyEquivalent) -> KeyboardShortcut? { plainKeys ? KeyboardShortcut(key, modifiers: []) : nil }
}
#endif
