import SwiftUI

/// The film's artwork under a dark shade, for while there is no picture, with the way out and something in the middle.
struct FilmBackdrop<Content: View>: View {
    let about: FilmAbout
    let onClose: () -> Void
    @ViewBuilder let content: Content

    var body: some View {
        PlayerSpace { layout in
            ZStack(alignment: .topTrailing) {
                Color.black
                if let art = about.art ?? about.poster { Artwork(address: art, size: layout.size) }
                Color.black.opacity(0.66)
                ViewThatFits(in: .vertical) {
                    middle
                    ScrollView { middle }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(.horizontal, layout.side)
                .padding(.vertical, layout.top + 50)
                FilmButton("Close", .close, layout, action: onClose)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .padding(.trailing, layout.side - 6)
                    .padding(.top, layout.top)
                    .accessibilitySortPriority(1)
            }
            .foregroundStyle(.white)
        }
    }

    private var middle: some View {
        VStack(spacing: 14) { content }
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
    }
}
