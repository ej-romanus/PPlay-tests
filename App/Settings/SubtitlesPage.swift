import SwiftUI

/// How subtitles look and where they stand.
struct SubtitlesPage: View {
    var goBack: (() -> Void)?
    @State private var look = SubtitleSettings.look()
    @State private var isUpright = false
    @AppStorage(SubtitleSettings.fitsKey) private var fitThemselves = true
    @Environment(\.measures) private var measures

    var body: some View {
        NamedPage(name: "Subtitles", goBack: goBack) {
            VStack(alignment: .leading, spacing: 13) {
                SubtitlePreview(look: look, isUpright: isUpright).padding(.horizontal, measures.margin)
                StyleTiles(style: Binding { look.style } set: { look.choose($0) }, height: 74).frame(maxWidth: 560).padding(.horizontal, measures.margin)
            }
            VStack(alignment: .leading, spacing: 13) {
                Card {
                    #if os(iOS)
                    ChoiceLine(text: "While the screen is", choices: [false, true], value: $isUpright) { $0 ? "Upright" : "Sideways" }
                    Rule()
                    #endif
                    line(StepLine(text: "Size", value: look[isUpright].sizeWords) { look[isUpright].scale += $0 * 0.05 })
                    Rule()
                    line(StepLine(text: "Height", value: look[isUpright].heightWords) { look[isUpright].up += Int($0) * 5 })
                    if !isUpright {
                        Rule()
                        line(StepLine(text: "Sideways", value: look[false].sideWords) { look[false].side += Int($0) * 5 })
                    }
                    Rule()
                    NavigationLink(value: SettingsStep.letters) { Line(text: "Letters and colours", value: look.font ?? (look.own == nil ? "Usual" : "Changed")) }
                        .buttonStyle(.press)
                    Rule()
                    line(StepLine(text: "Brightness over HDR", value: look.brightness.formatted(.percent.precision(.fractionLength(0)))) {
                        let next = look.brightness + $0 * 0.1
                        look.brightness = min(SubtitleLook.brightnesses.upperBound, max(SubtitleLook.brightnesses.lowerBound, next))
                    })
                }
                #if os(iOS)
                Remark(isUpright ? "Upright they stand in the middle of the black below the picture, never on it."
                    : "In the player you can also drag them to where you want them: Subtitles, then Style and place.")
                #endif
                Remark("Some films bring subtitles as pictures. Those only change their size and height.")
            }
            VStack(alignment: .leading, spacing: 13) {
                let styled = look.styled ?? .own
                Card {
                    ChoiceLine(text: "Those with a look of their own", choices: StyledSubtitles.allCases, value: Binding { styled } set: { look.styled = $0 }, name: \.name)
                }
                Remark("Anime often has them. \(styled.about)")
            }
            Card {
                Toggle(isOn: $fitThemselves) {
                    LineWords(name: "Fit their timing to the film", note: "Subtitles from add-ons and files move to where the film’s own subtitles are, if it has some.")
                }
                .toggleStyle(SwitchLook())
            }
        }
        .onChange(of: look) { SubtitleSettings.keep(look) }
        // The page of the letters changes it too.
        .onAppear {
            look = SubtitleSettings.look()
            _ = OwnFonts.families()
        }
    }

    private func line(_ line: StepLine) -> some View { line.padding(.horizontal, 14).padding(.vertical, 5) }
}

/// Not a real film, only as dark and as light as one.
struct SubtitlePreview: View {
    let look: SubtitleLook
    var isUpright = false
    @Environment(\.theme) private var theme

    var body: some View {
        GeometryReader { room in
            let place = look[isUpright], height = room.size.height
            let up = height * Double(MPVSubtitleRest - place.rest(isUpright: false)) / 100
            let aside = place.aside(isUpright: isUpright)
            SubtitleSample(look: look, picture: height * 1.25, scale: place.scale)
                .frame(maxWidth: room.size.width * (1 - 2 * abs(aside)))
                .offset(x: aside * room.size.width)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                .padding(.bottom, max(6, height * 0.07 + up))
        }
        .background { LinearGradient(colors: [Color(hex: "24343F"), Color(hex: "7D8C8E"), Color(hex: "2A2622")], startPoint: .topLeading, endPoint: .bottomTrailing) }
        .aspectRatio(16 / 9, contentMode: .fit)
        .frame(maxWidth: 560)
        .clipShape(.rect(cornerRadius: theme.stillCorner))
        .accessibilityHidden(true)
    }
}
