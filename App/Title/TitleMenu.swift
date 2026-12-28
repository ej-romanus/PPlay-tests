import SwiftUI

/// What can be done with a title without opening its page: it comes up when a poster is held, or clicked with the other button.
private struct TitleMenu: View {
    let poster: Poster
    var forget: (() -> Void)?
    // From outside, because a menu is a place of its own.
    let core: Core
    let stage: Stage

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
            MenuButton(tr("Remove from library"), .close) { core.send(.removeFromLibrary(id: poster.id)) }
        } else {
            MenuButton(tr("Add to library"), .plus) { core.send(.keepTitle(title: listed)) }
        }
        // A series is marked on its page, by its episodes.
        if poster.type == "movie" {
            let isWatched = core.watched.contains(poster.id)
            MenuButton(isWatched ? tr("Mark not watched") : tr("Mark watched"), isWatched ? .eyeoff : .eye) {
                core.send(.markFilm(title: listed, watched: !isWatched))
            }
        }
        // What the viewer kept or has begun isn't a suggestion.
        if Unwanted.shared.ids.contains(poster.id) {
            MenuButton(tr("Suggest it again"), .turn) { Unwanted.shared.remove(poster.id) }
        } else if !core.saved.contains(poster.id), !core.seen.contains(poster.id) {
            MenuButton(tr("Not interested"), .eyeoff) { withAnimation(.easeOut(duration: 0.25)) { Unwanted.shared.add(poster) } }
        }
        if let forget { MenuButton(tr("Forget my place"), .turn, act: forget) }
        if let page = title.page {
            ShareLink(item: page, subject: Text(poster.name)) { Label { Text("Share") } icon: { Image("icon-\(Icon.link.rawValue)") } }
        }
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

private struct WithTitleMenu: ViewModifier {
    let poster: Poster
    let forget: (() -> Void)?
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(\.theme) private var theme

    func body(content: Content) -> some View {
        content
            #if os(iOS)
            .contentShape(.contextMenuPreview, RoundedRectangle(cornerRadius: theme.posterCorner))
            #endif
            // What the menu says is only worked out once it opens.
            .contextMenu { TitleMenu(poster: poster, forget: forget, core: core, stage: stage) }
    }
}

extension View {
    /// The menu of a poster.
    /// - Parameter forget: takes the viewer's place in it away. `nil` where there is none.
    func titleMenu(_ poster: Poster, forget: (() -> Void)? = nil) -> some View { modifier(WithTitleMenu(poster: poster, forget: forget)) }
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
