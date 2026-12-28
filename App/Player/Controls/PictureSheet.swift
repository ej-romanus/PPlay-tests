import SwiftUI
import UniformTypeIdentifiers

/// A picture of the film that was just taken.
struct FilmPicture: Identifiable {
    let url: URL
    var id: URL { url }
}

#if os(iOS)
/// Apple's own sheet, with Photos, Files, Messages and the rest.
struct PictureSheet: UIViewControllerRepresentable {
    let picture: FilmPicture

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [picture.url], applicationActivities: nil)
    }

    func updateUIViewController(_ sheet: UIActivityViewController, context: Context) {}
}
#endif

extension View {
    /// Keeps the picture or sends it.
    @ViewBuilder func offers(_ picture: Binding<FilmPicture?>) -> some View {
        #if os(iOS)
        sheet(item: picture) { PictureSheet(picture: $0).presentationDetents([.medium, .large]).ignoresSafeArea() }
        #else
        // The Mac asks where to put it.
        fileMover(isPresented: Binding { picture.wrappedValue != nil } set: { if !$0 { picture.wrappedValue = nil } }, file: picture.wrappedValue?.url) { _ in }
        #endif
    }
}
