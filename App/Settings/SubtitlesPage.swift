import SwiftUI

/// How subtitles look and where they stand, for all films or for anime alone.
struct SubtitlesPage: View {
    let isAnime: Bool
    let goBack: (() -> Void)?
    @State private var look: SubtitleLook
    @State private var differs: Bool
    @State private var isUpright = false
    @AppStorage(SubtitleSettings.fitsKey) private var fitThemselves = SubtitleSettings.fitsUsually
    @AppStorage(SubtitleSettings.hidesSoundsKey) private var hidesSounds = false
    @Environment(\.measures) private var measures

    init(isAnime: Bool = false, goBack: (() -> Void)? = nil) {
        (self.isAnime, self.goBack) = (isAnime, goBack)
        _look = State(initialValue: SubtitleSettings.look(isAnime: isAnime))
        _differs = State(initialValue: SubtitleSettings.animeDiffers())
    }

    var body: some View {
        NamedPage(name: isAnime ? tr("Subtitles for anime") : tr("Subtitles"), goBack: goBack) {
            if isAnime {
                Card {
                    Toggle(isOn: $differs) {
                        LineWords(name: tr("A look of their own"), note: tr("Otherwise they look like those of all other films."))
                    }
                    .toggleStyle(SwitchLook())
                }
            }
            if !isAnime || differs { lookLines }
            if !isAnime {
                Card {
                    NavigationLink(value: SettingsStep.animeSubtitles) { Line(text: tr("Anime"), value: differs ? tr("A look of their own") : tr("Like the others")) }
                        .buttonStyle(.press)
                }
                Card {
                    Toggle(isOn: $fitThemselves) {
                        LineWords(name: tr("Fit their timing to the film"), note: tr("An AI on this device listens to the film, and moves each line from add-ons and files to where it’s spoken."))
                    }
                    .toggleStyle(SwitchLook())
                    Rule()
                    // Whoever asked for sounds and names gets them.
                    let wantsSounds = PlaybackSettings.wantsSounds()
                    Toggle(isOn: Binding { hidesSounds && !wantsSounds } set: { hidesSounds = $0 }) {
                        LineWords(name: tr("Hide sounds and names"), note: tr("Leaves only what is said, where subtitles also describe sounds."))
                    }
                    .toggleStyle(SwitchLook())
                    .disabled(wantsSounds)
                    .opacity(wantsSounds ? 0.5 : 1)
                }
            }
        }
        .onChange(of: differs) {
            guard isAnime else { return }
            SubtitleSettings.setAnimeDiffers(differs)
            look = SubtitleSettings.look(isAnime: true)
        }
        .onChange(of: look) { if !isAnime || differs { SubtitleSettings.keep(look, isAnime: isAnime) } }
        // The pages behind this one change these too.
        .onAppear {
            look = SubtitleSettings.look(isAnime: isAnime)
            differs = SubtitleSettings.animeDiffers()
        }
    }

    @ViewBuilder private var lookLines: some View {
        VStack(alignment: .leading, spacing: 13) {
            SubtitlePreview(look: look, isUpright: isUpright).padding(.horizontal, measures.margin)
            StyleTiles(style: Binding { look.style } set: { look.choose($0) }, height: 74).frame(maxWidth: 560).padding(.horizontal, measures.margin)
        }
        VStack(alignment: .leading, spacing: 13) {
            Card {
                #if os(iOS)
                ChoiceLine(text: tr("While the screen is"), choices: [false, true], value: $isUpright) { $0 ? tr("Upright") : tr("Sideways") }
                Rule()
                #endif
                line(StepLine(text: tr("Size"), value: look[isUpright].sizeWords) { look[isUpright].grow($0) })
                Rule()
                line(StepLine(text: tr("Height"), value: look[isUpright].heightWords) { step in
                    if look[isUpright].isFree { look[isUpright].step(down: -2 * step, isUpright: isUpright) } else { look[isUpright].up += Int(step) * 5 }
                })
                if !isUpright || look[true].isFree {
                    Rule()
                    line(StepLine(text: tr("Sideways", "place"), value: look[isUpright].sideWords) { step in
                        if look[isUpright].isFree { look[isUpright].step(right: 2 * step, isUpright: isUpright) } else { look[false].side += Int(step) * 5 }
                    })
                }
                if look[isUpright].isFree {
                    Rule()
                    line(StepLine(text: tr("Width"), value: look[isUpright].wideWords) { look[isUpright].widen($0, isUpright: isUpright) })
                    Rule()
                    Button { look[isUpright] = .init(scale: look[isUpright].scale) } label: { Line(text: tr("Back to the usual place"), opens: false) }.buttonStyle(.press)
                }
                Rule()
                NavigationLink(value: isAnime ? SettingsStep.animeLetters : .letters) { Line(text: tr("Letters and colours"), value: look.font ?? (look.own == nil ? tr("Usual") : tr("Changed"))) }
                    .buttonStyle(.press)
                Rule()
                line(StepLine(text: tr("Brightness over HDR"), value: look.brightness.formatted(.percent.precision(.fractionLength(0)))) {
                    let next = look.brightness + $0 * 0.1
                    look.brightness = min(SubtitleLook.brightnesses.upperBound, max(SubtitleLook.brightnesses.lowerBound, next))
                })
            }
            #if os(iOS)
            Remark(isUpright ? tr("Upright they stand in the black below the picture, until you drag them somewhere else in the player.")
                : tr("In the player you can also drag them to where you want them: Subtitles, then Style and place."))
            #endif
            Remark(tr("Some films bring subtitles as pictures. Those only change their size and place."))
        }
        VStack(alignment: .leading, spacing: 13) {
            let styled = look.styled ?? .own
            Card {
                ChoiceLine(text: tr("Those with a look of their own"), choices: StyledSubtitles.allCases, value: Binding { styled } set: { look.styled = $0 }, name: \.name)
            }
            Remark(tr("Anime often has them. \(styled.about)"))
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
            let usual = SubtitleSpot.foot(x: (0.5 + place.aside(isUpright: isUpright)) * room.size.width, y: height - max(6, height * 0.07 + up))
            let spot: SubtitleSpot = if let x = place.x, let y = place.y { .share(x: x, y: y) } else { usual }
            SubtitleBlock(look: look, screen: room.size, picture: height * 1.25, scale: place.scale, wide: place.wide, spot: spot)
        }
        .background { LinearGradient(colors: [Color(hex: "24343F"), Color(hex: "7D8C8E"), Color(hex: "2A2622")], startPoint: .topLeading, endPoint: .bottomTrailing) }
        .aspectRatio(16 / 9, contentMode: .fit)
        .frame(maxWidth: 560)
        .clipShape(.rect(cornerRadius: theme.stillCorner))
        .accessibilityHidden(true)
    }
}
