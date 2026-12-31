import SwiftUI

/// What the player does by itself, and what its buttons do.
struct PlaybackPage: View {
    var goBack: (() -> Void)?

    var body: some View {
        NamedPage(name: tr("Playback"), goBack: goBack) {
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
            HomeSection(name: tr("Skipping")) {
                Card {
                    ChoiceLine(text: tr("Skip buttons"), choices: PlaybackSettings.skipSteps, value: $step) { tr("\(count: $0) seconds") }
                    Rule()
                    skip(tr("Openings"), $openings)
                    Rule()
                    skip(tr("Recaps"), $recaps)
                    Rule()
                    skip(tr("Credits"), $credits)
                    Rule()
                    ChoiceLine(text: tr("Go back on resuming"), choices: PlaybackSettings.stepsBack, value: $goesBack) { $0 == 0 ? tr("Nothing") : tr("\(count: $0) seconds") }
                }
            }
            Remark(tr("Films say in their chapters where these parts are. For the rest PPlay asks public lists, which only get the film’s number and length."))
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
        HomeSection(name: tr("Episodes")) {
            Card {
                Toggle("Play the next one by itself", isOn: $playsNext).toggleStyle(SwitchLook())
                Rule()
                ChoiceLine(text: tr("Ask if you’re still there"), choices: PlaybackSettings.askings, value: $asksAfter) { $0 == 0 ? tr("Never") : tr("After \(count: $0) episodes") }
                    .disabled(!playsNext)
                Rule()
                Toggle(isOn: $hidesSpoilers) {
                    LineWords(name: tr("Hide spoilers"), note: tr("Covers the picture and name of episodes you haven’t watched."))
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
    @AppStorage(PlaybackSettings.Key.opensSideways) private var opensSideways = false

    var body: some View {
        HomeSection(name: tr("Player")) {
            Card {
                ChoiceLine(text: tr("Play starts with"), choices: SourceAim.allCases, value: $aim, name: \.name)
                Rule()
                ChoiceLine(text: tr("On mobile data"), choices: DataLimit.allCases, value: $limit, name: \.name)
                Rule()
                ChoiceLine(text: tr("Which player"), choices: PlayerPick.allCases, value: $player, name: \.name)
                Rule()
                Toggle(isOn: $changesSource) {
                    LineWords(name: tr("Leave a source that stalls"), note: tr("Goes on with another one by itself. Otherwise there is a button."))
                }
                .toggleStyle(SwitchLook())
                Rule()
                Toggle(isOn: $showsPictures) {
                    LineWords(name: tr("Pictures on the timeline"), note: tr("Opens the film a second time while you drag. Not for torrents."))
                }
                .toggleStyle(SwitchLook())
                #if os(iOS)
                if !Device.canHavePointer {
                    Rule()
                    Toggle(isOn: $opensSideways) { LineWords(name: tr("Films open sideways"), note: tr("Also while the rotation is locked.")) }.toggleStyle(SwitchLook())
                }
                #endif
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
            HomeSection(name: tr("Touch")) {
                Card {
                    Toggle(isOn: $swipesForLevels) {
                        LineWords(name: tr("Swipe up or down"), note: tr("Brightness on the left half, volume on the right."))
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    Toggle(isOn: $holdsForSpeed) {
                        LineWords(name: tr("Hold for double speed"), note: tr("Slide up to keep it after letting go."))
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    InfoLine(name: tr("Swipe down in the middle"), value: tr("Close the film"))
                    Rule()
                    InfoLine(name: tr("Tap twice at a side"), value: tr("Skip \(count: step) seconds"))
                    Rule()
                    InfoLine(name: tr("Tap twice in the middle"), value: tr("Play or pause"))
                    Rule()
                    InfoLine(name: tr("Swipe across"), value: tr("Move through the film"))
                    Rule()
                    InfoLine(name: tr("Tap with two fingers"), value: tr("Play or pause"))
                    if Device.canHavePointer {
                        Rule()
                        InfoLine(name: tr("Click with a trackpad"), value: tr("Play or pause"))
                    }
                    Rule()
                    InfoLine(name: tr("Pinch"), value: tr("Fill the screen or not"))
                    Rule()
                    InfoLine(name: tr("Tap twice with three fingers"), value: tr("Open More"))
                }
            }
            Remark(tr("“Lock the screen” is under More in the player. With a keyboard, hold Command to see its keys."))
        }
    }
}
#endif
