import Foundation
import Testing
@testable import PPlay

struct ThemeTests {
    /// What the design's own `theme-maths.mjs` gives for every theme, with a few tints and accents. Only the colours over artwork are
    /// brighter than there, where a line would not show how far someone is.
    @Test func coloursAreTheDesigns() throws {
        for line in Self.design.split(separator: "\n") {
            let values = line.split(separator: ",", omittingEmptySubsequences: false).map(String.init)
            let name = try #require(Theme.Name(rawValue: values[0]))
            let theme = Theme(name, tint: Tone(read: values[1]), accent: Tone(read: values[2]))
            let found = [theme.background, theme.text, theme.muted, theme.line, theme.surface, theme.sheet, theme.bar, theme.accent,
                         theme.onAccent, theme.ink, theme.selected, theme.heroPlay, theme.onHeroPlay, theme.heroButton, theme.onHeroButton,
                         theme.dockAccent].map(\.hex) + [theme.edge?.hex ?? ""]
            #expect(found == Array(values[3...]), "\(line)")
        }
    }

    @Test func theBarAtTheTopTakesTheArtworksColour() {
        for tint in ["#111B1C", "#1C0F0A", "#0A1A2B", "#280809", "#0E1C08", "#1A1220"] {
            let theme = Theme(.cinema, tint: Tone(tint))
            #expect(theme.glow.luminance > theme.background.luminance * 2)
            #expect(theme.text.contrast(with: theme.glow) >= 7)
            // What is chosen stands in the page's colour on the text's.
            #expect(theme.background.contrast(with: theme.text) >= 7)
        }
        for name in Theme.Name.allCases { #expect(Theme(name).glow == Theme(name).background) }
        #expect(Theme(.drivein, tint: Tone("#280809")).glow == Theme(.drivein).background)
    }

    /// Blue and red would be several times as loud as a green otherwise.
    @Test func noHueShoutsAroundTheArtwork() {
        func chroma(_ tone: Tone) -> Double {
            // The strongest that is let through unchanged.
            var low = 0.0, high = 0.4
            for _ in 0..<24 {
                let middle = (low + high) / 2
                if tone.softened(chroma: middle) == tone { high = middle } else { low = middle }
            }
            return high
        }
        for place in 0..<24 {
            let tint = Tint.tone(hue: Double(place) / 24, strength: 0.55, brightness: 0.0095), theme = Theme(.cinema, tint: tint)
            #expect(chroma(theme.glow) <= 0.115)
            #expect(theme.text.contrast(with: theme.glow) >= 7)
            #expect(theme.glow.luminance > theme.background.luminance * 2)
        }
        // A quiet one stays exactly as it is, and a softened one keeps its hue.
        #expect(Theme(.cinema, tint: Tone("#111B1C")).glow == Tone("#111B1C").lit(by: 2.1, strength: 1.3))
        #expect(Tone("#808080").softened(chroma: 0) == Tone("#808080"))
        let blue = Tone("#1C1C9A").softened(chroma: 0.11)
        #expect(blue.blue > 90 && blue.blue < 130 && blue.blue > blue.green && blue.green > blue.red)
    }

    /// Around the look back at a year, which is dark in the light themes too.
    @MainActor @Test func theBarCanBeReadBesideADarkPage() throws {
        let look = Look(saved: try #require(UserDefaults(suiteName: "ThemeTests." + UUID().uuidString)))
        for name in Theme.Name.allCases {
            look.name = name
            for tone in ["#1F3B3B", "#5A2814"] {
                look.barTone = Tone(tone)
                #expect(look.barTheme.ink.contrast(with: Tone(tone)) >= 4.5 && look.barTheme.text.contrast(with: Tone(tone)) >= 4.5, "\(name), \(tone)")
            }
        }
    }

    @Test func wordsCanBeReadWithAnyAccent() {
        for name in Theme.Name.allCases {
            for accent in ["#000000", "#FFFFFF", "#808080", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#EEF4F1"] {
                let theme = Theme(name, accent: Tone(accent))
                for surface in [theme.background, theme.surface, theme.sheet, theme.bar] {
                    #expect(theme.ink.contrast(with: surface) >= 4.5)
                    #expect(theme.text.contrast(with: surface) >= 4.5)
                    #expect(theme.muted.contrast(with: surface) >= 4.5)
                }
                #expect(theme.onAccent.contrast(with: theme.accent) >= 4.5)
            }
        }
    }

    @Test func moreContrastMakesQuietWordsClearer() {
        for name in Theme.Name.allCases {
            let theme = Theme(name), clearer = theme.clearer
            #expect(clearer.muted.contrast(with: theme.background) >= 7 && clearer.muted.contrast(with: theme.surface) >= 7)
            #expect(clearer.muted.contrast(with: theme.background) > theme.muted.contrast(with: theme.background))
            #expect(clearer.line.contrast(with: theme.background) > theme.line.contrast(with: theme.background))
            // Quiet words are still quieter than the others.
            #expect(clearer.muted != theme.text)
        }
    }

    /// Reduce Transparency: what is written on has a colour of its own, and words over any picture can be read.
    @Test func lessTransparencyLeavesNothingShowingThrough() {
        for name in Theme.Name.allCases {
            let theme = Theme(name), solid = theme.solid, film = solid.onFilm
            #expect(solid.isSolid && !theme.isSolid)
            #expect([solid.veil(0.3), solid.faint(0.1), solid.rest, solid.dockTrack, solid.dockLoaded, film.surface, film.muted].allSatisfy { $0.opacity == 1 })
            #expect(film.text.contrast(with: film.surface) >= 7 && film.muted.contrast(with: film.surface) >= 4.5)
            #expect(solid.rest.contrast(with: .black) >= 3)
            // The page itself stays as it is.
            #expect(solid.background == theme.background && solid.text == theme.text && solid.faint(0.1) != solid.background)
            for (before, after) in zip([theme.heroFade] + theme.heroWideFades + [theme.posterFade], [solid.heroFade] + solid.heroWideFades + [solid.posterFade]) {
                #expect(zip(before.stops, after.stops).allSatisfy { $1.tone.opacity >= $0.tone.opacity && ($0.tone.opacity > 0) == ($1.tone.opacity > 0) })
            }
            #expect(solid.clearer.isSolid && theme.clearer.solid == solid.clearer)
        }
    }

    /// The film shows through the sheet with the tracks, also a white one.
    @Test func wordsCanBeReadOverTheFilm() {
        for name in Theme.Name.allCases {
            #expect(Theme(name).onFilm.text.contrast(with: Tone.white.mixed(with: .black, by: TracksPanel.shade)) >= 4.5)
        }
    }

    /// Also the film's white, dimmed around a panel, and a button of any colour.
    @Test func panelsOverTheFilmCanBeRead() {
        for name in Theme.Name.allCases {
            for accent in [nil, "#000000", "#0A7B53", "#1B1B4F", "#FFFF00"] {
                let theme = Theme(name, accent: accent.map { Tone($0) }).onPanel
                let bright = Tone.white.mixed(with: .black, by: 0.4).mixed(with: .black, by: Theme.panelShade)
                #expect(theme.text.contrast(with: bright) >= 7 && !theme.isLight)
                #expect(theme.accent.contrast(with: theme.background) >= 4.5 && theme.onAccent.contrast(with: theme.accent) >= 4.5)
            }
        }
    }

    /// Over artwork: how far someone is against the rest of the line on a dark picture, and the words on the button that plays.
    @Test @MainActor func progressStandsOutOverArtwork() {
        let rest = Tone.black.mixed(with: .white, by: Theme(.cinema).rest.opacity)
        for name in Theme.Name.allCases {
            for accent in [nil] + Look.accents.map({ Optional($0.tone) }) + [Tone("#0A7B53"), Tone("#7F7F7F")] {
                let theme = Theme(name, accent: accent)
                #expect(theme.heroPlay.contrast(with: rest) >= 3, "\(name) \(accent?.hex ?? "")")
                #expect(theme.onHeroPlay.contrast(with: theme.heroPlay) >= 4.5 && theme.onHeroMain.contrast(with: theme.heroMain) >= 4.5)
            }
            // The button beside it is quieter.
            let theme = Theme(name)
            #expect(theme.heroMain.luminance > theme.heroButton.luminance * 3)
            #expect(theme.onHeroButton.contrast(with: theme.heroButton) >= 4.5)
        }
    }

    /// Also while it can't be pressed: then it is quieter, but no field.
    @Test func theMainButtonIsSeenAsOne() {
        for name in Theme.Name.allCases {
            let theme = Theme(name)
            #expect(theme.onMain.contrast(with: theme.mainBack) >= 4.5)
            #expect(theme.mainOff.contrast(with: theme.surface) >= 1.5 && theme.onMainOff.contrast(with: theme.mainOff) >= 3, "\(name)")
            #expect(theme.mainOff.contrast(with: theme.background) < theme.mainBack.contrast(with: theme.background))
        }
        #expect(Theme(.cinema, accent: Tone("#FFB931")).mainBack == .white && Theme(.blackout, accent: Tone("#FFB931")).mainBack == Tone("#FFB931"))
    }

    /// What is chosen among a few stands in the page's colour on the text's, also in a panel over the film.
    @Test func whatIsChosenCanBeRead() {
        for name in Theme.Name.allCases {
            for theme in [Theme(name), Theme(name).onPanel, Theme(name).solid.onPanel] { #expect(theme.background.contrast(with: theme.text) >= 4.5) }
        }
    }

    @Test func wordsThatTakeSomethingAwayCanBeRead() {
        for name in Theme.Name.allCases {
            for theme in [Theme(name), Theme(name, tint: Tone("#25150C")), Theme(name).onPanel] {
                #expect(theme.danger.contrast(with: theme.background) >= 4.5)
                if theme.surface.opacity == 1 { #expect(theme.danger.contrast(with: theme.surface) >= 4.5, "\(name)") }
                #expect(theme.danger != theme.ink)
            }
        }
    }

    @Test func onlyCinemaTakesTheTintOfATitle() {
        let tint = Tone("#0F1B1C")
        #expect(Theme(.cinema, tint: tint).background == tint)
        for name in Theme.Name.allCases where name != .cinema { #expect(Theme(name, tint: tint) == Theme(name)) }
    }

    @Test func savedColoursThatMakeNoSenseAreIgnored() {
        #expect(Tone(read: "red") == nil)
        #expect(Tone(read: "#12345") == nil)
        #expect(Tone(read: "#GGGGGG") == nil)
        #expect(Tone(read: "#0a7b53")?.hex == "#0A7B53")
    }

    @Test func titlesTakeTheLargestSizeThatFitsTwoLines() {
        #expect(TitleFit(words: [100, 100], space: 10, width: 300) == TitleFit(words: [90], space: 10, width: 300))
        let two = TitleFit(words: [180, 180], space: 10, width: 200)
        #expect(two.size == 1 && two.firstLine == 1)
        // The most even break, not the longest first line.
        let even = TitleFit(words: [60, 100, 60, 100], space: 10, width: 250)
        #expect(even.size == 1 && even.firstLine == 2)
        let smaller = TitleFit(words: [280], space: 10, width: 200)
        #expect(smaller.size == 0.7 && smaller.firstLine == nil)
        #expect(TitleFit(words: [900], space: 10, width: 200) == TitleFit(words: [901], space: 10, width: 200))
        #expect(TitleFit(words: [], space: 10, width: 200).size == 1)
    }

    private static let design = """
        cinema,,,#0E1316,#F6F8F8,#ACAFB0,#323639,#212629,#1A1F22,#262B2D,#FF6B95,#160A10,#FF86A8,#49353E,#FF6B95,#160A10,#3E4245,#FFFFFF,#FF6B95,
        cinema,,#FF6A4D,#0E1316,#F6F8F8,#ACAFB0,#323639,#212629,#1A1F22,#262B2D,#FF6A4D,#160A10,#FF856D,#493532,#FF6A4D,#160A10,#3E4245,#FFFFFF,#FF6A4D,
        cinema,,#FFB931,#0E1316,#F6F8F8,#ACAFB0,#323639,#212629,#1A1F22,#262B2D,#FFB931,#160A10,#FFB931,#49422E,#FFB931,#160A10,#3E4245,#FFFFFF,#FFB931,
        cinema,,#4FD6B4,#0E1316,#F6F8F8,#ACAFB0,#323639,#212629,#1A1F22,#262B2D,#4FD6B4,#160A10,#4FD6B4,#2D4643,#4FD6B4,#160A10,#3E4245,#FFFFFF,#4FD6B4,
        cinema,,#5CB8FF,#0E1316,#F6F8F8,#ACAFB0,#323639,#212629,#1A1F22,#262B2D,#5CB8FF,#160A10,#5CB8FF,#2F424F,#5CB8FF,#160A10,#3E4245,#FFFFFF,#5CB8FF,
        cinema,,#B794FF,#0E1316,#F6F8F8,#ACAFB0,#323639,#212629,#1A1F22,#262B2D,#B794FF,#160A10,#C4A7FF,#3D3C4F,#B794FF,#160A10,#3E4245,#FFFFFF,#B794FF,
        cinema,,#101010,#0E1316,#F6F8F8,#ACAFB0,#323639,#212629,#1A1F22,#262B2D,#101010,#FFFFFF,#939393,#222728,#212629,#F6F8F8,#3E4245,#FFFFFF,#101010,#939393
        cinema,,#EEF4F1,#0E1316,#F6F8F8,#ACAFB0,#323639,#212629,#1A1F22,#262B2D,#EEF4F1,#160A10,#EEF4F1,#464B4C,#EEF4F1,#160A10,#3E4245,#FFFFFF,#EEF4F1,
        cinema,,#7F7F7F,#0E1316,#F6F8F8,#ACAFB0,#323639,#212629,#1A1F22,#262B2D,#7F7F7F,#160A10,#A9A9A9,#34383A,#9C9C9C,#160A10,#3E4245,#FFFFFF,#7F7F7F,
        cinema,#0f1b1c,,#0F1B1C,#F6F8F8,#ACB1B2,#333D3E,#222D2E,#1B2627,#273233,#FF6B95,#160A10,#FF86A8,#4A3B43,#FF6B95,#160A10,#3F4949,#FFFFFF,#FF6B95,
        cinema,#0f1b1c,#FF6A4D,#0F1B1C,#F6F8F8,#ACB1B2,#333D3E,#222D2E,#1B2627,#273233,#FF6A4D,#160A10,#FF9B87,#4A3B37,#FF6A4D,#160A10,#3F4949,#FFFFFF,#FF6A4D,
        cinema,#0f1b1c,#FFB931,#0F1B1C,#F6F8F8,#ACB1B2,#333D3E,#222D2E,#1B2627,#273233,#FFB931,#160A10,#FFB931,#4A4833,#FFB931,#160A10,#3F4949,#FFFFFF,#FFB931,
        cinema,#0f1b1c,#4FD6B4,#0F1B1C,#F6F8F8,#ACB1B2,#333D3E,#222D2E,#1B2627,#273233,#4FD6B4,#160A10,#4FD6B4,#2D4C48,#4FD6B4,#160A10,#3F4949,#FFFFFF,#4FD6B4,
        cinema,#0f1b1c,#5CB8FF,#0F1B1C,#F6F8F8,#ACB1B2,#333D3E,#222D2E,#1B2627,#273233,#5CB8FF,#160A10,#79C5FF,#2F4754,#5CB8FF,#160A10,#3F4949,#FFFFFF,#5CB8FF,
        cinema,#0f1b1c,#B794FF,#0F1B1C,#F6F8F8,#ACB1B2,#333D3E,#222D2E,#1B2627,#273233,#B794FF,#160A10,#C4A7FF,#3E4254,#B794FF,#160A10,#3F4949,#FFFFFF,#B794FF,
        cinema,#0f1b1c,#101010,#0F1B1C,#F6F8F8,#ACB1B2,#333D3E,#222D2E,#1B2627,#273233,#101010,#FFFFFF,#A6A6A6,#232D2D,#222D2E,#F6F8F8,#3F4949,#FFFFFF,#101010,#A6A6A6
        cinema,#0f1b1c,#EEF4F1,#0F1B1C,#F6F8F8,#ACB1B2,#333D3E,#222D2E,#1B2627,#273233,#EEF4F1,#160A10,#EEF4F1,#475151,#EEF4F1,#160A10,#3F4949,#FFFFFF,#EEF4F1,
        cinema,#0f1b1c,#7F7F7F,#0F1B1C,#F6F8F8,#ACB1B2,#333D3E,#222D2E,#1B2627,#273233,#7F7F7F,#160A10,#A9A9A9,#353E3F,#9C9C9C,#160A10,#3F4949,#FFFFFF,#7F7F7F,
        cinema,#25150c,,#25150C,#F6F8F8,#B3AFAC,#463830,#36281F,#302118,#3B2C24,#FF6B95,#160A10,#FF9CB8,#5A3636,#FF6B95,#160A10,#51443D,#FFFFFF,#FF6B95,
        cinema,#25150c,#FF6A4D,#25150C,#F6F8F8,#B3AFAC,#463830,#36281F,#302118,#3B2C24,#FF6A4D,#160A10,#FF9B87,#5A362B,#FF6A4D,#160A10,#51443D,#FFFFFF,#FF6A4D,
        cinema,#25150c,#FFB931,#25150C,#F6F8F8,#B3AFAC,#463830,#36281F,#302118,#3B2C24,#FFB931,#160A10,#FFB931,#5A4326,#FFB931,#160A10,#51443D,#FFFFFF,#FFB931,
        cinema,#25150c,#4FD6B4,#25150C,#F6F8F8,#B3AFAC,#463830,#36281F,#302118,#3B2C24,#4FD6B4,#160A10,#4FD6B4,#3E473B,#4FD6B4,#160A10,#51443D,#FFFFFF,#4FD6B4,
        cinema,#25150c,#5CB8FF,#25150C,#F6F8F8,#B3AFAC,#463830,#36281F,#302118,#3B2C24,#5CB8FF,#160A10,#5CB8FF,#404247,#5CB8FF,#160A10,#51443D,#FFFFFF,#5CB8FF,
        cinema,#25150c,#B794FF,#25150C,#F6F8F8,#B3AFAC,#463830,#36281F,#302118,#3B2C24,#B794FF,#160A10,#C4A7FF,#4F3D47,#B794FF,#160A10,#51443D,#FFFFFF,#B794FF,
        cinema,#25150c,#101010,#25150C,#F6F8F8,#B3AFAC,#463830,#36281F,#302118,#3B2C24,#101010,#FFFFFF,#A6A6A6,#342821,#36281F,#F6F8F8,#51443D,#FFFFFF,#101010,#A6A6A6
        cinema,#25150c,#EEF4F1,#25150C,#F6F8F8,#B3AFAC,#463830,#36281F,#302118,#3B2C24,#EEF4F1,#160A10,#EEF4F1,#584C45,#EEF4F1,#160A10,#51443D,#FFFFFF,#EEF4F1,
        cinema,#25150c,#7F7F7F,#25150C,#F6F8F8,#B3AFAC,#463830,#36281F,#302118,#3B2C24,#7F7F7F,#160A10,#A9A9A9,#463933,#9C9C9C,#160A10,#51443D,#FFFFFF,#7F7F7F,
        cinema,#16133b,,#16133B,#F6F8F8,#AEAFBC,#393658,#29264B,#221F45,#2D2B4F,#FF6B95,#160A10,#FF86A8,#4F355A,#FF6B95,#160A10,#454262,#FFFFFF,#FF6B95,
        cinema,#16133b,#FF6A4D,#16133B,#F6F8F8,#AEAFBC,#393658,#29264B,#221F45,#2D2B4F,#FF6A4D,#160A10,#FF9B87,#4F354F,#FF6A4D,#160A10,#454262,#FFFFFF,#FF6A4D,
        cinema,#16133b,#FFB931,#16133B,#F6F8F8,#AEAFBC,#393658,#29264B,#221F45,#2D2B4F,#FFB931,#160A10,#FFB931,#4F424A,#FFB931,#160A10,#454262,#FFFFFF,#FFB931,
        cinema,#16133b,#4FD6B4,#16133B,#F6F8F8,#AEAFBC,#393658,#29264B,#221F45,#2D2B4F,#4FD6B4,#160A10,#4FD6B4,#32465F,#4FD6B4,#160A10,#454262,#FFFFFF,#4FD6B4,
        cinema,#16133b,#5CB8FF,#16133B,#F6F8F8,#AEAFBC,#393658,#29264B,#221F45,#2D2B4F,#5CB8FF,#160A10,#79C5FF,#35426B,#5CB8FF,#160A10,#454262,#FFFFFF,#5CB8FF,
        cinema,#16133b,#B794FF,#16133B,#F6F8F8,#AEAFBC,#393658,#29264B,#221F45,#2D2B4F,#B794FF,#160A10,#C4A7FF,#433C6B,#B794FF,#160A10,#454262,#FFFFFF,#B794FF,
        cinema,#16133b,#101010,#16133B,#F6F8F8,#AEAFBC,#393658,#29264B,#221F45,#2D2B4F,#101010,#FFFFFF,#A6A6A6,#282745,#29264B,#F6F8F8,#454262,#FFFFFF,#101010,#A6A6A6
        cinema,#16133b,#EEF4F1,#16133B,#F6F8F8,#AEAFBC,#393658,#29264B,#221F45,#2D2B4F,#EEF4F1,#160A10,#EEF4F1,#4C4B69,#EEF4F1,#160A10,#454262,#FFFFFF,#EEF4F1,
        cinema,#16133b,#7F7F7F,#16133B,#F6F8F8,#AEAFBC,#393658,#29264B,#221F45,#2D2B4F,#7F7F7F,#160A10,#A9A9A9,#3A3857,#9C9C9C,#160A10,#454262,#FFFFFF,#7F7F7F,
        blackout,,,#000000,#F2F2F2,#A3A3A3,#2E2E2E,#161616,#0C0C0C,#000000,#FFFFFF,#160A10,#FFFFFF,#292929,#FFFFFF,#160A10,#262626,#FFFFFF,#FFFFFF,
        blackout,,#FF6A4D,#000000,#F2F2F2,#A3A3A3,#2E2E2E,#161616,#0C0C0C,#000000,#FF6A4D,#160A10,#FF6A4D,#29110C,#FF6A4D,#160A10,#262626,#FFFFFF,#FF6A4D,
        blackout,,#FFB931,#000000,#F2F2F2,#A3A3A3,#2E2E2E,#161616,#0C0C0C,#000000,#FFB931,#160A10,#FFB931,#291E08,#FFB931,#160A10,#262626,#FFFFFF,#FFB931,
        blackout,,#4FD6B4,#000000,#F2F2F2,#A3A3A3,#2E2E2E,#161616,#0C0C0C,#000000,#4FD6B4,#160A10,#4FD6B4,#0D221D,#4FD6B4,#160A10,#262626,#FFFFFF,#4FD6B4,
        blackout,,#5CB8FF,#000000,#F2F2F2,#A3A3A3,#2E2E2E,#161616,#0C0C0C,#000000,#5CB8FF,#160A10,#5CB8FF,#0F1D29,#5CB8FF,#160A10,#262626,#FFFFFF,#5CB8FF,
        blackout,,#B794FF,#000000,#F2F2F2,#A3A3A3,#2E2E2E,#161616,#0C0C0C,#000000,#B794FF,#160A10,#B794FF,#1D1829,#B794FF,#160A10,#262626,#FFFFFF,#B794FF,
        blackout,,#101010,#000000,#F2F2F2,#A3A3A3,#2E2E2E,#161616,#0C0C0C,#000000,#101010,#FFFFFF,#939393,#030303,#161616,#F2F2F2,#262626,#FFFFFF,#101010,#939393
        blackout,,#EEF4F1,#000000,#F2F2F2,#A3A3A3,#2E2E2E,#161616,#0C0C0C,#000000,#EEF4F1,#160A10,#EEF4F1,#262727,#EEF4F1,#160A10,#262626,#FFFFFF,#EEF4F1,
        blackout,,#7F7F7F,#000000,#F2F2F2,#A3A3A3,#2E2E2E,#161616,#0C0C0C,#000000,#7F7F7F,#160A10,#969696,#141414,#9C9C9C,#160A10,#262626,#FFFFFF,#7F7F7F,
        daylight,,,#EEF4F1,#11211B,#4E6159,#D0DCD6,#FFFFFF,#F7FAF9,#FFFFFF,#0A7B53,#FFFFFF,#086544,#D8EAE3,#34C08D,#160A10,#2F3D37,#FFFFFF,#086544,
        daylight,,#FF6A4D,#EEF4F1,#11211B,#4E6159,#D0DCD6,#FFFFFF,#F7FAF9,#FFFFFF,#FF6A4D,#160A10,#AB4734,#FFE7E3,#FF6A4D,#160A10,#2F3D37,#FFFFFF,#AB4734,#AB4734
        daylight,,#FFB931,#EEF4F1,#11211B,#4E6159,#D0DCD6,#FFFFFF,#F7FAF9,#FFFFFF,#FFB931,#160A10,#8C671B,#FFF4DE,#FFB931,#160A10,#2F3D37,#FFFFFF,#8C671B,#8C671B
        daylight,,#4FD6B4,#EEF4F1,#11211B,#4E6159,#D0DCD6,#FFFFFF,#F7FAF9,#FFFFFF,#4FD6B4,#160A10,#2B7663,#E3F8F3,#4FD6B4,#160A10,#2F3D37,#FFFFFF,#2B7663,#2B7663
        daylight,,#5CB8FF,#EEF4F1,#11211B,#4E6159,#D0DCD6,#FFFFFF,#F7FAF9,#FFFFFF,#5CB8FF,#160A10,#33668C,#E5F4FF,#5CB8FF,#160A10,#2F3D37,#FFFFFF,#33668C,#33668C
        daylight,,#B794FF,#EEF4F1,#11211B,#4E6159,#D0DCD6,#FFFFFF,#F7FAF9,#FFFFFF,#B794FF,#160A10,#65518C,#F3EEFF,#B794FF,#160A10,#2F3D37,#FFFFFF,#65518C,#65518C
        daylight,,#101010,#EEF4F1,#11211B,#4E6159,#D0DCD6,#FFFFFF,#F7FAF9,#FFFFFF,#101010,#FFFFFF,#101010,#D9D9D9,#FFFFFF,#11211B,#2F3D37,#FFFFFF,#101010,
        daylight,,#EEF4F1,#EEF4F1,#11211B,#4E6159,#D0DCD6,#FFFFFF,#F7FAF9,#FFFFFF,#EEF4F1,#160A10,#6B6E6D,#FCFDFD,#EEF4F1,#160A10,#2F3D37,#FFFFFF,#6B6E6D,#6B6E6D
        daylight,,#7F7F7F,#EEF4F1,#11211B,#4E6159,#D0DCD6,#FFFFFF,#F7FAF9,#FFFFFF,#7F7F7F,#160A10,#686868,#EBEBEB,#9C9C9C,#160A10,#2F3D37,#FFFFFF,#686868,
        drivein,,,#0C1D33,#FFF3DC,#B7C3D3,#2D4869,#172E4A,#11253F,#1A3352,#5FE3C4,#160A10,#5FE3C4,#254F64,#5FE3C4,#160A10,#28466B,#FFF3DC,#5FE3C4,
        drivein,,#FF6A4D,#0C1D33,#FFF3DC,#B7C3D3,#2D4869,#172E4A,#11253F,#1A3352,#FF6A4D,#160A10,#FF9B87,#3F3C51,#FF6A4D,#160A10,#28466B,#FFF3DC,#FF9B87,
        drivein,,#FFB931,#0C1D33,#FFF3DC,#B7C3D3,#2D4869,#172E4A,#11253F,#1A3352,#FFB931,#160A10,#FFB931,#3F484D,#FFB931,#160A10,#28466B,#FFF3DC,#FFB931,
        drivein,,#4FD6B4,#0C1D33,#FFF3DC,#B7C3D3,#2D4869,#172E4A,#11253F,#1A3352,#4FD6B4,#160A10,#4FD6B4,#224D62,#4FD6B4,#160A10,#28466B,#FFF3DC,#4FD6B4,
        drivein,,#5CB8FF,#0C1D33,#FFF3DC,#B7C3D3,#2D4869,#172E4A,#11253F,#1A3352,#5CB8FF,#160A10,#79C5FF,#25486E,#5CB8FF,#160A10,#28466B,#FFF3DC,#79C5FF,
        drivein,,#B794FF,#0C1D33,#FFF3DC,#B7C3D3,#2D4869,#172E4A,#11253F,#1A3352,#B794FF,#160A10,#C4A7FF,#33436E,#B794FF,#160A10,#28466B,#FFF3DC,#C4A7FF,
        drivein,,#101010,#0C1D33,#FFF3DC,#B7C3D3,#2D4869,#172E4A,#11253F,#1A3352,#101010,#FFFFFF,#A6A6A6,#182D47,#172E4A,#FFF3DC,#28466B,#FFF3DC,#A6A6A6,#A6A6A6
        drivein,,#EEF4F1,#0C1D33,#FFF3DC,#B7C3D3,#2D4869,#172E4A,#11253F,#1A3352,#EEF4F1,#160A10,#EEF4F1,#3C526B,#EEF4F1,#160A10,#28466B,#FFF3DC,#EEF4F1,
        drivein,,#7F7F7F,#0C1D33,#FFF3DC,#B7C3D3,#2D4869,#172E4A,#11253F,#1A3352,#7F7F7F,#160A10,#B8B8B8,#2A3F59,#9C9C9C,#160A10,#28466B,#FFF3DC,#B8B8B8,
        ticket,,,#F6B8C8,#1B1B4F,#47376B,#D88FA6,#FCDCE4,#F9CAD6,#FCDCE4,#1B1B4F,#FCDCE4,#1B1B4F,#D8BDCC,#FCDCE4,#1B1B4F,#4B3F58,#FFFFFF,#1B1B4F,
        ticket,,#FF6A4D,#F6B8C8,#1B1B4F,#47376B,#D88FA6,#FCDCE4,#F9CAD6,#FCDCE4,#FF6A4D,#160A10,#733023,#FCCACC,#FF6A4D,#160A10,#4B3F58,#FFFFFF,#733023,#733023
        ticket,,#FFB931,#F6B8C8,#1B1B4F,#47376B,#D88FA6,#FCDCE4,#F9CAD6,#FCDCE4,#FFB931,#160A10,#5E4512,#FCD6C7,#FFB931,#160A10,#4B3F58,#FFFFFF,#5E4512,#5E4512
        ticket,,#4FD6B4,#F6B8C8,#1B1B4F,#47376B,#D88FA6,#FCDCE4,#F9CAD6,#FCDCE4,#4FD6B4,#160A10,#1D5042,#E0DBDC,#4FD6B4,#160A10,#4B3F58,#FFFFFF,#1D5042,#1D5042
        ticket,,#5CB8FF,#F6B8C8,#1B1B4F,#47376B,#D88FA6,#FCDCE4,#F9CAD6,#FCDCE4,#5CB8FF,#160A10,#2A5473,#E2D6E8,#5CB8FF,#160A10,#4B3F58,#FFFFFF,#2A5473,#2A5473
        ticket,,#B794FF,#F6B8C8,#1B1B4F,#47376B,#D88FA6,#FCDCE4,#F9CAD6,#FCDCE4,#B794FF,#160A10,#534273,#F1D0E8,#B794FF,#160A10,#4B3F58,#FFFFFF,#534273,#534273
        ticket,,#101010,#F6B8C8,#1B1B4F,#47376B,#D88FA6,#FCDCE4,#F9CAD6,#FCDCE4,#101010,#FFFFFF,#101010,#D6BBC2,#FCDCE4,#1B1B4F,#4B3F58,#FFFFFF,#101010,
        ticket,,#EEF4F1,#F6B8C8,#1B1B4F,#47376B,#D88FA6,#FCDCE4,#F9CAD6,#FCDCE4,#EEF4F1,#160A10,#484A49,#FAE0E6,#EEF4F1,#160A10,#4B3F58,#FFFFFF,#484A49,#484A49
        ticket,,#7F7F7F,#F6B8C8,#1B1B4F,#47376B,#D88FA6,#FCDCE4,#F9CAD6,#FCDCE4,#7F7F7F,#160A10,#464646,#E8CDD4,#9C9C9C,#160A10,#4B3F58,#FFFFFF,#464646,#464646
        """
}
