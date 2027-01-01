import SwiftUI

/// Where a card's picture is in the window. It is only looked up when someone asks, so a page that scrolls does nothing for it.
@MainActor
final class CardPlace {
    /// The views that tell this place, the newest last. While a bar changes its shape there can be more than one, and one of them can be empty.
    private var looks: [(id: UUID, look: () -> CGRect)] = []

    /// `nil` for a picture that isn't there or has no size yet.
    var area: CGRect? { looks.reversed().lazy.map { $0.look() }.first { $0.width > 1 && $0.height > 1 } }

    func add(_ id: UUID, _ look: @escaping () -> CGRect) {
        remove(id)
        looks.append((id, look))
    }

    func remove(_ id: UUID) { looks.removeAll { $0.id == id } }
}

extension EnvironmentValues {
    /// The place of the card around this view. Its picture says where it is.
    @Entry var cardPlace: CardPlace?
    /// The same for the menu around the card, which is outside of it.
    @Entry var menuPlace: CardPlace?
}

extension View {
    /// Put this on a card's picture, so that its page can grow out of it.
    func tellsPlace() -> some View { modifier(TellsPlace()) }
}

private struct TellsPlace: ViewModifier {
    @Environment(\.cardPlace) private var place
    @Environment(\.menuPlace) private var menu
    @State private var id = UUID()

    func body(content: Content) -> some View {
        content.background {
            if place != nil || menu != nil {
                GeometryReader { area in
                    Color.clear
                        .onAppear {
                            let look = { area.frame(in: .global) }
                            place?.add(id, look)
                            menu?.add(id, look)
                        }
                        .onDisappear {
                            place?.remove(id)
                            menu?.remove(id)
                        }
                }
                .accessibilityHidden(true)
            }
        }
    }
}

/// What a page grew out of, and goes back into.
struct PageOrigin {
    /// Where the picture was, in the window.
    var area: CGRect
    /// The same picture once more, of the same size.
    var art: AnyView
    var corner: Double
    /// Its colour is the page's.
    var poster: URL?
    /// Of whom it is, where that is known.
    var title: TitleRef?
    /// The picture is as wide as a film's, so it can stand at the top of any page until the page has its own.
    var isStill = false
    /// The page's colour from the first moment.
    var tint: Tone?
    #if os(iOS)
    /// The window before the page came, to show below a page that is pulled down.
    var before: UIView?
    #endif

    /// Whether the picture can stand at the top of the page. A poster would be cut to pieces there on wide artwork.
    func standsIn(_ measures: Measures) -> Bool { isStill || measures.kind == .phone && !measures.hasWideHero }

    /// The picture as large as another place needs it, exactly as the page cuts its own, so that nothing moves when that takes over.
    /// - Parameters:
    ///   - corner: of that place.
    ///   - anchor: the part that stays, `Measures.titleAnchor` on a title's page.
    @MainActor func art(filling size: CGSize, corner: Double = 0, anchor: UnitPoint) -> some View {
        let scale = max(size.width / area.width, size.height / area.height)
        let away = CGSize(width: (size.width - area.width * scale) * anchor.x, height: (size.height - area.height * scale) * anchor.y)
        let picture = art.frame(width: area.width, height: area.height)
        return ZStack(alignment: .topLeading) {
            // A little larger, for where the one over it has its own round corners.
            picture.scaleEffect(1.04)
            // Without the line that posters have in some themes.
            picture.clipShape(Rectangle().inset(by: isStill ? 0 : 2))
        }
        .scaleEffect(scale, anchor: .topLeading)
        .offset(away)
        .frame(width: size.width, height: size.height, alignment: .topLeading)
        .clipShape(RoundedRectangle(cornerRadius: corner))
    }

    /// The title's colour, or as long as nobody knows that, the one of the page it is opened from.
    @MainActor static func tint(of poster: URL?, on look: Look) -> Tone? {
        Pictures.shared.isTinted(poster) ? Pictures.shared.knownTint(of: poster) : look.tint
    }
}

/// A picture that leads to a title's page. The page grows out of it.
struct TitleCard<Label: View, Art: View>: View {
    let title: TitleRef
    /// A still, rather than a poster.
    var isStill = false
    /// A pointer that rests on it sees more of this.
    var preview: Poster?
    /// Before it opens.
    var onOpen: () -> Void = {}
    /// The picture alone, for while the page grows.
    let art: () -> Art
    let label: () -> Label

    @Environment(\.openTitle) private var openTitle
    @Environment(\.theme) private var theme
    @Environment(Look.self) private var look
    @State private var place = CardPlace()

    var body: some View {
        Button(action: open) {
            label()
                .overlay(alignment: .topTrailing) { HDRPickPosterBadge(title: title) }
                .environment(\.cardPlace, place)
        }
            .buttonStyle(.lift)
            // A poster's colour comes with the poster. Elsewhere it has to be there before the page is.
            .task(id: title.poster) { if isStill, let poster = title.poster { _ = await Pictures.shared.tint(of: poster) } }
            .previews(preview, origin: { origin }) { origin in
                onOpen()
                openTitle(title, from: origin)
            }
            #if DEBUG
            .onAppear {
                Showcase.cards[title.id] = open
                Showcase.keeps[title.id] = { Keeping.shared.keep(Listed(title), from: place.area, with: $0) }
                if let preview { Showcase.rests[title.id] = { Glances.shared.rest(on: preview, origin: { origin }) { openTitle(title, from: $0) } } }
            }
            #endif
    }

    private func open() {
        Glances.shared.close()
        onOpen()
        openTitle(title, from: origin)
    }

    /// `nil` when its picture isn't there.
    private var origin: PageOrigin? {
        place.area.map {
            PageOrigin(area: $0, art: AnyView(art()), corner: isStill ? theme.stillCorner : theme.posterCorner, poster: title.poster, title: title,
                       isStill: isStill, tint: PageOrigin.tint(of: title.poster, on: look))
        }
    }
}

extension TitleCard where Label == PosterView, Art == TitlePicture {
    /// A poster.
    /// - Parameter size: `nil` for the usual one.
    init(_ poster: Poster, size: CGSize, onOpen: @escaping () -> Void = {}) {
        let isFitted = poster.shape != .poster
        self.init(title: TitleRef(poster), preview: poster, onOpen: onOpen, art: { TitlePicture(title: TitleRef(poster), size: size, isFitted: isFitted) },
                  label: { PosterView(title: TitleRef(poster), size: size, isNew: Newness.isNew(poster.day), isFitted: isFitted) })
    }
}
