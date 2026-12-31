import SwiftUI

/// What the menu of a title of "Continue watching" has besides a poster's.
struct BegunTitle {
    /// "Continue S1 E2", in the place of "Play", and the same in full words for VoiceOver. `nil` where it can't play.
    var play: (name: String, spoken: String, run: () -> Void)?
    /// Takes it out of that row.
    var unlist: () -> Void
}

/// What a poster's menu does at once. A note says that it happened, because nothing on a poster shows it, and has the way back. On the title's
/// page the button itself shows it.
@MainActor
private enum Told {
    private static var leaving: Animation? { Motion.page(reduced: !Openings.isWanted) }

    static func queue(_ title: TitleRef, _ listed: Listed, with core: Core) {
        let queue = FilmQueue.shared, place = queue.films.firstIndex { $0.id == title.id }, film = place.map { queue.films[$0] } ?? title
        withAnimation(leaving) { queue.toggle(title) }
        Keeping.shared.tell(listed, place == nil ? .queued : .unqueued, with: core) {
            withAnimation(leaving) {
                queue.toggle(film)
                if let place { queue.move(film.id, to: place) }
            }
        }
    }

    static func watched(_ title: Listed, _ isWatched: Bool, with core: Core) {
        // The core forgets the place in a film that is marked, and nothing brings that back.
        let hadPlace = isWatched && core.seen.contains(title.id) && !core.watched.contains(title.id)
        core.send(.markFilm(title: title, watched: isWatched))
        Keeping.shared.tell(title, isWatched ? .watched : .unwatched, with: core, undo: hadPlace ? nil : { core.send(.markFilm(title: title, watched: !isWatched)) })
    }

    static func hide(_ poster: Poster, _ listed: Listed, with core: Core) {
        let opinions = Opinions.shared, before = opinions.of(poster.id)
        withAnimation(leaving) { opinions.say(.not, of: poster) }
        EndlessRows.forget(poster.id)
        Keeping.shared.tell(listed, .hidden, with: core) {
            withAnimation(leaving) { opinions.say(before, of: poster) }
            // What they loved has a row of its own on Home.
            if before == .love { Task { await opinions.answer(before, of: poster, with: core) } }
        }
    }

    /// - Parameter thumb: `nil` takes it back, which the filled one in the menu has already said.
    static func thumb(_ thumb: Opinions.Thumb?, _ poster: Poster, _ listed: Listed, with core: Core) {
        let opinions = Opinions.shared, before = opinions.of(poster.id)
        Task { await opinions.answer(thumb, of: poster, with: core) }
        guard thumb != nil else { return }
        Keeping.shared.tell(listed, .liked, with: core) { Task { await opinions.answer(before, of: poster, with: core) } }
    }
}

/// What can be done with a title without opening its page: it comes up when a poster is held, or clicked with the other button.
private struct TitleMenu: View {
    let poster: Poster
    var begun: BegunTitle?
    var forget: (() -> Void)?
    // From outside, because a menu is a place of its own.
    let core: Core
    let stage: Stage
    let place: CardPlace

