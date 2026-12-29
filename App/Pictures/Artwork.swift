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
    /// There is a connection, but no picture at the address.
    var onMissing: () -> Void = {}

    @Environment(\.theme) private var theme
    @Environment(\.displayScale) private var scale
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var made: (key: Key, picture: CGImage)?
    @State private var failed = false
    /// It didn't come because there was no connection.
    @State private var failedOffline = false
    @Environment(\.isOffline) private var isOffline

    private struct Key: Equatable {
        var address: URL?
        var cut: Cut
    }

    var body: some View {
        let key = Key(address: address, cut: cut), exact = made?.key == key ? made?.picture : Pictures.shared.ready(address, cut)
        // While a window changes its size, the last one stays until the right one is there.
        let old = [.plain, .card, .melting].contains(shape) && made?.key.address == address ? made?.picture : nil
        ZStack {
            if let picture = exact ?? old {
                Image(decorative: picture, scale: scale).resizable().scaledToFill().frame(width: size.width, height: size.height).clipped()
                if let number {
                    RoundedRectangle(cornerRadius: cut.corner).fill(.black.opacity(0.5))
                    EpisodeNumber(number: number, size: size)
                }
            } else if shape == .melting {
                unfinished.mask { Melt.Shade() }
            } else {
                unfinished
            }
        }
        .frame(width: size.width, height: size.height)
        .task(id: Attempt(key: key, again: failedOffline && !isOffline)) {
            guard let address, exact == nil else { return }
            if old != nil { do { try await Task.sleep(for: .milliseconds(200)) } catch { return } }
            failed = false
            let picture = await Pictures.shared.picture(address, key.cut)
            guard !Task.isCancelled else { return }
            withAnimation(Motion.quick(reduced: reducesMotion)) {
                if let picture { made = (key, picture) } else { failed = true }
                failedOffline = picture == nil && isOffline
            }
            if picture == nil, !isOffline { onMissing() }
        }
        // The store keeps what may come back, within its limit.
        .onDisappear { made = nil }
        .accessibilityHidden(true)
        // Whoever turns the screen's colours round still wants to see pictures as they are.
        .accessibilityIgnoresInvertColors()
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
    }

    /// The same shape in one colour.
    private var blank: some View { outline.fill(theme.surface) }

    private func drawn(_ drawing: Drawing) -> some View {
        DrawnArt(drawing: drawing, size: size)
            // Half of the line falls outside, and is cut off.
            .overlay { if let border = cut.border { outline.stroke(border.tone, lineWidth: border.width * 2) } }
            .clipShape(outline)
    }

    private var outline: AnyShape {
        if shape == .plain { AnyShape(Rectangle()) }
        else if cut.notch > 0 { AnyShape(Notched(notch: cut.notch)) }
        else { AnyShape(RoundedRectangle(cornerRadius: cut.corner)) }
    }

    private var cut: Cut { Self.cut(size, shape, scale: scale, anchor: anchor, theme) }

    /// What the store has to make for such a picture. It can be asked for before the picture is on screen.
    static func cut(_ size: CGSize, _ shape: Shape, scale: Double, anchor: UnitPoint = .center, _ theme: Theme) -> Cut {
        var cut = Cut(size: size, scale: scale, anchor: CGPoint(x: anchor.x, y: anchor.y))
        switch shape {
        case .plain: break
        case .poster: (cut.corner, cut.notch, cut.border) = (theme.posterCorner, theme.notch, theme.posterBorder)
        case .still: cut.corner = theme.stillCorner
        case .smallStill: cut.corner = theme.smallCorner
        case .card: cut.corner = theme.cardCorner
        case .melting: (cut.corner, cut.melts) = (theme.cardCorner, true)
        }
        return cut
    }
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

extension EnvironmentValues {
    @Entry var isOffline = false
}
