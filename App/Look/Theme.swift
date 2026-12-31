import Foundation

/// How everything looks: one flat set of values. No screen names a colour, a font or a corner of its own.
///
/// The values and the maths are the design's (its `theme-maths.mjs`), and the tests compare the two.
struct Theme: Equatable, Sendable {
    enum Name: String, CaseIterable, Sendable { case cinema, blackout, daylight, drivein, ticket }

    struct Stop: Equatable, Sendable {
        var tone: Tone
        var at: Double
    }

    /// A shade over a picture. Its steps are eased, so that no band shows.
    struct Fade: Equatable, Sendable {
        var stops: [Stop]
        /// From left to right, or else from top to bottom.
        var across = false
    }

    /// The titles' lettering. The rest of the text is measured in points.
    struct Lettering: Equatable, Sendable {
        /// The first part of the names of its fonts.
        var family: String
        /// What makes titles look as large as in the other themes.
        var scale = 1.0
        /// The space between letters, in parts of the size.
        var tracking: Double
        var capitals = false
        /// Between two lines of a title, in parts of the size, so that the tails of one don't touch the letters of the next.
        var lineGap = 0.0
    }

    struct Border: Hashable, Sendable {
        var width: Double
        var tone: Tone
    }

    var name: Name
    var title: String
    var lettering: Lettering

    // The page
    var background, text, muted, line, surface, sheet, bar: Tone
    /// The colour of buttons, and what is written on them.
    var accent, onAccent: Tone
    /// The accent the theme comes with.
    var ownAccent: Tone
    /// The accent for words and icons, readable on every surface.
    var ink: Tone
    /// Behind what is chosen.
    var selected: Tone
    /// Behind the bar at the top and around the artwork below it. Further down the page has its own colour.
    var glow = Tone.black
    /// Around a filled shape whose colour alone would not show.
    var edge: Tone?

    // Shapes, in points
    var corner, smallCorner, posterCorner, stillCorner, barCorner, gap: Double
    /// Names under posters.
    var namesPosters = false
    /// Round bites out of a poster's corners.
    var notch = 0.0
    var posterBorder: Border?

    // Over artwork
    var heroText, heroMuted, heroButton, onHeroButton: Tone
    /// The main button and progress over artwork, where a dark accent would vanish.
    var heroPlay, onHeroPlay: Tone
    /// The shade over tall artwork, and the ones over wide artwork.
    var heroFade: Fade
    var heroWideFades: [Fade]
    /// Of the lower corners.
    var heroCorner = 0.0
    /// The lower edge is torn off like a ticket.
    var heroIsTorn = false

    // The player's controls. Without a background they lie on the film's own shade.
    var dock: Tone?
    var dockText, dockTrack, dockLoaded, dockAccent: Tone
    /// Between chapters.
    var dockGap: Tone
    var dockCorner = 0.0
    var dockNotch = 0.0
    var dockBorder: Border?
    var panelCorner: Double
    var timeline, knob: Double
    var scrim: [Stop]
    /// For someone who asked for less transparency in the device's settings: nothing shows through what is written on.
    private(set) var isSolid = false

    var isLight: Bool { background.luminance > 0.3 }

    /// The same for what is written over the film, where the page's own colours would vanish.
    var onFilm: Theme {
        var theme = self
        (theme.text, theme.muted, theme.surface) = (.white, isSolid ? Tone("#D2D2D2") : .white.opacity(0.8), isSolid ? Self.solidOverFilm : .white.opacity(0.18))
        return theme
    }

    /// Where a film or artwork would show through a button.
    static let solidOverFilm = Tone("#333333")

    /// For someone who asks for more contrast in the device's settings: the quiet words and the lines stand out more.
    var clearer: Theme {
        var theme = self
        theme.muted = muted.mixed(with: text, by: 0.65)
        theme.line = line.mixed(with: text, by: 0.45)
        theme.heroMuted = heroMuted.mixed(with: heroText, by: 0.65)
        return theme
    }

