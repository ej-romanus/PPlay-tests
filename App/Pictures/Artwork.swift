import SwiftUI

/// A poster, a still or the picture behind a title, finished before it is on screen. Its size is known from the start, so
/// nothing moves when it arrives.
struct Artwork: View {
    enum Shape { case poster, still, smallStill, card, melting, plain }

    let address: URL?
    let size: CGSize
    var shape = Shape.plain
    /// The part that stays when the picture has another shape.
    var anchor = UnitPoint.center
    /// Shows its picture while this one isn't there yet.
    var before: PageOrigin?
    /// Stands in for a picture that isn't anywhere. Without it there is only a shape in one colour.
    var drawing: Drawing?
    /// Another address can follow, so what stands in waits.
    var hasMore = false
    /// The picture is of the whole title, and this is the number of its episode.
    var number: String?
    /// One of the few that the page is about, so its turn comes before what else is on the page.
    var isUrgent = false
    /// The picture is no poster, such as a channel's logo. All of it is shown inside of a poster's shape, with this name below it.
    var wholeOver: String?
    /// There is a connection, but no picture at the address.
    var onMissing: () -> Void = {}

    @Environment(\.theme) private var theme
    @Environment(\.displayScale) private var scale
    @State private var made: (key: Key, picture: CGImage)?
    @State private var shown = ShownPicture()
    @State private var failed = false
    /// It didn't come because there was no connection.
    @State private var failedOffline = false
    @Environment(\.isOffline) private var isOffline

    private struct Key: Equatable {
        var address: URL?
        var cut: Cut
    }

    var body: some View {
        let key = Key(address: address, cut: wanted), exact = made?.key == key ? made?.picture : Pictures.shared.ready(address, key.cut) ?? shown.picture(address, key.cut)
        // While a window changes its size, the last one stays until the right one is there.
        let old = [.plain, .card, .melting].contains(shape) && made?.key.address == address ? made?.picture : nil
        ZStack {
            if let picture = exact, let wholeOver {
                whole(picture, over: wholeOver).zIndex(1)
            } else if let picture = exact ?? old {
                Group {
                    Image(decorative: picture, scale: scale).resizable().scaledToFill().frame(width: size.width, height: size.height).clipped()
                    if let number {
                        RoundedRectangle(cornerRadius: cut.corner).fill(.black.opacity(0.5))
                        EpisodeNumber(number: number, size: size)
                    }
                }
                .zIndex(1)
            } else if shape == .melting {
                unfinished.mask { Melt.Shade() }
            } else {
                // It stays whole below the picture that comes in, and goes once nothing of it can be seen. If both were half there, the page would
                // shine through.
                unfinished.transition(.asymmetric(insertion: .identity, removal: .opacity.animation(.linear(duration: 0.01).delay(0.18))))
            }
        }
        .frame(width: size.width, height: size.height)
        .task(id: Attempt(key: key, again: failedOffline && !isOffline, isMissing: exact == nil)) {
            guard let address else { return }
            if let exact { return shown.keep(exact, address, key.cut) }
            if old != nil { do { try await Task.sleep(for: .milliseconds(200)) } catch { return } }
            failed = false
            let picture = await Pictures.shared.picture(address, key.cut, haste: isUrgent ? .veryHigh : .normal)
            guard !Task.isCancelled else { return }
            withAnimation(Motion.fade) {
                if let picture { made = (key, picture) } else { failed = true }
                failedOffline = picture == nil && isOffline
            }
            if picture == nil, !isOffline { onMissing() }
        }
        // The store keeps what may come back, within its limit.
        .onDisappear {
            made = nil
            shown.forget()
        }
        .accessibilityHidden(true)
        // Whoever turns the screen's colours round still wants to see pictures as they are.
        .accessibilityIgnoresInvertColors()
    }

    /// Around it.
    private static let room: CGFloat = 10

    private func whole(_ picture: CGImage, over name: String) -> some View {
        VStack(spacing: 6) {
            Image(decorative: picture, scale: scale).frame(maxHeight: .infinity)
            // Other themes have it below every poster.
            if !theme.namesPosters { Text(name).lettering(13, .semibold).foregroundStyle(theme.text).lineLimit(1).dynamicTypeSize(...DynamicTypeSize.xxLarge) }
        }
        .padding(Self.room)
        .frame(width: size.width, height: size.height)
        .background { blank }
        .overlay { line }
        .clipShape(outline)
    }

    /// While the picture isn't there, or when there is none.
    @ViewBuilder private var unfinished: some View {
        if let drawing, address == nil || failed && (!hasMore || failedOffline) {
            drawn(drawing)
        } else if let before, !failed {
            before.art(filling: size, corner: cut.corner, anchor: anchor)
        } else {
            blank
        }
    }

