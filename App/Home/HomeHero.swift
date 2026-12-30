import SwiftUI

/// The featured title on its card, with what can be done with it. The rest of the card leads to its page.
struct HomeHero: View {
    let featured: HomeFeatured
    let canPlay: Bool
    let height: Double
    /// It is one of a few that a finger turns to.
    var turns = false
    /// Tells the page how much room the words take.
    @Binding var words: Double

    @Environment(\.measures) private var measures
    @Environment(Look.self) private var look
    @Environment(\.openTitle) private var openTitle
    @Environment(\.theme) private var theme
    /// With the title that it belongs to.
    @State private var metacritic: (id: String, score: String?) = ("", nil)
    @State private var place = CardPlace()
    /// What Metacritic said since the app started, so that a card that is made again has it at once.
    private static var scores: [String: String] = [:]

    private var isTall: Bool { measures.isHomeCardTall }

    var body: some View {
        Hero(title: featured.title, isDecided: !featured.isDeciding, height: height, card: measures.homeCard, anchor: anchor) {
            VStack(alignment: isTall ? .center : .leading, spacing: 0) {
                TitleName(name: featured.title.name, logo: featured.about?.logo, size: size, width: width, isCentred: isTall)
                    .accessibilityHint("Opens its page")
                    .accessibilityAction(.default, open)
                let score = metacritic.id == featured.title.id ? metacritic.score : Self.scores[featured.title.id]
                if !featured.facts.isEmpty || featured.imdb != nil || score != nil {
                    Facts(facts: featured.facts, imdb: featured.imdb, metacritic: score).padding(.top, isTall ? 12 : 20)
                }
                Group {
                    // Whoever is in the middle of it doesn't need a reason to watch it.
                    if let kept = featured.kept, kept.hasStarted {
                        TitlePlaceLine(id: "card/\(kept.id)/\(kept.title.video ?? "")", part: kept.title.progress, words: kept.left ?? "", spoken: kept.spokenLeft ?? "", isOverHero: true)
                            .frame(maxWidth: !isTall ? nil : kept.left == nil ? 170 : 250)
                    } else {
                        CalloutLine(title: featured.title, rating: featured.imdb.flatMap(Double.init))
                    }
                }
                .padding(.top, 12)
                if hasStory, let story = featured.story {
                    Text(story)
                        .lettering(16, .medium)
                        .lineSpacing(1.5)
                        .lineLimit(3)
                        .multilineTextAlignment(.leading)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 11)
                }
                HomeButtons(featured: featured, canPlay: canPlay, place: place, open: open).padding(.top, isTall ? 14 : 18)
            }
            .frame(width: width, alignment: isTall ? .center : .leading)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.leading, inset)
            .padding(.bottom, isTall ? inset : inset - 2)
            .onGeometryChange(for: Double.self) { $0.size.height } action: { words = $0 }
            .goesAhead(turns, from: (measures.page - measures.homeCard) / 2, of: measures.page)
        }
        .environment(\.cardPlace, place)
        .contentShape(Rectangle())
        .onTapGesture(perform: open)
        .task(id: featured.title.id) { await CalloutFacts.shared.ask(about: featured.title, patience: 0.25) }
        .task(id: featured.title.id) {
            let title = featured.title
            metacritic = (title.id, await RatingsLibrary.shared.ratings(for: title).metacritic)
            if let score = metacritic.score { Self.scores[title.id] = score }
        }
    }

    private func open() {
        openTitle(featured.title, from: place.area.map { area in
            PageOrigin(area: area, art: AnyView(art),
                   corner: theme.cardCorner, poster: featured.title.poster, isStill: true, tint: PageOrigin.tint(of: featured.title.poster, on: look))
        })
    }

    private var art: TitlePicture {
        TitlePicture(title: featured.title, kind: .wide, size: CGSize(width: measures.homeCard, height: height), shape: .card, anchor: anchor,
                     writesName: false, isDecided: !featured.isDeciding)
    }

    private var inset: Double { measures.homeInset }
    private var width: Double { isTall ? measures.homeCard - 2 * inset : min(470, measures.homeCard - 2 * inset) }
    private var size: Double { isTall ? 44 : measures.homeHero < 330 ? 36 : measures.homeHero < 420 ? 48 : 66 }
    /// A low card and a phone's have no room for it. The title's own page has all of it.
    private var hasStory: Bool { !isTall && measures.homeHero >= 420 }

    private var anchor: UnitPoint { measures.hasWideHero ? UnitPoint(x: 0.7, y: 0) : UnitPoint(x: 0.5, y: isTall ? 0.2 : 0.26) }
}