    /// For someone who asks for less transparency there: what lies over artwork and films has a colour of its own, and the shades below words
    /// are nearly solid.
    var solid: Theme {
        var theme = self
        func thicker(_ stops: [Stop]) -> [Stop] { stops.map { Stop(tone: $0.tone.opacity(Self.thicker($0.tone.opacity)), at: $0.at) } }
        theme.isSolid = true
        theme.heroFade.stops = thicker(heroFade.stops)
        theme.heroWideFades = heroWideFades.map { Fade(stops: thicker($0.stops), across: $0.across) }
        theme.scrim = thicker(scrim)
        if dockTrack.opacity < 1 { theme.dockTrack = Tone("#4A4A4A") }
        if dockLoaded.opacity < 1 { theme.dockLoaded = Tone("#7A7A7A") }
        return theme
    }

    /// The ends of a shade stay, so that it still goes over into the picture and the page.
    private static func thicker(_ opacity: Double) -> Double { opacity <= 0 ? 0 : min(1, pow(opacity, 0.45)) }

    /// Behind an icon or a word on a picture.
    func veil(_ opacity: Double) -> Tone { isSolid ? .black : .black.opacity(opacity) }

    /// The page's own words, thinned out: behind a small button, or for the empty part of a line.
    func faint(_ opacity: Double) -> Tone { isSolid ? background.mixed(with: text, by: opacity) : text.opacity(opacity) }

    /// The rest of a line on a picture, behind how far someone is.
    var rest: Tone { isSolid ? Tone("#5A5A5A") : .white.opacity(Self.restShare) }
    private static let restShare = 0.28

    /// Of artwork that stands on the page like a card, which it does below the bar at the top.
    var cardCorner: Double { heroCorner > 0 ? heroCorner : min(16, corner * 2) }

    /// Such artwork can go over into the page instead. White words need the shade of a card on a light page, and a frame has to end somewhere.
    var meltsArt: Bool { !isLight && posterBorder == nil }

    /// One pixel around posters and stills, so that a dark one doesn't melt into a dark page, nor a white one into a light one.
    func pictureEdge(scale: Double) -> Border? {
        switch name {
        case .cinema, .blackout: Border(width: 1 / scale, tone: .white.opacity(0.1))
        case .daylight: Border(width: 1 / scale, tone: .black.opacity(0.08))
        case .drivein, .ticket: nil
        }
    }

    /// The page's one button to press. Cinema's is white, so that its colour is left for how far someone is and for what is on.
    var mainBack: Tone { name == .cinema ? .white : accent }
    var onMain: Tone { name == .cinema ? Self.dark : onAccent }
    /// Around it, where it has the accent and that alone would not show.
    var mainEdge: Tone? { name == .cinema ? nil : edge }

    /// The same while it can't be pressed: still a button, and not one more empty field.
    var mainOff: Tone { background.mixed(with: mainBack, by: 0.3) }
    var onMainOff: Tone { mainOff.mixed(with: text, by: 0.7) }

    /// The one that plays, over artwork.
    var heroMain: Tone { name == .cinema ? .white : heroPlay }
    var onHeroMain: Tone { name == .cinema ? Self.dark : onHeroPlay }

    /// For how far someone is, on the page itself.
    var progress: Tone { edge ?? accent }

    /// The words of what takes something away.
    var danger: Tone { !isLight ? Tone("#FF7A70") : name == .ticket ? Tone("#8C1D18") : Tone("#B3261E") }

    /// The shades over such artwork, for words beside its subject or below it.
    func cardFades(isWide: Bool) -> [Fade] {
        let tone = isLight ? Tone.black : background
        func fade(_ steps: [(Double, Double)], across: Bool = false) -> Fade {
            Fade(stops: steps.map { Stop(tone: tone.opacity(isSolid ? Self.thicker($0.0) : $0.0), at: $0.1) }, across: across)
        }
        guard isWide else { return [fade([(0, 0.34), (0.42, 0.52), (0.78, 0.7), (0.9, 1)])] }
        return [fade([(0, 0.5), (0.3, 0.74), (0.62, 1)]),
                fade([(0.88, 0), (0.8, 0.2), (0.64, 0.38), (0.4, 0.52), (0.16, 0.64), (0, 0.78)], across: true)]
    }

