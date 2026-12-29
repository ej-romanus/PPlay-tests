import ImageIO
import SwiftUI
import UniformTypeIdentifiers

/// The year as one picture to send, 1080 x 1920. It is only drawn once someone sends it, with the posters that the page has already.
struct YearShare: Transferable {
    let year: Year
    let theme: Theme
    /// As large as they are on the page, which is how they are kept.
    let poster: CGSize
    let scale: Double

    static var transferRepresentation: some TransferRepresentation {
        DataRepresentation(exportedContentType: .jpeg) { try await $0.jpeg() }
    }

    @MainActor func jpeg() throws -> Data {
        let drawing = ImageRenderer(content: YearSheet(share: self).environment(\.theme, theme))
        (drawing.scale, drawing.isOpaque) = (3, true)
        let data = NSMutableData()
        guard let picture = drawing.cgImage, let target = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil)
        else { throw CocoaError(.fileWriteUnknown) }
        CGImageDestinationAddImage(target, picture, [kCGImageDestinationLossyCompressionQuality: 0.9] as CFDictionary)
        guard CGImageDestinationFinalize(target) else { throw CocoaError(.fileWriteUnknown) }
        return data as Data
    }
}

/// What is on that picture. It has titles and numbers, and nobody's name.
private struct YearSheet: View {
    let share: YearShare
    private let size = CGSize(width: 360, height: 640)

    var body: some View {
        let year = share.year, titles = Array(year.titles.prefix(YearWall.most)), width = size.width - 48
        let wall = YearWall(count: titles.count, in: CGSize(width: width, height: 420))
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top) {
                BigTitle(text: YearWords.name(year.number), size: 46, width: width - 70)
                Spacer(minLength: 0)
                Mark(height: 34, front: .white, back: .white.opacity(0.45))
            }
            Text(YearWords.count(year)).lettering(18, .bold).padding(.top, 4)
            Spacer(minLength: 16)
            VStack(alignment: .leading, spacing: YearWall.gap) {
                ForEach(Array(stride(from: 0, to: titles.count, by: wall.columns)), id: \.self) { start in
                    HStack(spacing: YearWall.gap) {
                        ForEach(titles[start..<min(start + wall.columns, titles.count)]) { picture($0, wall.poster) }
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .foregroundStyle(.white)
        .padding(.horizontal, 24).padding(.vertical, 44)
        .frame(width: size.width, height: size.height, alignment: .topLeading)
        .background { LinearGradient(colors: Year.tones(of: year.titles.first).map(\.color), startPoint: .top, endPoint: .bottom) }
        .dynamicTypeSize(.large)
    }

    /// Nothing can be waited for while this is drawn, so a poster that isn't in memory is a drawn one.
    @ViewBuilder private func picture(_ title: Year.Title, _ size: CGSize) -> some View {
        if let picture = Pictures.shared.ready(title.title.poster, Cut(poster: share.poster, scale: share.scale, theme: share.theme)) {
            Image(decorative: picture, scale: 1).resizable().frame(width: size.width, height: size.height)
        } else {
            DrawnArt(drawing: Drawing(title.title), size: size).clipShape(.rect(cornerRadius: min(share.theme.posterCorner, 6)))
        }
    }
}
