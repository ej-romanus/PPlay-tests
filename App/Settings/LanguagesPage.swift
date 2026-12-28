import SwiftUI

/// What films start with. In the player everything can still be chosen, and that stays with the film or series.
struct LanguagesPage: View {
    var goBack: (() -> Void)?

    var body: some View {
        NamedPage(name: "Languages", goBack: goBack) {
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
            HomeSection(name: "Sound") {
                Card {
                    ChoiceLine(text: "Play films in", choices: [PlaybackSettings.filmsOwn] + Spoken.choices, value: $sound) {
                        $0 == PlaybackSettings.filmsOwn ? "What the film starts with" : Spoken.name($0) ?? $0
                    }
                    Rule()
                    if sound != PlaybackSettings.filmsOwn {
                        Toggle(isOn: $prefersOriginal) {
                            LineWords(name: "Original language instead of a dub",
                                      note: shows == .never ? "Only while subtitles are on." : "A Korean film plays in Korean, for example.")
                        }
                        .toggleStyle(SwitchLook())
                        .disabled(shows == .never)
                        Rule()
                    }
                    Toggle("Japanese for anime", isOn: $japaneseAnime).toggleStyle(SwitchLook())
                }
            }
            Remark("What you pick in the player is kept for that film or series.")
        }
    }
}

private struct SubtitleLines: View {
    @AppStorage(PlaybackSettings.Key.subtitles) private var language = Spoken.own
    @AppStorage(PlaybackSettings.Key.showsSubtitles) private var shows = SubtitleChoice.always
    @AppStorage(PlaybackSettings.Key.findsSubtitles) private var findsMissing = true

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: "Subtitles") {
                Card {
                    ChoiceLine(text: "Show them", choices: SubtitleChoice.allCases, value: $shows, name: \.name)
                    Rule()
                    ChoiceLine(text: "Language", choices: Spoken.choices, value: $language) { Spoken.name($0) ?? $0 }
                    Rule()
                    Toggle(isOn: $findsMissing) {
                        LineWords(name: "Find missing ones by itself", note: "Asks your subtitle add-ons when a film has none.")
                    }
                    .toggleStyle(SwitchLook())
                }
            }
            if shows == .never { Remark("What a film says in another language still gets its words, if the film marks those.") }
        }
    }
}

private struct HelpLines: View {
    @AppStorage(PlaybackSettings.Key.subtitlesAfterSkip) private var afterSkip = false
    @AppStorage(PlaybackSettings.Key.subtitleSeconds) private var seconds = PlaybackSettings.usualSubtitleTime
    @AppStorage(PlaybackSettings.Key.subtitlesWhileMuted) private var whileMuted = true

    var body: some View {
        HomeSection(name: "Subtitles when you need them") {
            Card {
                Toggle(isOn: $afterSkip) {
                    LineWords(name: "After skipping back", note: "For a moment, even when subtitles are off.")
                }
                .toggleStyle(SwitchLook())
                Rule()
                ChoiceLine(text: "How long they stay", choices: PlaybackSettings.subtitleTimes, value: $seconds) { "\($0) seconds" }
                    .disabled(!afterSkip)
                Rule()
                Toggle("While the sound is off", isOn: $whileMuted).toggleStyle(SwitchLook())
            }
        }
    }
}
