import SwiftUI

/// Rows below each other in a list that only makes what is in sight. The posters that a flick sideways or a scroll down brings next are made
/// while one looks at a row, so that they are there at once and don't fade in.
struct PosterRows<Row: Identifiable, Content: View>: View {
    let rows: [Row]
    /// In the usual size. Empty for a row that has none.
    let posters: (Row) -> [Poster]
    @ViewBuilder let content: (Row) -> Content

    var body: some View {
        ForEach(rows) { row in
            content(row).modifier(MakesNext(own: posters(row), below: below(row)))
        }
    }

    /// The posters of the first row after this one that has some.
    private func below(_ row: Row) -> [Poster] {
        for next in rows.drop(while: { $0.id != row.id }).dropFirst() {
            let found = posters(next)
            if !found.isEmpty { return found }
        }
        return []
    }
}

/// It ends when the row is out of sight.
private struct MakesNext: ViewModifier {
    let own: [Poster]
    let below: [Poster]
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.displayScale) private var scale
    @Environment(\.isOffline) private var isOffline
    @Environment(\.isUnderFilm) private var isUnderFilm

    private struct Next: Equatable {
        var ids: [String]
        var cut: Cut
        var waits: Bool
    }

    func body(content: Content) -> some View {
        let columns = Int(measures.page / (Double(measures.poster.width) + theme.gap)) + 1
        let next = own.dropFirst(columns).prefix(6) + below.prefix(columns), cut = Artwork.cut(measures.poster, .poster, scale: scale, theme)
        content.task(id: Next(ids: next.map(\.id), cut: cut, waits: isOffline || isUnderFilm)) {
            guard !isOffline, !isUnderFilm, !DearData.shared.isOn else { return }
            // Not for a row that only flies past.
            do { try await Task.sleep(for: .milliseconds(250)) } catch { return }
            await Pictures.shared.ahead(next.compactMap { TitlePictures.shared.search(for: .init(TitleRef($0), .poster)).address }, cut)
        }
    }
}
