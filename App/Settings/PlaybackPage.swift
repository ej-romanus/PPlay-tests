import SwiftUI

/// What the player does by itself, and what its buttons do.
struct PlaybackPage: View {
    var goBack: (() -> Void)?

    var body: some View {
        NamedPage(name: "Playback", goBack: goBack) {
            SkippingLines()
            EpisodeLines()
            PlayerLines()
            #if os(iOS)
            TouchLines()
            #endif
        }
    }
}

private struct SkippingLines: View {
    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep
    @AppStorage(PlaybackSettings.Key.openings) private var openings = SkipChoice.button
    @AppStorage(PlaybackSettings.Key.recaps) private var recaps = SkipChoice.button
    @AppStorage(PlaybackSettings.Key.credits) private var credits = SkipChoice.button
    @AppStorage(PlaybackSettings.Key.goesBack) private var goesBack = PlaybackSettings.usualStepBack

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: "Skipping") {
                Card {
                    ChoiceLine(text: "Skip buttons", choices: PlaybackSettings.skipSteps, value: $step) { "\($0) seconds" }
                    Rule()
                    skip("Openings", $openings)
                    Rule()
                    skip("Recaps", $recaps)
                    Rule()
                    skip("Credits", $credits)
                    Rule()
                    ChoiceLine(text: "Go back on resuming", choices: PlaybackSettings.stepsBack, value: $goesBack) { $0 == 0 ? "Nothing" : "\($0) seconds" }
                }
            }
            Remark("Films say in their chapters where these parts are. For the rest PPlay asks public lists, which only get the film’s number and length.")
        }
    }

    private func skip(_ text: String, _ value: Binding<SkipChoice>) -> some View {
        ChoiceLine(text: text, choices: SkipChoice.allCases, value: value, name: \.name)
    }
}

private struct EpisodeLines: View {
    @AppStorage(PlaybackSettings.Key.playsNext) private var playsNext = true
    @AppStorage(PlaybackSettings.Key.asksAfter) private var asksAfter = PlaybackSettings.usualAsking
    @AppStorage(PlaybackSettings.Key.hidesSpoilers) private var hidesSpoilers = false

    var body: some View {
        HomeSection(name: "Episodes") {
            Card {
                Toggle("Play the next one by itself", isOn: $playsNext).toggleStyle(SwitchLook())
                Rule()
                ChoiceLine(text: "Ask if you’re still there", choices: PlaybackSettings.askings, value: $asksAfter) { $0 == 0 ? "Never" : "After \($0) episodes" }
                    .disabled(!playsNext)
                Rule()
                Toggle(isOn: $hidesSpoilers) {
                    LineWords(name: "Hide spoilers", note: "Covers the picture and name of episodes you haven’t watched.")
                }
                .toggleStyle(SwitchLook())
            }
        }
    }
}

private struct PlayerLines: View {
    /// The same as `PlayerPick.saved`, which the player reads.
    @AppStorage("Player") private var player = PlayerPick.automatic
    @AppStorage(SourceAim.key) private var aim = SourceAim.quality
    @AppStorage(DataLimit.key) private var limit = DataLimit.usual
    @AppStorage(PlaybackSettings.Key.pictures) private var showsPictures = true
    @AppStorage(PlaybackSettings.Key.changesSource) private var changesSource = false

    var body: some View {
        HomeSection(name: "Player") {
            Card {
                ChoiceLine(text: "Play starts with", choices: SourceAim.allCases, value: $aim, name: \.name)
                Rule()
                ChoiceLine(text: "On mobile data", choices: DataLimit.allCases, value: $limit, name: \.name)
                Rule()
                ChoiceLine(text: "Which player", choices: PlayerPick.allCases, value: $player, name: \.name)
                Rule()
                Toggle(isOn: $changesSource) {
                    LineWords(name: "Leave a source that stalls", note: "Goes on with another one by itself. Otherwise there is a button.")
                }
                .toggleStyle(SwitchLook())
                Rule()
                Toggle(isOn: $showsPictures) {
                    LineWords(name: "Pictures on the timeline", note: "Opens the film a second time while you drag. Not for torrents.")
                }
                .toggleStyle(SwitchLook())
            }
        }
    }
}

#if os(iOS)
/// What fingers do with a film, which nothing in the player tells.
private struct TouchLines: View {
    @AppStorage(PlaybackSettings.Key.skipStep) private var step = PlaybackSettings.usualSkipStep
    @AppStorage(PlaybackSettings.Key.swipesForLevels) private var swipesForLevels = true
    @AppStorage(PlaybackSettings.Key.holdsForSpeed) private var holdsForSpeed = true

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            HomeSection(name: "Touch") {
                Card {
                    Toggle(isOn: $swipesForLevels) {
                        LineWords(name: "Swipe up or down", note: "Brightness on the left half, volume on the right.")
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    Toggle(isOn: $holdsForSpeed) {
                        LineWords(name: "Hold for double speed", note: "Slide up to keep it after letting go.")
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    InfoLine(name: "Tap twice at a side", value: "Skip \(step) seconds")
                    Rule()
                    InfoLine(name: "Tap twice in the middle", value: "Play or pause")
                    Rule()
                    InfoLine(name: "Swipe across", value: "Move through the film")
                    Rule()
                    InfoLine(name: "Tap with two fingers", value: "Play or pause")
                    Rule()
                    InfoLine(name: "Pinch", value: "Fill the screen or not")
                    Rule()
                    InfoLine(name: "Tap twice with three fingers", value: "Open More")
                }
            }
            Remark("“Lock the screen” is under More in the player. With a keyboard, hold Command to see its keys.")
        }
    }
}
#endif
