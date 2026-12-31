import SwiftUI

/// What films start with. In the player everything can still be chosen, and that stays with the film or series.
struct LanguagesPage: View {
    var goBack: (() -> Void)?

    var body: some View {
        NamedPage(name: tr("Languages"), goBack: goBack) {
            OwnLines()
            SoundLines()
            SubtitleLines()
            HelpLines()
        }
    }
}

private struct SoundLines: View {
    @AppStorage(PlaybackSettings.Key.sound) private var sound = Spoken.own
    @AppStorage(PlaybackSettings.Key.japaneseAnime) private var japaneseAnime = true
    @AppStorage(PlaybackSettings.Key.prefersOriginal) private var prefersOriginal = true
    @AppStorage(PlaybackSettings.Key.showsSubtitles) private var shows = SubtitleChoice.always

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: tr("Audio")) {
                Card {
                    ChoiceLine(text: tr("Audio language"), choices: [PlaybackSettings.filmsOwn] + Spoken.choices, value: $sound) {
                        $0 == PlaybackSettings.filmsOwn ? tr("What the film starts with") : Spoken.name($0) ?? $0
                    }
                    Rule()
                    if sound != PlaybackSettings.filmsOwn {
                        Toggle(isOn: $prefersOriginal) {
                            LineWords(name: tr("Original language instead of a dub"),
                                      note: shows == .never ? tr("Only while subtitles are on.") : tr("A Korean film plays in Korean, for example."))
                        }
                        .toggleStyle(SwitchLook())
                        .disabled(shows == .never)
                        Rule()
                    }
                    Toggle("Japanese for anime", isOn: $japaneseAnime).toggleStyle(SwitchLook())
                }
            }
            Remark(tr("What you pick in the player is kept for that film or series."))
        }
    }
}

private struct SubtitleLines: View {
    @AppStorage(PlaybackSettings.Key.subtitles) private var language = Spoken.own
    @AppStorage(PlaybackSettings.Key.showsSubtitles) private var shows = SubtitleChoice.always
    @AppStorage(PlaybackSettings.Key.findsSubtitles) private var findsMissing = true
    /// `nil` for as the whole device has it.
    @AppStorage(PlaybackSettings.Key.wantsSounds) private var wantsSounds: Bool?

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: tr("Subtitles")) {
                Card {
                    ChoiceLine(text: tr("Show subtitles"), choices: SubtitleChoice.allCases, value: $shows, name: \.name)
                    Rule()
                    ChoiceLine(text: tr("Language"), choices: Spoken.choices, value: $language) { Spoken.name($0) ?? $0 }
                    Rule()
                    Toggle(isOn: Binding(get: { wantsSounds ?? PlaybackSettings.deviceWantsSounds }, set: { wantsSounds = $0 })) {
                        LineWords(name: tr("For the hard of hearing"), note: tr("With sounds and who is speaking, where a film has them."))
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    Toggle(isOn: $findsMissing) {
                        LineWords(name: tr("Find missing ones by itself"), note: tr("Asks OpenSubtitles and your subtitle add-ons when a film has none."))
                    }
                    .toggleStyle(SwitchLook())
                }
            }
            if shows == .never { Remark(tr("What a film says in another language still gets its words, if the film marks those.")) }
        }
    }
}

private struct HelpLines: View {
    @AppStorage(PlaybackSettings.Key.subtitlesAfterSkip) private var afterSkip = false
    @AppStorage(PlaybackSettings.Key.subtitleSeconds) private var seconds = PlaybackSettings.usualSubtitleTime
    @AppStorage(PlaybackSettings.Key.subtitlesWhileMuted) private var whileMuted = true

    var body: some View {
        HomeSection(name: tr("Subtitles when you need them")) {
            Card {
                Toggle(isOn: $afterSkip) {
                    LineWords(name: tr("After skipping back"), note: tr("For a moment, even when subtitles are off."))
                }
                .toggleStyle(SwitchLook())
                Rule()
                ChoiceLine(text: tr("How long they stay"), choices: PlaybackSettings.subtitleTimes, value: $seconds) { tr("\(count: $0) seconds") }
                    .disabled(!afterSkip)
                Rule()
                Toggle("While the sound is off", isOn: $whileMuted).toggleStyle(SwitchLook())
            }
        }
    }
}

/// The language of PPlay itself. The device keeps that for every app, so that is where it changes.
private struct OwnLines: View {
    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: tr("PPlay itself")) {
                Card {
                    Button { if let settings { openURL(settings) } } label: { Line(text: tr("Language of PPlay"), value: AppLanguage.name) }
                        .buttonStyle(.press)
                        .accessibilityHint("Opens the settings of your device")
                }
            }
            Remark(tr("Titles and stories stay in the language your add-ons have them in."))
        }
    }

    private var settings: URL? {
        #if os(macOS)
        URL(string: "x-apple.systempreferences:com.apple.Localization-Settings.extension")
        #else
        URL(string: UIApplication.openSettingsURLString)
        #endif
    }
}
