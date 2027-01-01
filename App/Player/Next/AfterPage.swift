import Accessibility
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
    /// Then what plays is about to change.
    let isLeaving: Bool
    @Environment(Core.self) private var core

    private struct Turn: Equatable {
        var isSoon: Bool
        var title: String?
    }

    var body: some View {
        // Another episode follows, or it isn't known yet whether one does.
        let isLast = !isLeaving && showing.next == nil && showing.details != nil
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

/// The film is over and nothing follows it: what was watched, and what there is to watch another time. A whole series that is finished
/// gets a little more than a film. It can come up during the credits already.
struct AfterPage: View {
    /// Can be empty, without a connection.
    let titles: [Poster]
    let showing: Showing?
    let layout: PlayerLayout
    /// False while the credits stand still behind it.
    var isOver = true
    /// Plays the same film once more, or goes on with its credits.
    let again: () -> Void
    let onStop: () -> Void
    @State private var isHere = false
    @Environment(\.theme) private var theme

    var body: some View {
        let ending = Ending.of(showing?.details, video: showing?.title?.video)
        ZStack {
            // It comes up through the film's last picture.
            EndBackdrop(showing: showing, layout: layout).opacity(isHere ? 1 : 0).animation(.easeOut(duration: 0.4), value: isHere)
            if isLow, ending != .watched, !titles.isEmpty {
                // An iPhone on its side has room for one line more, or for posters, and not always for both.
                ViewThatFits(in: .vertical) {
                    words(ending, hasPosters: true).padding(.vertical, 12)
                    words(ending, hasPosters: false)
                }
            } else {
                words(ending, hasPosters: !titles.isEmpty)
            }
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
        .onAppear {
            isHere = true
            if ending.isFinished { Feel.done.play() }
            AccessibilityNotification.Announcement(isOver ? ending.spoken(showing?.about.title ?? "") : tr("What to watch next")).post()
        }
    }

    private var isLow: Bool { layout.panel == .wide }
    private var lead: Double { layout.isBig && !layout.isTall ? 90 : layout.side + 6 }

    private func words(_ ending: Ending, hasPosters: Bool) -> AnyView {
        AnyView(VStack(alignment: .leading, spacing: 0) {
            if !isLow || ending.isFinished {
                Text(ending.words).lettering(16, .medium).foregroundStyle(Tone.filmMuted).padding(.bottom, isLow ? 6 : 12).comesUp(0, isHere)
            }
            TitleName(name: showing?.about.title ?? "", logo: showing?.details?.logo, size: layout.isBig ? 62 : isLow ? 30 : 40,
                      width: min(620, layout.size.width - 2 * lead))
                .comesUp(1, isHere)
            if let facts = ending.facts {
                HStack(spacing: 14) {
                    Text(facts).lettering(layout.isBig ? 19 : 17, .bold).lineLimit(2)
                    if ending.dots > 0 { SeasonDots(count: ending.dots, areFull: isHere) }
                }
                .padding(.top, isLow ? 8 : 14)
                .comesUp(2, isHere)
            }
            HStack(spacing: 14) {
                Button(action: again) { Caption(isOver ? tr("Watch again") : tr("Back to the credits"), isOver ? .refresh : .back, size: 20) }
                    .buttonStyle(.theme(.film, height: isLow ? 44 : 50, padding: 22))
                opinionPlace
            }
            .padding(.top, isLow ? 12 : 22)
            .comesUp(3, isHere)
            if hasPosters {
                VStack(alignment: .leading, spacing: isLow ? 8 : 14) {
                    Text("More like this").lettering(layout.isBig ? 22 : 19, .bold).accessibilityAddTraits(.isHeader)
                    posters(isLow ? 104 : layout.isBig ? 160 : 118, lead)
                }
                .padding(.top, isLow ? 16 : layout.isBig ? 54 : 40)
                .comesUp(4, isHere)
                // They can come late, and then everything else is there already.
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.3), value: hasPosters)
        .fixedSize(horizontal: false, vertical: true)
        .padding(.leading, lead)
        .frame(maxWidth: .infinity, alignment: .leading))
    }

    /// What the viewer thought of it, while they still know.
    @ViewBuilder private var opinionPlace: some View {
        if let title = showing?.title, let details = showing?.details {
            OpinionLine(title: Poster(id: title.id, type: title.type, name: details.name, poster: title.poster ?? details.poster, shape: details.shape,
                                      release: details.release, genres: details.genres), isFilm: title.type == "movie")
        }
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

/// One for each season, and they fill one after the other.
private struct SeasonDots: View {
    let count: Int
    let areFull: Bool
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        HStack(spacing: 7) {
            ForEach(0..<count, id: \.self) { place in
                Circle().fill(.white.opacity(0.3))
                    .overlay { Circle().fill(theme.accent).opacity(areFull ? 1 : 0) }
                    .frame(width: 9, height: 9)
                    .scaleEffect(areFull || reducesMotion ? 1 : 0.9)
                    // Once the line that they stand in is there.
                    .animation(.easeOut(duration: 0.2).delay(reducesMotion ? 0 : 0.3 + Double(place) * 0.07), value: areFull)
            }
        }
        .accessibilityHidden(true)
    }
}

/// One line after the other comes up a little, or all of them at once with Reduce Motion.
struct ComesUp: ViewModifier {
    let place: Int
    let isHere: Bool
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    func body(content: Content) -> some View {
        content
            .opacity(isHere ? 1 : 0)
            .offset(y: isHere || reducesMotion ? 0 : 12)
            .animation(.easeOut(duration: 0.3).delay(reducesMotion ? 0 : Double(place) * 0.06), value: isHere)
    }
}

extension View {
    func comesUp(_ place: Int, _ isHere: Bool) -> some View { modifier(ComesUp(place: place, isHere: isHere)) }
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