    /// Behind words on a poster. Most posters have the title down there already, so it has to go.
    var posterFade: Fade {
        let tone = isLight ? Tone.black : background
        return Fade(stops: [(0, 0.38), (0.5, 0.54), (0.94, 0.7), (1, 0.78)].map { Stop(tone: tone.opacity(isSolid ? Self.thicker($0.0) : $0.0), at: $0.1) })
    }
}

extension Theme {
    private static let dark = Tone("#160A10")

    /// What can be read on a filled shape.
    private static func on(_ tone: Tone) -> Tone { tone.contrast(with: dark) >= tone.contrast(with: .white) ? dark : .white }

    private static let top = [Stop(tone: .black.opacity(0.56), at: 0), Stop(tone: .black.opacity(0.48), at: 0.14),
                              Stop(tone: .black.opacity(0.2), at: 0.24), Stop(tone: .black.opacity(0), at: 0.34)]

    /// Goes over into the page.
    private static func fade(into page: Tone) -> Fade {
        Fade(stops: top + [(0, 0.42), (0.4, 0.54), (0.72, 0.68), (0.9, 0.82), (1, 0.97)].map { Stop(tone: page.opacity($0.0), at: $0.1) })
    }

    /// Ends at the picture's own edge.
    private static let shade = Fade(stops: top + [(0, 0.42), (0.34, 0.58), (0.72, 0.78), (0.84, 1)].map { Stop(tone: .black.opacity($0.0), at: $0.1) })

    private static func side(into page: Tone) -> [Fade] {
        [Fade(stops: [(0.3, 0), (0, 0.2), (0, 0.58), (0.7, 0.84), (1, 1)].map { Stop(tone: page.opacity($0.0), at: $0.1) }),
         Fade(stops: [(1, 0), (0.88, 0.2), (0.74, 0.38), (0.5, 0.52), (0.2, 0.64), (0, 0.78)].map { Stop(tone: page.opacity($0.0), at: $0.1) }, across: true)]
    }

    private static let sideShade = [Fade(stops: [(0.8, 0), (0.74, 0.28), (0.58, 0.48), (0.26, 0.64), (0, 0.8)]
        .map { Stop(tone: .black.opacity($0.0), at: $0.1) }, across: true)]

    private static func scrim(_ steps: [(Double, Double)]) -> [Stop] { steps.map { Stop(tone: .black.opacity($0.0), at: $0.1) } }

    /// - Parameters:
    ///   - tint: the colour of the title on screen. Only Cinema takes it.
    ///   - accent: the viewer's own, instead of the theme's.
    init(_ name: Name, tint: Tone? = nil, accent own: Tone? = nil) {
        switch name {
        case .cinema: self = .cinema(on: tint ?? Tone("#0E1316"))
        case .blackout: self = .blackout
        case .daylight: self = .daylight
        case .drivein: self = .driveIn
        case .ticket: self = .ticket
        }
        if let own { accent = own }
        onAccent = name == .ticket && own == nil ? Tone("#FCDCE4") : Self.on(accent)
        selected = bar.mixed(with: accent, by: 0.16)
        ink = accent
        let surfaces = [bar, selected, surface, sheet, background]
        var steps = 0
        while steps < 14, surfaces.contains(where: { ink.contrast(with: $0) < 4.6 }) {
            ink = ink.mixed(with: isLight ? .black : .white, by: 0.18)
            steps += 1
        }
        // Only with artwork whose colour is known. It lights the page around the artwork, and never outshines it.
        glow = name == .cinema ? tint?.lit(by: 2.1, strength: 1.3).softened(chroma: 0.11) ?? background : background
        edge = min(accent.contrast(with: background), accent.contrast(with: surface)) < 3 ? ink : nil
        // A theme with a dark accent has a brighter one for artwork.
        let start = own ?? heroPlay
        if start.contrast(with: Tone("#0A0A0A")) >= 3 {
            heroPlay = start
            // On a dark picture how far someone is has to stand out from the rest of its line.
            let rest = Tone.black.mixed(with: .white, by: Self.restShare)
            var steps = 0
            while steps < 14, heroPlay.contrast(with: rest) < 3 {
                heroPlay = heroPlay.mixed(with: .white, by: 0.12)
                steps += 1
            }
            onHeroPlay = Self.on(heroPlay)
        } else {
            (heroPlay, onHeroPlay) = (surface, text)
        }
        dockAccent = dock == nil ? accent : ink
        dockGap = dock ?? .black.opacity(0.8)
    }