    var body: some View {
        let title = TitleRef(poster), listed = Listed(title, shape: poster.shape)
        if let begun {
            if let play = begun.play { MenuButton(play.name, .play, act: play.run) }
        } else if core.givesSources { MenuButton(tr("Play"), .play) { stage.play(title, with: core) } }
        if core.givesSources, FilmQueue.takes(type: poster.type) {
            let isIn = FilmQueue.shared.holds(poster.id)
            MenuButton(isIn ? tr("Remove from queue") : tr("Add to queue"), isIn ? .close : .rows) { Told.queue(title, listed, with: core) }
        }
        if HDRFrameCollector.shared.isWanted, core.givesSources, poster.type == "movie" {
            let collector = HDRFrameCollector.shared
            if collector.isCollecting(poster.id) {
                MenuButton("Stop HDR frames", .close) {
                    if collector.queue.isEmpty { collector.cancel() } else { collector.skipCurrent() }
                }
            } else if collector.isQueued(poster.id) {
                MenuButton("Remove from HDR queue", .close) { collector.removeQueued(titleID: poster.id) }
            } else {
                let alreadySaved = collector.savedItem(for: poster.name) != nil
                let label = alreadySaved ? "Re-collect HDR frames" : (collector.isBusy ? "Queue HDR frames" : "Collect HDR frames")
                MenuButton(label, .picture) { collector.collect(title: title, with: core) }
            }
        }
        // Before the library's, which somebody who only wants this would take otherwise.
        if let begun { MenuButton(tr("Remove from Continue watching"), .close, role: .destructive, act: begun.unlist) }
        if core.saved.contains(poster.id) {
            MenuButton(tr("Remove from library"), begun == nil ? .close : .library) { Keeping.shared.remove(listed, with: core) }
        } else {
            // The menu goes back into the poster first.
            MenuButton(tr("Add to library"), .plus) { Keeping.shared.keep(listed, from: place.area, after: .milliseconds(260), with: core) }
        }
        // A series is marked on its page, by its episodes.
        if poster.type == "movie" {
            let isWatched = core.watched.contains(poster.id)
            MenuButton(isWatched ? tr("Mark as not watched") : tr("Mark as watched"), isWatched ? .eyeoff : .eye) { Told.watched(listed, !isWatched, with: core) }
        }
        // Of one that they aren't interested in, the line below takes that back.
        if poster.type == "movie" || poster.type == "series", !Unwanted.shared.ids.contains(poster.id) {
            opinion(.like, tr("I like this"), .thumbup, .thumbupon, listed)
            opinion(.love, tr("Love this"), .thumbsup, .thumbsupon, listed)
        }
        // What the viewer kept or has begun isn't a suggestion.
        if Unwanted.shared.ids.contains(poster.id) {
            MenuButton(tr("Suggest it again"), .turn) { Unwanted.shared.remove(poster.id) }
        } else if !core.saved.contains(poster.id), !core.seen.contains(poster.id) {
            MenuButton(tr("Not interested"), .eyeoff) { Told.hide(poster, listed, with: core) }
        }
        if let forget { MenuButton(tr("Start from the beginning next time"), .turn, act: forget) }
        if let page = title.page {
            ShareLink(item: page, subject: Text(poster.name)) { Label { Text("Share") } icon: { Image("icon-\(Icon.link.rawValue)") } }
        }
    }

