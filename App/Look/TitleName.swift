import SwiftUI

/// The name of a film or series over its artwork: in its own lettering, or in the theme's while that isn't there. Both stand on
/// the same line, so what is below them stays where it is.
struct TitleName: View {
    let name: String
    let logo: URL?
    /// The size of the theme's lettering. Its own is as high as two lines of that.
    let size: Double
    /// The room it has.
    let width: Double
    var isCentred = false

    @Environment(\.displayScale) private var scale
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Environment(\.isOffline) private var isOffline
    @State private var made: (key: Key, picture: CGImage)?
    /// A picture that is on the device comes within this moment, so the name doesn't flash up before it.
    @State private var isLate = false

    private struct Key: Equatable {
        var address: URL?
        var cut: Cut
    }

    private struct Attempt: Equatable {
        var key: Key
        var isOffline: Bool
    }

    var body: some View {
        let cut = Cut(size: CGSize(width: min(width, 430), height: (size * 2.1).rounded()), scale: scale, isLogo: true)
        let key = Key(address: logo, cut: cut)
        let exact = made?.key == key ? made?.picture : Pictures.shared.ready(logo, cut)
        // While a window changes its size, the last one stays until the right one is there.
        let picture = exact ?? (logo != nil && made?.key.address == logo ? made?.picture : nil)
        ZStack(alignment: isCentred ? .bottom : .bottomLeading) {
            if let picture { Image(decorative: picture, scale: scale).transition(.opacity) }
            else { BigTitle(text: name, size: size, width: width, isCentred: isCentred).opacity(isLate || logo == nil ? 1 : 0).transition(.opacity) }
        }
        .task {
            if logo != nil { try? await Task.sleep(for: .milliseconds(200)) }
            isLate = true
        }
        .task(id: Attempt(key: key, isOffline: isOffline)) {
            guard let logo, exact == nil, let picture = await Pictures.shared.picture(logo, cut), !Task.isCancelled else { return }
            withAnimation(Motion.quick(reduced: reducesMotion)) { made = (key, picture) }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(name)
        .accessibilityAddTraits(.isHeader)
    }
}