    // What `init` works out is the plain accent here until then.

    private static func cinema(on page: Tone) -> Theme {
        let light = Tone("#F6F8F8"), accent = Tone("#FF6B95")
        return Theme(
            name: .cinema, title: tr("Cinema"), lettering: Lettering(family: "PPlayCinema", tracking: -0.025, lineGap: 0.08),
            background: page, text: light, muted: page.mixed(with: light, by: 0.68), line: page.mixed(with: .white, by: 0.15),
            surface: page.mixed(with: .white, by: 0.08), sheet: page.mixed(with: .white, by: 0.05), bar: page.mixed(with: .white, by: 0.1),
            accent: accent, onAccent: dark, ownAccent: accent, ink: accent, selected: accent,
            corner: 12, smallCorner: 8, posterCorner: 8, stillCorner: 10, barCorner: 32, gap: 8,
            heroText: light, heroMuted: Tone("#D3DBDC"), heroButton: page.mixed(with: .white, by: 0.2), onHeroButton: .white,
            heroPlay: accent, onHeroPlay: dark, heroFade: fade(into: page), heroWideFades: side(into: page),
            dockText: .white, dockTrack: .white.opacity(0.3), dockLoaded: .white.opacity(0.36), dockAccent: accent, dockGap: .black,
            panelCorner: 20, timeline: 4, knob: 16, scrim: scrim([(0.74, 0), (0.42, 0.22), (0.42, 0.68), (0.83, 1)]))
    }

    private static let blackout = Theme(
        name: .blackout, title: tr("Blackout"), lettering: Lettering(family: "PPlayBlackout", scale: 1.42, tracking: -0.005, capitals: true, lineGap: 0.06),
        background: .black, text: Tone("#F2F2F2"), muted: Tone("#A3A3A3"), line: Tone("#2E2E2E"),
        surface: Tone("#161616"), sheet: Tone("#0C0C0C"), bar: .black,
        accent: .white, onAccent: dark, ownAccent: .white, ink: .white, selected: .white,
        corner: 12, smallCorner: 8, posterCorner: 8, stillCorner: 10, barCorner: 32, gap: 6,
        heroText: .white, heroMuted: Tone("#CFCFCF"), heroButton: Tone("#262626"), onHeroButton: .white,
        heroPlay: .white, onHeroPlay: dark, heroFade: fade(into: .black), heroWideFades: side(into: .black),
        dockText: .white, dockTrack: .white.opacity(0.28), dockLoaded: .white.opacity(0.38), dockAccent: .white, dockGap: .black,
        panelCorner: 20, timeline: 2, knob: 14, scrim: scrim([(0.8, 0), (0.42, 0.22), (0.42, 0.68), (0.9, 1)]))

