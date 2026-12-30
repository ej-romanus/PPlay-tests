import SwiftUI

/// What can be done with a title without opening its page: it comes up when a poster is held, or clicked with the other button.
private struct TitleMenu: View {
    let poster: Poster
    var forget: (() -> Void)?
    // From outside, because a menu is a place of its own.
    let core: Core
    let stage: Stage
    let place: CardPlace

    var body: some View {
        let title = TitleRef(poster), listed = Listed(title, shape: poster.shape)
        if core.givesSources { MenuButton(tr("Play"), .film) { stage.play(title, with: core) } }
        if core.givesSources, FilmQueue.takes(type: poster.type) {
            let queue = FilmQueue.shared, isIn = queue.holds(poster.id)
            MenuButton(isIn ? tr("Remove from queue") : tr("Add to queue"), isIn ? .close : .rows) {
                withAnimation(.easeOut(duration: 0.25)) { queue.toggle(title) }
            }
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
        if core.saved.contains(poster.id) {
            MenuButton(tr("Remove from library"), .close) { Keeping.shared.remove(listed, with: core) }
        } else {
            // The menu goes back into the poster first.
            MenuButton(tr("Add to library"), .plus) { Keeping.shared.keep(listed, from: place.area, after: .milliseconds(260), with: core) }
        }
        // A series is marked on its page, by its episodes.
        if poster.type == "movie" {
            let isWatched = core.watched.contains(poster.id)
            MenuButton(isWatched ? tr("Mark not watched") : tr("Mark watched"), isWatched ? .eyeoff : .eye) {
                core.send(.markFilm(title: listed, watched: !isWatched))
            }
        }
        // Of one that they aren't interested in, the line below takes that back.
        if poster.type == "movie" || poster.type == "series", !Unwanted.shared.ids.contains(poster.id) {
            opinion(.like, tr("I like this"), .thumbup, .thumbupon)
            opinion(.love, tr("Love this"), .thumbsup, .thumbsupon)
        }
        // What the viewer kept or has begun isn't a suggestion.
        if Unwanted.shared.ids.contains(poster.id) {
            MenuButton(tr("Suggest it again"), .turn) { Unwanted.shared.remove(poster.id) }
        } else if !core.saved.contains(poster.id), !core.seen.contains(poster.id) {
            MenuButton(tr("Not interested"), .eyeoff) {
                withAnimation(.easeOut(duration: 0.25)) { Opinions.shared.say(.not, of: poster) }
                EndlessRows.forget(poster.id)
            }
        }
        if let forget { MenuButton(tr("Forget my place"), .turn, act: forget) }
        if let page = title.page {
            ShareLink(item: page, subject: Text(poster.name)) { Label { Text("Share") } icon: { Image("icon-\(Icon.link.rawValue)") } }
        }
    }

    /// The filled one takes it back.
    private func opinion(_ thumb: Opinions.Thumb, _ name: String, _ icon: Icon, _ on: Icon) -> some View {
        let isOn = Opinions.shared.of(poster.id) == thumb
        return MenuButton(name, isOn ? on : icon) { [core, poster] in
            Task { await Opinions.shared.answer(isOn ? nil : thumb, of: poster, with: core) }
        }
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// One line of a menu. The system draws the menu, so its icon is a plain picture.
struct MenuButton: View {
    let name: String
    let icon: Icon
    let act: () -> Void

    init(_ name: String, _ icon: Icon, act: @escaping () -> Void) { (self.name, self.icon, self.act) = (name, icon, act) }

    var body: some View { Button(action: act) { Label { Text(name) } icon: { Image("icon-\(icon.rawValue)") } } }
}

/// The first lines of the menu, for whoever can't hold a poster: VoiceOver, Voice Control's "Show actions" and Switch Control have them right
/// on it. They are only made while one of these is on, because a page has hundreds of posters.
private struct SpokenPoster: ViewModifier {
    let poster: Poster
    /// The library says more about each title itself, and removes it.
    let isKept: Bool
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Assisted private var isAssisted

    func body(content: Content) -> some View {
        if !isAssisted {
            content
        } else if isKept {
            content.accessibilityActions { actions }
        } else {
            content.accessibilityValue(place).accessibilityActions { actions }
        }
    }

    @ViewBuilder private var actions: some View {
        let title = TitleRef(poster), listed = Listed(title, shape: poster.shape)
        if core.givesSources { Button("Play") { stage.play(title, with: core) } }
        if !isKept {
            if core.saved.contains(poster.id) {
                Button("Remove from library") { Keeping.shared.remove(listed, with: core) }
            } else {
                Button("Add to library") { Keeping.shared.keep(listed, from: nil, with: core) }
            }
        }
        if poster.type == "movie" {
            let isWatched = core.watched.contains(poster.id)
            Button(isWatched ? tr("Mark not watched") : tr("Mark watched")) { core.send(.markFilm(title: listed, watched: !isWatched)) }
        }
    }

    private var place: String {
        [core.watched.contains(poster.id) ? tr("Watched", "single") : nil, core.saved.contains(poster.id) ? tr("In your library") : nil]
            .compactMap { $0 }.joined(separator: ", ")
    }
}

private struct WithTitleMenu: ViewModifier {
    let poster: Poster
    let forget: (() -> Void)?
    /// A finger that holds it sees more about it above the menu.
    let showsMore: Bool
    let isKept: Bool
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    /// Of the poster's picture.
    @State private var place = CardPlace()

    func body(content: Content) -> some View {
        let content = content.environment(\.menuPlace, place).modifier(SpokenPoster(poster: poster, isKept: isKept))
        // What the menu says is only worked out once it opens, and so is what is above it.
        #if os(iOS)
        let shape = RoundedRectangle(cornerRadius: theme.posterCorner)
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

    private var menu: TitleMenu { TitleMenu(poster: poster, forget: forget, core: core, stage: stage, place: place) }
}

extension View {
    /// The menu of a poster.
    /// - Parameters:
    ///   - forget: takes the viewer's place in it away. `nil` where there is none.
    ///   - showsMore: off for what says it all already.
    ///   - isKept: it stands in the library.
    func titleMenu(_ poster: Poster, forget: (() -> Void)? = nil, showsMore: Bool = true, isKept: Bool = false) -> some View {
        modifier(WithTitleMenu(poster: poster, forget: forget, showsMore: showsMore, isKept: isKept))
    }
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
