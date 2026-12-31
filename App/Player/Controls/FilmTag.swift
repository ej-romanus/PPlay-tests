import Accessibility
import SwiftUI

/// A few words at the top of the film, about what a finger or a key just did.
struct FilmTag: View {
    let text: String
    let layout: PlayerLayout
    var icon: Icon?
    /// The top bar has that place then.
    var showsControls = false
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        HStack(spacing: 9) {
            if let icon { IconView(icon, size: 20) }
            Text(text).lettering(15, .bold).lineLimit(3).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
        }
        .onFilm()
        .frame(maxWidth: 440, minHeight: 40)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.horizontal, layout.side)
        .padding(.top, showsControls ? layout.underLabels(typeSize) : layout.isCompact ? 136 : max(18, layout.top))
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .allowsHitTesting(false)
        .onChange(of: text, initial: true) { AccessibilityNotification.Announcement(text).post() }
    }
}
