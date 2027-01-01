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
    /// Once it can be seen, in whichever lettering.
    var onThere: () -> Void = {}

    @Environment(\.displayScale) private var scale
    @Environment(\.isOffline) private var isOffline
    @Environment(\.letters) private var letters
    @State private var made: (key: Key, picture: CGImage)?
    @State private var shown = ShownPicture()
    /// A picture that is on the device comes within this moment, so the name doesn't flash up before it.
    @State private var isLate = false

    private struct Key: Equatable {
        var address: URL?
        var cut: Cut
    }

    private struct Attempt: Equatable {
        var key: Key
        var isOffline: Bool
        /// The store let go of it before this one could keep it.
        var isMissing: Bool
    }

    var body: some View {
        let cut = Cut(size: CGSize(width: min(width, (430 * letters).rounded()), height: (size * letters * 2.1).rounded()), scale: scale, isLogo: true)
        let key = Key(address: logo, cut: cut)
        let exact = made?.key == key ? made?.picture : Pictures.shared.ready(logo, cut) ?? shown.picture(logo, cut)
        // While a window changes its size, the last one stays until the right one is there.
        let picture = exact ?? (logo != nil && made?.key.address == logo ? made?.picture : nil)
        let showsWords = isLate || logo == nil
        ZStack(alignment: isCentred ? .bottom : .bottomLeading) {
            if let picture { Image(decorative: picture, scale: scale).transition(.opacity) }
            else { BigTitle(text: name, size: size, width: width, isCentred: isCentred).opacity(showsWords ? 1 : 0).transition(.opacity) }
        }
        .onChange(of: picture != nil || showsWords, initial: true) { _, isThere in if isThere { onThere() } }
        .task {
            if logo != nil { try? await Task.sleep(for: .milliseconds(200)) }
            isLate = true
        }
        .task(id: Attempt(key: key, isOffline: isOffline, isMissing: exact == nil)) {
            guard let logo else { return }
            if let exact { return shown.keep(exact, logo, cut) }
            // There are only one or two on a page, and words that turn into others are seen at once.
            guard let picture = await Pictures.shared.picture(logo, cut, haste: .veryHigh), !Task.isCancelled else { return }
            withAnimation(Motion.fade) { made = (key, picture) }
        }
        .onDisappear {
            made = nil
            shown.forget()
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(name)
        .accessibilityAddTraits(.isHeader)
    }
}