    /// The filled one takes it back.
    private func opinion(_ thumb: Opinions.Thumb, _ name: String, _ icon: Icon, _ on: Icon, _ listed: Listed) -> some View {
        let isOn = Opinions.shared.of(poster.id) == thumb
        return MenuButton(name, isOn ? on : icon) { [core, poster] in Told.thumb(isOn ? nil : thumb, poster, listed, with: core) }
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// One line of a menu. The system draws the menu, so its icon is a plain picture.
struct MenuButton: View {
    let name: String
    let icon: Icon
    let role: ButtonRole?
    let act: () -> Void

    init(_ name: String, _ icon: Icon, role: ButtonRole? = nil, act: @escaping () -> Void) { (self.name, self.icon, self.role, self.act) = (name, icon, role, act) }

    var body: some View { Button(role: role, action: act) { Label { Text(name) } icon: { Image("icon-\(icon.rawValue)") } } }
}

/// The first lines of the menu, for whoever can't hold a poster: VoiceOver, Voice Control's "Show actions" and Switch Control have them right
/// on it. They are only made while one of these is on, because a page has hundreds of posters. The few that were begun always have them, as the
/// arrow on their picture isn't there for any of these.
private struct SpokenPoster: ViewModifier {
    let poster: Poster
    let begun: BegunTitle?
    /// The library says more about each title itself, and removes it.
    let isKept: Bool
    /// Only a part of what has the menu says them, see `speaksMenu`.
    var isElsewhere = false
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Assisted private var isAssisted

    func body(content: Content) -> some View {
        if isElsewhere || !isAssisted && begun == nil {
            content
        } else if isKept {
            content.accessibilityActions { actions }
        } else {
            content.accessibilityValue(place).accessibilityActions { actions }
        }
    }

    @ViewBuilder private var actions: some View {
        let title = TitleRef(poster), listed = Listed(title, shape: poster.shape)
        if let begun {
            if let play = begun.play { Button(play.spoken, action: play.run) }
            Button("Remove from Continue watching", action: begun.unlist)
        } else if core.givesSources { Button("Play") { stage.play(title, with: core) } }
        if !isKept {
            if core.saved.contains(poster.id) {
                Button("Remove from library") { Keeping.shared.remove(listed, with: core) }
            } else {
                Button("Add to library") { Keeping.shared.keep(listed, from: nil, with: core) }
            }
        }
        if poster.type == "movie" {
            let isWatched = core.watched.contains(poster.id)
            Button(isWatched ? tr("Mark as not watched") : tr("Mark as watched")) { Told.watched(listed, !isWatched, with: core) }
        }
    }

    private var place: String {
        [core.watched.contains(poster.id) ? tr("Watched", "single") : nil, core.saved.contains(poster.id) ? tr("In your library") : nil]
            .compactMap { $0 }.joined(separator: ", ")
    }
}

private struct WithTitleMenu: ViewModifier {
    let poster: Poster
    let begun: BegunTitle?
    let forget: (() -> Void)?
    /// A finger that holds it sees more about it above the menu.
    let showsMore: Bool
    let isKept: Bool
    let corner: Double?
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    /// Of the poster's picture.
    @State private var place = CardPlace()

    func body(content: Content) -> some View {
        let content = content.environment(\.menuPlace, place).modifier(SpokenPoster(poster: poster, begun: nil, isKept: isKept, isElsewhere: begun != nil))
        // What the menu says is only worked out once it opens, and so is what is above it.
        #if os(iOS)
        let shape = corner.map { AnyShape(RoundedRectangle(cornerRadius: $0)) } ?? theme.posterShape
        if showsMore {
            content
                .contentShape(.contextMenuPreview, shape)
                .contextMenu { menu } preview: { HeldCard(poster: poster, core: core, measures: measures) }
        } else {
            content
                .contentShape(.contextMenuPreview, shape)
                .contextMenu { menu }
        }
        #else
        content.contextMenu { menu }
        #endif
    }

    private var menu: TitleMenu { TitleMenu(poster: poster, begun: begun, forget: forget, core: core, stage: stage, place: place) }
}

extension View {
    /// The menu of a poster.
    /// - Parameters:
    ///   - begun: it stands in "Continue watching". The part of it that VoiceOver reads needs `speaksMenu` too.
    ///   - forget: takes the viewer's place in it away. `nil` where there is none.
    ///   - showsMore: off for what says it all already.
    ///   - isKept: it stands in the library.
    ///   - corner: of what lifts from the page, where that isn't a poster.
    func titleMenu(_ poster: Poster, begun: BegunTitle? = nil, forget: (() -> Void)? = nil, showsMore: Bool = true, isKept: Bool = false,
                   corner: Double? = nil) -> some View {
        modifier(WithTitleMenu(poster: poster, begun: begun, forget: forget, showsMore: showsMore, isKept: isKept, corner: corner))
    }

    /// The first lines of that menu, on what VoiceOver reads of such a card.
    func speaksMenu(of poster: Poster, begun: BegunTitle) -> some View { modifier(SpokenPoster(poster: poster, begun: begun, isKept: false)) }
}

extension Core {
    /// Without such an add-on there is only something to read.
    var givesSources: Bool { addons.contains { $0.gives.contains(.sources) } }
}

extension Listed {
    init(_ title: TitleRef, shape: PosterShape = .poster) { self.init(type: title.type, id: title.id, name: title.name, poster: title.poster, shape: shape) }
}

extension Poster {
    init(_ kept: KeptTitle) { self.init(id: kept.id, type: kept.type, name: kept.name, poster: kept.poster, shape: kept.shape) }
}