    private struct Attempt: Equatable {
        var key: Key
        var again: Bool
        /// The store let go of it before this one could keep it.
        var isMissing: Bool
    }

    /// The same shape in one colour. Its edge is a larger shape behind it, because many of these can move at once, and cutting costs time.
    @ViewBuilder private var blank: some View {
        if let border = cut.border {
            ZStack {
                outline.fill(border.tone)
                outline.fill(theme.surface).padding(border.width)
            }
        } else {
            outline.fill(theme.surface)
        }
    }

    private func drawn(_ drawing: Drawing) -> some View {
        DrawnArt(drawing: drawing, size: size)
            .overlay { line }
            .clipShape(outline)
    }

    /// Half of it falls outside, and is cut off.
    @ViewBuilder private var line: some View { if let border = cut.border { outline.stroke(border.tone, lineWidth: border.width * 2) } }

    private var outline: AnyShape {
        if shape == .plain { AnyShape(Rectangle()) }
        else if cut.notch > 0 { AnyShape(Notched(notch: cut.notch)) }
        else { AnyShape(RoundedRectangle(cornerRadius: cut.corner)) }
    }

    private var cut: Cut { Self.cut(size, shape, scale: scale, anchor: anchor, theme) }

    /// What the store makes.
    private var wanted: Cut {
        guard wholeOver != nil else { return cut }
        let words: CGFloat = theme.namesPosters ? 0 : 26, room = CGSize(width: max(1, size.width - 2 * Self.room), height: max(1, size.height - 2 * Self.room - words))
        // With corners, a logo that one can see through doesn't get a black ground.
        return Cut(size: room, scale: scale, corner: 4, keepsShape: true)
    }

    /// What the store has to make for such a picture. It can be asked for before the picture is on screen.
    static func cut(_ size: CGSize, _ shape: Shape, scale: Double, anchor: UnitPoint = .center, _ theme: Theme) -> Cut {
        var cut = Cut(size: size, scale: scale, anchor: CGPoint(x: anchor.x, y: anchor.y))
        switch shape {
        case .plain: break
        case .poster: (cut.corner, cut.notch, cut.border) = (theme.posterCorner, theme.notch, theme.posterBorder ?? theme.pictureEdge(scale: scale))
        case .still: (cut.corner, cut.border) = (theme.stillCorner, theme.pictureEdge(scale: scale))
        case .smallStill: (cut.corner, cut.border) = (theme.smallCorner, theme.pictureEdge(scale: scale))
        case .card: cut.corner = theme.cardCorner
        case .melting: (cut.corner, cut.melts) = (theme.cardCorner, true)
        }
        return cut
    }
}

/// What a view shows from the store's memory. The store lets go of pictures when it likes, also of those on screen, and the view would be
/// empty the next time it is drawn. Its image has the picture anyway, so keeping it here costs nothing, and draws nothing again.
@MainActor final class ShownPicture {
    private var kept: (address: URL, cut: Cut, picture: CGImage)?

    func picture(_ address: URL?, _ cut: Cut) -> CGImage? { kept.flatMap { $0.address == address && $0.cut == cut ? $0.picture : nil } }
    func keep(_ picture: CGImage, _ address: URL, _ cut: Cut) { kept = (address, cut, picture) }
    func forget() { kept = nil }
}

/// A box with a round bite out of each corner, like a ticket.
struct Notched: Shape {
    var notch: Double

    func path(in area: CGRect) -> Path {
        var path = Path()
        path.move(to: CGPoint(x: area.minX + notch, y: area.minY))
        path.addLine(to: CGPoint(x: area.maxX - notch, y: area.minY))
        path.addArc(center: CGPoint(x: area.maxX, y: area.minY), radius: notch, startAngle: .degrees(180), endAngle: .degrees(90), clockwise: true)
        path.addLine(to: CGPoint(x: area.maxX, y: area.maxY - notch))
        path.addArc(center: CGPoint(x: area.maxX, y: area.maxY), radius: notch, startAngle: .degrees(270), endAngle: .degrees(180), clockwise: true)
        path.addLine(to: CGPoint(x: area.minX + notch, y: area.maxY))
        path.addArc(center: CGPoint(x: area.minX, y: area.maxY), radius: notch, startAngle: .degrees(0), endAngle: .degrees(270), clockwise: true)
        path.addLine(to: CGPoint(x: area.minX, y: area.minY + notch))
        path.addArc(center: CGPoint(x: area.minX, y: area.minY), radius: notch, startAngle: .degrees(90), endAngle: .degrees(0), clockwise: true)
        path.closeSubpath()
        return path
    }
}

extension Theme {
    /// A poster's outline.
    var posterShape: AnyShape { notch > 0 ? AnyShape(Notched(notch: notch)) : AnyShape(RoundedRectangle(cornerRadius: posterCorner)) }
}

extension EnvironmentValues {
    @Entry var isOffline = false
}