private struct HomeButtons: View {
    let featured: HomeFeatured
    let canPlay: Bool
    /// The card's.
    let place: CardPlace
    let open: () -> Void

    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize
    /// How often the viewer kept something, which one feels.
    @State private var keeps = 0

    /// Two buttons of the same width.
    private var isTall: Bool { measures.isHomeCardTall }
    private var height: Double { 46 }

    var body: some View {
        Group {
            if textSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 10) {
                    main(padding: isTall ? 8 : 24)
                    HStack(spacing: 8) { others(hasName: isTall) }
                }
            } else {
                if isTall, canPlay, featured.kept != nil {
                    // "Continue S1 E2" gets the room it needs, and the library what is left.
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 8) { main(padding: 16).fixedSize(horizontal: true, vertical: false); others(hasName: true) }
                        HStack(spacing: 8) { main(padding: 8); others(hasName: false).fixedSize(horizontal: true, vertical: false) }
                    }
                } else {
                    HStack(spacing: 8) {
                        main(padding: isTall ? 8 : 24)
                        others(hasName: isTall)
                    }
                }
            }
        }
        // The words on a button stay on one line, and beyond this they would be cut.
        .dynamicTypeSize(...DynamicTypeSize.accessibility3)
    }

    @ViewBuilder private func main(padding: Double) -> some View {
        let style = style(.heroMain, padding: padding)
        if canPlay {
            Button { stage.play(featured.title, about: featured.film, with: core) } label: { Caption(featured.playLabel, .play) }
                .buttonStyle(style)
                .accessibilityLabel(featured.spokenPlay)
                // Whoever taps by voice says what stands there.
                .accessibilityInputLabels([featured.playLabel, featured.spokenPlay])
        } else {
            Button(action: open) { Caption(tr("See details"), .info) }.buttonStyle(style)
        }
    }

    /// - Parameter hasName: of the library. Without it there is only the icon.
    @ViewBuilder private func others(hasName: Bool) -> some View {
        if canPlay, !isTall {
            Button("More info", action: open)
                .buttonStyle(style(.hero, padding: 24))
                .accessibilityLabel(tr("More about \(featured.title.name)"))
        }
        let icon: Icon = featured.inLibrary ? .check : .plus
        Button(action: keep) {
            if hasName { Caption(featured.inLibrary ? tr("In library") : tr("Library"), icon) } else { ChangingIcon(icon, size: 21).frame(minWidth: height) }
        }
        .buttonStyle(style(.hero, padding: hasName ? 8 : 0))
        .feels(.done, when: keeps)
        .accessibilityLabel(featured.inLibrary ? tr("In your library") : tr("Add to library"))
        .accessibilityHint(featured.inLibrary ? tr("Removes it from your library") : "")
    }

    private func style(_ look: ThemeButtonStyle.Look, padding: Double) -> ThemeButtonStyle {
        ThemeButtonStyle(look: look, height: height, fills: isTall, padding: padding, isPill: !isTall)
    }

    private func keep() {
        let title = Listed(featured.title)
        if featured.inLibrary { return Keeping.shared.remove(title, with: core) }
        keeps += 1
        Keeping.shared.keep(title, from: place.area, with: core)
    }
}
