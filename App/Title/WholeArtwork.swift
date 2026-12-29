import SwiftUI

/// All of a title's artwork, of which its page only has room for a part. It unrolls out of that part while the page around it goes dark,
/// and the next tap rolls it up again. Lies over the page.
struct WholeArtwork: View {
    let title: TitleRef
    let name: String
    let isDecided: Bool
    /// Where the page has its part.
    let place: CardPlace
    /// Of that part.
    let anchor: UnitPoint
    /// Everything is back in its place.
    let onEnd: () -> Void

    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.displayScale) private var scale
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @State private var found: (picture: CGImage, from: CGRect)?
    @State private var isSeen = false
    @State private var isOpen = false
    @State private var isLeaving = false

    var body: some View {
        GeometryReader { area in
            ZStack(alignment: .topLeading) {
                (theme.isLight ? Color.black : theme.background.color).opacity(isOpen ? 1 : 0)
                if let found {
                    let corner = area.frame(in: .global).origin
                    Unrolling(picture: found.picture, way: way(found).moved(by: CGSize(width: -corner.x, height: -corner.y)),
                              corner: measures.hasTopBar ? theme.cardCorner : 0, part: isOpen || reducesMotion ? 1 : 0)
                        .opacity(isSeen ? 1 : 0)
                }
            }
            .frame(width: area.size.width, height: area.size.height, alignment: .topLeading)
        }
        .ignoresSafeArea()
        .contentShape(Rectangle())
        .onTapGesture(perform: close)
        // Whoever swipes it away means the same.
        .gesture(DragGesture(minimumDistance: 14).onEnded { _ in close() })
        .background { Button("Close", action: close).keyboardShortcut(.cancelAction).opacity(0).accessibilityHidden(true) }
        .allowsHitTesting(!isLeaving)
        .accessibilityElement()
        .accessibilityLabel(tr("Artwork of \(name)"))
        .accessibilityAddTraits([.isImage, .isModal])
        .accessibilityAction(.default, close)
        .accessibilityAction(.escape, close)
        .task { await open() }
    }

    private func way(_ found: (picture: CGImage, from: CGRect)) -> Unroll {
        let size = CGSize(width: found.picture.width, height: found.picture.height)
        return Unroll(of: size, from: found.from, anchor: Cut(size: found.from.size, scale: 1, anchor: CGPoint(x: anchor.x, y: anchor.y)).anchor(of: size),
                      in: measures.artRoom)
    }

    private func open() async {
        // As sharp as it can be shown here.
        let cut = Cut(size: measures.artRoom.size, scale: scale, keepsShape: true)
        guard let picture = await TitlePictures.shared.first(for: TitlePictures.Wanted(title, .wide, isDecided: isDecided), cut), let from = place.area, !Task.isCancelled
        else { return onEnd() }
        found = (picture, from)
        // It has to be there once before it can move.
        do { try await Task.sleep(for: .milliseconds(20)) } catch { return }
        withAnimation(.easeOut(duration: 0.16)) { isSeen = true }
        withAnimation(reducesMotion ? .easeOut(duration: 0.2) : .smooth(duration: 0.44)) { isOpen = true }
    }

    private func close() {
        guard !isLeaving else { return }
        // Nothing has come yet.
        guard found != nil else { return onEnd() }
        isLeaving = true
        withAnimation(reducesMotion ? .easeOut(duration: 0.2) : .smooth(duration: 0.36)) { isOpen = false }
        withAnimation(.easeIn(duration: 0.16).delay(reducesMotion ? 0 : 0.22)) { isSeen = false } completion: { onEnd() }
    }
}

/// The way from a part of a picture to all of it.
struct Unroll: Equatable {
    /// What is seen of it, and where all of it would be, at the start and at the end.
    var from: (seen: CGRect, all: CGRect)
    var to: CGRect

    /// - Parameters:
    ///   - part: where the part is.
    ///   - anchor: of the part.
    init(of picture: CGSize, from part: CGRect, anchor: CGPoint, in room: CGRect) {
        let fill = max(part.width / picture.width, part.height / picture.height)
        let size = CGSize(width: picture.width * fill, height: picture.height * fill)
        from = (part, CGRect(x: part.minX + (part.width - size.width) * anchor.x, y: part.minY + (part.height - size.height) * anchor.y, width: size.width, height: size.height))
        to = Self.target(of: picture, from: part, in: room)
    }

    /// Below the part's own upper edge when there is room, so that all of it only comes out from under the page. Or else as large as it goes.
    static func target(of picture: CGSize, from part: CGRect, in room: CGRect) -> CGRect {
        let high = part.width * picture.height / picture.width, top = max(part.minY, room.minY)
        if part.minX >= room.minX, part.maxX <= room.maxX, high >= part.height, top + high <= room.maxY { return CGRect(x: part.minX, y: top, width: part.width, height: high) }
        let fit = min(room.width / picture.width, room.height / picture.height)
        let size = CGSize(width: picture.width * fit, height: picture.height * fit)
        return CGRect(x: room.midX - size.width / 2, y: room.midY - size.height / 2, width: size.width, height: size.height)
    }

    func moved(by step: CGSize) -> Unroll {
        var moved = self
        moved.from = (from.seen.offsetBy(dx: step.width, dy: step.height), from.all.offsetBy(dx: step.width, dy: step.height))
        moved.to = to.offsetBy(dx: step.width, dy: step.height)
        return moved
    }

    func at(_ part: Double) -> (seen: CGRect, all: CGRect) { (Self.between(from.seen, to, part), Self.between(from.all, to, part)) }

    private static func between(_ a: CGRect, _ b: CGRect, _ part: Double) -> CGRect {
        CGRect(x: a.minX + (b.minX - a.minX) * part, y: a.minY + (b.minY - a.minY) * part,
               width: a.width + (b.width - a.width) * part, height: a.height + (b.height - a.height) * part)
    }

    static func == (a: Unroll, b: Unroll) -> Bool { a.from == b.from && a.to == b.to }
}

private struct Unrolling: View, Animatable {
    let picture: CGImage
    let way: Unroll
    let corner: Double
    /// How far it is, from 0 to 1.
    var part: Double

    var animatableData: Double {
        get { part }
        set { part = newValue }
    }

    var body: some View {
        let (seen, all) = way.at(part)
        Image(decorative: picture, scale: 1).resizable()
            .frame(width: all.width, height: all.height)
            .offset(x: all.minX - seen.minX, y: all.minY - seen.minY)
            .frame(width: seen.width, height: seen.height, alignment: .topLeading)
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .circular))
            .offset(x: seen.minX, y: seen.minY)
            // Whoever turns the screen's colours round still wants to see pictures as they are.
            .accessibilityIgnoresInvertColors()
    }
}

extension TitlePictures {
    /// The first picture that there really is.
    func first(for wanted: Wanted, _ cut: Cut) async -> CGImage? {
        var search = search(for: wanted)
        while !search.isOver, !Task.isCancelled {
            if let address = search.address {
                if let picture = await Pictures.shared.picture(address, cut) { return picture }
                search.address = nil
            } else {
                search = await next(after: search, for: wanted)
            }
        }
        return nil
    }
}
