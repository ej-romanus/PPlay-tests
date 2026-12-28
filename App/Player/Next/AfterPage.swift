import Observation
import SwiftUI

/// What to watch once a film is over that nothing follows: others like it, without those the viewer has seen.
@MainActor @Observable
final class AfterFilm {
    private(set) var titles: [Poster] = []
    @ObservationIgnored private var asked: String?

    /// The lists take a moment to come, so they are asked before the film is over.
    nonisolated static func isSoon(_ time: TimeInterval, of length: TimeInterval) -> Bool { length > 0 && time > max(length * 0.8, length - 600) }

    /// - Parameter find: goes to the lists.
    func look(for title: String, find: () async -> [Poster]) async {
        guard asked != title else { return }
        (asked, titles) = (title, [])
        let found = await find().filter { $0.id != title }
        // Closed before the lists came, it can ask again.
        guard !Task.isCancelled else { return asked = nil }
        if asked == title { titles = found }
    }
}

/// Asks for them when it is time. It shows nothing, and is a view of its own because it follows the film's place.
struct AfterFilmFinder: View {
    let after: AfterFilm
    let model: PlayerModel
    let showing: Showing
    @Environment(Core.self) private var core

    private struct Turn: Equatable {
        var isSoon: Bool
        var title: String?
    }

    var body: some View {
        // Another episode follows, or it isn't known yet whether one does.
        let isLast = showing.next == nil && showing.details != nil
        Color.clear.accessibilityHidden(true).allowsHitTesting(false)
            .task(id: Turn(isSoon: isLast && AfterFilm.isSoon(model.time, of: model.duration), title: showing.title?.id)) {
                guard isLast, AfterFilm.isSoon(model.time, of: model.duration), let title = showing.title, let details = showing.details else { return }
                await after.look(for: title.id) {
                    let found = await AlikeLibrary.shared.titles(like: AlikeTitle(title, details), orAmong: core.board.flatMap(\.items))
                    return MoreLikeThis.shown(found, seen: core.seenTitles)
                }
            }
    }
}

/// The film is over and nothing follows it, so here is what to watch another time.
struct AfterPage: View {
    let titles: [Poster]
    let showing: Showing?
    let layout: PlayerLayout
    /// Plays the same film once more.
    let again: () -> Void
    let onStop: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        let lead = layout.isBig && !layout.isTall ? 90.0 : layout.side + 6, width = min(620, layout.size.width - 2 * lead), isLow = layout.panel == .wide
        ZStack {
            EndBackdrop(showing: showing, layout: layout)
            VStack(alignment: .leading, spacing: 0) {
                if !isLow { Text("You watched").lettering(16, .medium).foregroundStyle(Tone.filmMuted).padding(.bottom, 12) }
                TitleName(name: showing?.about.title ?? "", logo: showing?.details?.logo, size: layout.isBig ? 62 : isLow ? 30 : 40, width: width)
                Button(action: again) { Caption(tr("Watch again"), .refresh, size: 20) }
                    .buttonStyle(.theme(.film, height: isLow ? 44 : 50, padding: 22))
                    .padding(.top, isLow ? 12 : 22)
                Text("More like this").lettering(layout.isBig ? 22 : 19, .bold).accessibilityAddTraits(.isHeader)
                    .padding(.top, isLow ? 16 : layout.isBig ? 54 : 40)
                    .padding(.bottom, isLow ? 8 : 14)
                posters(isLow ? 104 : layout.isBig ? 160 : 118, lead)
            }
            .fixedSize(horizontal: false, vertical: true)
            .padding(.leading, lead)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .foregroundStyle(.white)
        .environment(\.theme, theme.onPanel)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .overlay(alignment: .topTrailing) {
            FilmButton(tr("Close"), .close, layout, action: onStop).foregroundStyle(.white).padding(.trailing, layout.side - 6).padding(.top, layout.top)
        }
        .contentShape(Rectangle())
        .onTapGesture {}
        .accessibilityElement(children: .contain)
    }

    private func posters(_ width: Double, _ lead: Double) -> some View {
        ScrollView(.horizontal) {
            LazyHStack(alignment: .top, spacing: theme.gap + 2) {
                ForEach(titles) { poster in
                    // The window closes the film first.
                    Button { Errands.shared.next = .title(TitleRef(poster)) } label: {
                        PosterView(title: TitleRef(poster), size: CGSize(width: width, height: width * 1.5))
                    }
                    .buttonStyle(.lift)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
        }
        .contentMargins(.trailing, lead, for: .scrollContent)
        .scrollIndicators(.hidden)
        .scrollClipDisabled()
    }
}

/// The artwork of what just ended, dark enough for words on its left.
struct EndBackdrop: View {
    let showing: Showing?
    let layout: PlayerLayout

    var body: some View {
        ZStack {
            Color.black
            if let title = showing?.pictured { TitlePicture(title: title, kind: .wide, size: layout.size, shape: .plain, writesName: false) }
            LinearGradient(stops: [.init(color: .black.opacity(0.86), location: 0), .init(color: .black.opacity(0.62), location: 0.5), .init(color: .black.opacity(0.3), location: 1)],
                           startPoint: .leading, endPoint: .trailing)
            LinearGradient(colors: [.clear, .black.opacity(0.7)], startPoint: .center, endPoint: .bottom)
        }
    }
}
