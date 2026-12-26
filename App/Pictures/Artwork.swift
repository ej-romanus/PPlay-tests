import SwiftUI

/// A poster, a still or the picture behind a title, finished before it is on screen. Its size is known from the start, so
/// nothing moves when it arrives.
struct Artwork: View {
    enum Shape { case poster, still, smallStill, card, plain }

    let address: URL?
    let size: CGSize
    var shape = Shape.plain
    /// The part that stays when the picture has another shape.
    var anchor = UnitPoint.center
    /// Stands in for a picture that doesn't come.
    var name: String?
    /// That is an episode's number, which is shown large.
    var isNumber = false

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
        let old = [.plain, .card].contains(shape) && made?.key.address == address ? made?.picture : nil
        ZStack {
            if let picture = exact ?? old {
                Image(decorative: picture, scale: scale).resizable().scaledToFill().frame(width: size.width, height: size.height).clipped()
            } else {
                blank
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
        }
        // The store keeps what may come back, within its limit.
        .onDisappear { made = nil }
        .accessibilityHidden(true)
    }

    private struct Attempt: Equatable {
        var key: Key
        var again: Bool
    }

    /// The same shape in one colour.
    private var blank: some View {
        let isMissing = failed || address == nil
        let fill = isMissing && isNumber && name != nil ? theme.selected : theme.surface
        return ZStack {
            if shape == .plain { Rectangle().fill(fill) }
            else if cut.notch > 0 { Notched(notch: cut.notch).fill(fill) }
            else { RoundedRectangle(cornerRadius: cut.corner).fill(fill) }
            if let name, isMissing, isNumber {
                Text(name).titleLettering(shape == .still ? 60 : 34).foregroundStyle(theme.ink).lineLimit(1).minimumScaleFactor(0.5).padding(8)
            } else if let name, isMissing {
                Text(name).lettering(14, .semibold).foregroundStyle(theme.muted).multilineTextAlignment(.center).padding(10).minimumScaleFactor(0.7)
            }
        }
    }

    private var cut: Cut {
        var cut = Cut(size: size, scale: scale, anchor: CGPoint(x: anchor.x, y: anchor.y))
        switch shape {
        case .plain: break
        case .poster: (cut.corner, cut.notch, cut.border) = (theme.posterCorner, theme.notch, theme.posterBorder)
        case .still: cut.corner = theme.stillCorner
        case .smallStill: cut.corner = theme.smallCorner
        case .card: cut.corner = theme.cardCorner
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
