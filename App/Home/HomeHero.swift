import SwiftUI

/// The featured title over its picture, with what can be done with it.
struct HomeHero: View {
    let featured: HomeFeatured
    let canPlay: Bool
    let height: Double
    /// Tells the page how much room the words take.
    @Binding var words: Double

    @Environment(\.measures) private var measures
    /// With the title that it belongs to.
    @State private var metacritic: (id: String, score: String?) = ("", nil)

    var body: some View {
        Hero(address: featured.picture, height: height, anchor: anchor) {
            VStack(alignment: .leading, spacing: measures.kind == .phone ? 13 : 16) {
                TitleName(name: featured.title.name, logo: featured.about?.logo, size: size, width: width)
                if let line = featured.line {
                    Text(line)
                        .lettering(measures.kind == .phone ? 16 : 18)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                }
                let score = metacritic.id == featured.title.id ? metacritic.score : nil
                if !featured.facts.isEmpty || featured.imdb != nil || score != nil { Facts(facts: featured.facts, imdb: featured.imdb, metacritic: score) }
                HomeButtons(featured: featured, canPlay: canPlay)
            }
            .frame(width: width, alignment: .leading)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.leading, measures.margin)
            .padding(.bottom, measures.kind == .phone ? 26 : measures.hasTopBar ? 32 : 44)
            .onGeometryChange(for: Double.self) { $0.size.height } action: { words = $0 }
        }
        .task(id: featured.title.id) {
            let title = featured.title
            metacritic = (title.id, await RatingsLibrary.shared.ratings(for: title).metacritic)
        }
    }

    private var width: Double { measures.kind == .phone && !measures.hasWideHero ? measures.column : min(460, measures.heroColumn) }
    private var size: Double { measures.homeHero < 420 ? 44 : measures.kind == .phone ? 52 : 72 }

    private var anchor: UnitPoint {
        measures.hasWideHero ? UnitPoint(x: 0.7, y: 0.4) : UnitPoint(x: 0.5, y: measures.kind == .phone ? 0.2 : 0.26)
    }
}

private struct HomeButtons: View {
    let featured: HomeFeatured
    let canPlay: Bool

    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    private var isPhone: Bool { measures.kind == .phone }
    private var height: Double { isPhone ? 52 : 54 }

    var body: some View {
        Group {
            if textSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 10) {
                    main
                    HStack(spacing: 10) { others }
                }
            } else {
                HStack(spacing: 10) {
                    main
                    others
                }
            }
        }
        // The words on a button stay on one line, and beyond this they would be cut.
        .dynamicTypeSize(...DynamicTypeSize.accessibility3)
    }

    @ViewBuilder private var main: some View {
        let style = ThemeButtonStyle(look: .heroMain, height: height, fills: isPhone, padding: isPhone ? 14 : 26)
        if canPlay {
            Button { stage.play(featured.title, about: featured.film, with: core) } label: { Caption(featured.playLabel, .play) }
                .buttonStyle(style)
        } else {
            NavigationLink(value: featured.title) { Caption("See details", .info, size: 22) }.buttonStyle(style)
        }
    }

    @ViewBuilder private var others: some View {
        let style = ThemeButtonStyle(look: .hero, height: height, padding: 0)
        Button(action: keep) { side(featured.inLibrary ? .check : .plus) }
            .buttonStyle(style)
            .accessibilityLabel(featured.inLibrary ? "In your library" : "Add to library")
            .accessibilityHint(featured.inLibrary ? "Removes it from your library" : "")
        if canPlay {
            NavigationLink(value: featured.title) { side(.info) }
                .buttonStyle(style)
                .accessibilityLabel("About \(featured.title.name)")
        }
    }

    private func side(_ icon: Icon) -> some View { IconView(icon, size: 25).frame(minWidth: isPhone ? 56 : 58) }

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
