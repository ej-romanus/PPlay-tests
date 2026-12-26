import SwiftUI

/// The featured title on its card, with what can be done with it. The rest of the card leads to its page.
struct HomeHero: View {
    let featured: HomeFeatured
    let canPlay: Bool
    let height: Double
    /// Tells the page how much room the words take.
    @Binding var words: Double

    @Environment(\.measures) private var measures
    @Environment(\.openTitle) private var openTitle
    /// With the title that it belongs to.
    @State private var metacritic: (id: String, score: String?) = ("", nil)

    private var isTall: Bool { measures.isHomeCardTall }

    var body: some View {
        Hero(address: featured.picture, height: height, card: measures.homeCard, anchor: anchor) {
            VStack(alignment: isTall ? .center : .leading, spacing: 0) {
                TitleName(name: featured.title.name, logo: featured.about?.logo, size: size, width: width, isCentred: isTall)
                    .accessibilityHint("Opens its page")
                    .accessibilityAction { openTitle(featured.title) }
                let score = metacritic.id == featured.title.id ? metacritic.score : nil
                if !featured.facts.isEmpty || featured.imdb != nil || score != nil {
                    Facts(facts: featured.facts, imdb: featured.imdb, metacritic: score).padding(.top, isTall ? 12 : 20)
                }
                if hasStory, let story = featured.story {
                    Text(story)
                        .lettering(16, .medium)
                        .lineSpacing(1.5)
                        .lineLimit(3)
                        .multilineTextAlignment(.leading)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 11)
                }
                HomeButtons(featured: featured, canPlay: canPlay).padding(.top, isTall ? 14 : 18)
            }
            .frame(width: width, alignment: isTall ? .center : .leading)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.leading, inset)
            .padding(.bottom, isTall ? inset : inset - 2)
            .onGeometryChange(for: Double.self) { $0.size.height } action: { words = $0 }
        }
        .contentShape(Rectangle())
        .onTapGesture { openTitle(featured.title) }
        .task(id: featured.title.id) {
            let title = featured.title
            metacritic = (title.id, await RatingsLibrary.shared.ratings(for: title).metacritic)
        }
    }

    private var inset: Double { measures.homeInset }
    private var width: Double { isTall ? measures.homeCard - 2 * inset : min(470, measures.homeCard - 2 * inset) }
    private var size: Double { isTall ? 44 : measures.homeHero < 330 ? 36 : measures.homeHero < 420 ? 48 : 66 }
    /// A low card and a phone's have no room for it. The title's own page has all of it.
    private var hasStory: Bool { !isTall && measures.homeHero >= 420 }

    private var anchor: UnitPoint { measures.hasWideHero ? UnitPoint(x: 0.7, y: 0.4) : UnitPoint(x: 0.5, y: isTall ? 0.2 : 0.26) }
}

private struct HomeButtons: View {
    let featured: HomeFeatured
    let canPlay: Bool

    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    /// Two buttons of the same width.
    private var isTall: Bool { measures.isHomeCardTall }
    private var height: Double { 46 }

    var body: some View {
        Group {
            if textSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 10) {
                    main
                    HStack(spacing: 8) { others }
                }
            } else {
                HStack(spacing: 8) {
                    main
                    others
                }
            }
        }
        // The words on a button stay on one line, and beyond this they would be cut.
        .dynamicTypeSize(...DynamicTypeSize.accessibility3)
    }

    @ViewBuilder private var main: some View {
        let style = style(.heroMain, padding: isTall ? 8 : 24)
        if canPlay {
            Button { stage.play(featured.title, about: featured.film, with: core) } label: { Caption(featured.playLabel, .play) }
                .buttonStyle(style)
        } else {
            NavigationLink(value: featured.title) { Caption("See details", .info) }.buttonStyle(style)
        }
    }

    @ViewBuilder private var others: some View {
        if canPlay, !isTall {
            NavigationLink(value: featured.title) { Text("More info") }
                .buttonStyle(style(.hero, padding: 24))
                .accessibilityLabel("More about \(featured.title.name)")
        }
        let icon: Icon = featured.inLibrary ? .check : .plus
        Button(action: keep) {
            if isTall { Caption(featured.inLibrary ? "In library" : "Library", icon) } else { IconView(icon, size: 21).frame(minWidth: height) }
        }
        .buttonStyle(style(.hero, padding: isTall ? 8 : 0))
        .accessibilityLabel(featured.inLibrary ? "In your library" : "Add to library")
        .accessibilityHint(featured.inLibrary ? "Removes it from your library" : "")
    }

    private func style(_ look: ThemeButtonStyle.Look, padding: Double) -> ThemeButtonStyle {
        ThemeButtonStyle(look: look, height: height, fills: isTall, padding: padding, isPill: !isTall)
    }

    private func keep() {
        let id = featured.title.id
        if featured.inLibrary { return core.send(.removeFromLibrary(id: id)) }
        Task {
            do { try await core.run(.addToLibrary(id: id)) } catch {
                // The core can only add what an add-on has described.
                core.notice = CoreNotice(kind: .other, message: "PPlay doesn’t know enough about this title yet to add it. Try again in a moment.")
            }
        }
    }
}