    private static let daylight: Theme = {
        let accent = Tone("#0A7B53"), dark = Tone("#11211B")
        return Theme(
            name: .daylight, title: tr("Daylight"), lettering: Lettering(family: "PPlayDaylight", scale: 1.14, tracking: -0.02, lineGap: 0.08),
            background: Tone("#EEF4F1"), text: dark, muted: Tone("#4E6159"), line: Tone("#D0DCD6"),
            surface: .white, sheet: Tone("#F7FAF9"), bar: .white,
            accent: accent, onAccent: .white, ownAccent: accent, ink: accent, selected: accent,
            corner: 26, smallCorner: 14, posterCorner: 16, stillCorner: 16, barCorner: 32, gap: 12, namesPosters: true,
            heroText: .white, heroMuted: Tone("#E3EBE8"), heroButton: Tone("#2F3D37"), onHeroButton: .white,
            heroPlay: Tone("#34C08D"), onHeroPlay: dark, heroFade: shade, heroWideFades: sideShade, heroCorner: 30,
            dock: .white, dockText: dark, dockTrack: Tone("#CBD8D2"), dockLoaded: Tone("#93ADA2"), dockAccent: accent, dockGap: .white,
            dockCorner: 24, panelCorner: 24, timeline: 6, knob: 20, scrim: scrim([(0.55, 0), (0, 0.34), (0, 1)]))
    }()

    private static let driveIn: Theme = {
        let accent = Tone("#5FE3C4"), page = Tone("#0C1D33"), cream = Tone("#FFF3DC")
        return Theme(
            name: .drivein, title: tr("Drive-in"), lettering: Lettering(family: "PPlayDriveIn", scale: 0.86, tracking: -0.02),
            background: page, text: cream, muted: Tone("#B7C3D3"), line: Tone("#2D4869"),
            surface: Tone("#172E4A"), sheet: Tone("#11253F"), bar: Tone("#1A3352"),
            accent: accent, onAccent: dark, ownAccent: accent, ink: accent, selected: accent,
            corner: 10, smallCorner: 6, posterCorner: 6, stillCorner: 6, barCorner: 16, gap: 12, posterBorder: Border(width: 2, tone: cream),
            heroText: cream, heroMuted: Tone("#E2DDCF"), heroButton: Tone("#28466B"), onHeroButton: cream,
            heroPlay: accent, onHeroPlay: dark, heroFade: fade(into: page), heroWideFades: side(into: page),
            dock: page, dockText: cream, dockTrack: Tone("#3A5678"), dockLoaded: Tone("#7C98BA"), dockAccent: accent, dockGap: page,
            dockCorner: 14, dockBorder: Border(width: 2, tone: cream), panelCorner: 14, timeline: 6, knob: 18,
            scrim: scrim([(0.6, 0), (0, 0.34), (0, 1)]))
    }()

    private static let ticket: Theme = {
        let page = Tone("#F6B8C8"), navy = Tone("#1B1B4F"), pale = Tone("#FCDCE4")
        return Theme(
            name: .ticket, title: tr("Ticket stub"), lettering: Lettering(family: "PPlayTicket", scale: 0.86, tracking: -0.01, lineGap: 0.1),
            background: page, text: navy, muted: Tone("#47376B"), line: Tone("#D88FA6"),
            surface: pale, sheet: Tone("#F9CAD6"), bar: pale,
            accent: navy, onAccent: pale, ownAccent: navy, ink: navy, selected: navy,
            corner: 12, smallCorner: 8, posterCorner: 0, stillCorner: 10, barCorner: 32, gap: 10, namesPosters: true, notch: 9,
            heroText: .white, heroMuted: Tone("#F3E6EA"), heroButton: Tone("#4B3F58"), onHeroButton: .white,
            heroPlay: navy, onHeroPlay: pale, heroFade: shade, heroWideFades: sideShade, heroIsTorn: true,
            dock: page, dockText: navy, dockTrack: Tone("#D88FA6"), dockLoaded: Tone("#AF5F7B"), dockAccent: navy, dockGap: page,
            dockNotch: 12, panelCorner: 20, timeline: 6, knob: 16,
            scrim: scrim([(0.6, 0), (0, 0.34), (0, 1)]))
    }()
}
