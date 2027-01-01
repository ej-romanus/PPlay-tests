import SwiftUI

/// Which episodes of a season can be downloaded together.
struct SeasonOffer: Identifiable, Equatable {
    var name: String
    var episodes: [Episode]

    var id: String { name }

    private static let few = 3

    /// - Parameters:
    ///   - next: the one that Play starts.
    ///   - isHere: it is on the device or on its way there.
    static func all(of season: Season, next: String?, isHere: (Episode) -> Bool) -> [SeasonOffer] {
        let missing = season.episodes.filter { !$0.upcoming && !isHere($0) }, new = missing.filter { !$0.watched }
        guard !missing.isEmpty else { return [] }
        // From where the viewer is. In a season they aren't at, from its beginning.
        let place = season.episodes.firstIndex { $0.id == next } ?? 0, ahead = Set(season.episodes[place...].map(\.id))
        let coming = new.filter { ahead.contains($0.id) }
        var offers: [SeasonOffer] = []
        if coming.count > few { offers.append(SeasonOffer(name: tr("The next \(few)"), episodes: Array(coming.prefix(few)))) }
        if !new.isEmpty, new.count < missing.count {
            offers.append(SeasonOffer(name: tr("The \(count: new.count) you haven’t watched"), episodes: new))
        }
        let isWhole = missing.count == season.episodes.count
        offers.append(SeasonOffer(name: isWhole && missing.count > 1 ? tr("All \(count: missing.count) episodes") : tr("\(count: missing.count) episodes"), episodes: missing))
        return offers
    }
}

/// Beside a season's name: asks which of its episodes to download, and says how many still need a source.
struct SeasonDownloadButton: View {
    let season: Season
    let next: String?
    /// The id of the series.
    let title: String
    let getter: DownloadGetter
    let download: ([Episode]) -> Void
    /// How far the icon's room for a finger goes out into the margin, so that the icon itself ends there.
    var outset = 0.0
    @State private var offers: [SeasonOffer] = []
    @State private var isAsking = false
    @Environment(\.theme) private var theme
    @Environment(\.isOffline) private var isOffline

    var body: some View {
        let left = getter.left(of: title)
        if left > 0 {
            Button { getter.stop(title) } label: {
                HStack(spacing: 7) {
                    Text(DownloadWords.finding(left, isOffline: isOffline)).lettering(14, .semibold).monospacedDigit()
                    IconView(.close, size: 15)
                }
                .foregroundStyle(theme.muted)
                .frame(minHeight: 44)
            }
            .buttonStyle(.press)
            .accessibilityHint("Stops looking")
        } else if season.episodes.contains(where: { !$0.upcoming }) {
            IconButton(tr("Download episodes"), .drop, size: 22, action: ask)
                .foregroundStyle(theme.text)
                .padding(.trailing, -outset)
                .confirmationDialog(offers.isEmpty ? tr("All of them are here") : tr("Download \(season.name)"), isPresented: $isAsking, titleVisibility: .visible) {
                    ForEach(offers) { offer in Button(offer.name) { download(offer.episodes) } }
                    Button(offers.isEmpty ? tr("OK") : tr("Cancel"), role: .cancel) {}
                } message: {
                    Text(offers.isEmpty ? tr("Every episode that is out is on this device or on its way.")
                        : tr("They come in one after the other, also when you leave this page."))
                }
        }
    }

    /// The store changes every second while something comes in, so it is only looked at now.
    private func ask() {
        offers = SeasonOffer.all(of: season, next: next) { Downloads.shared.find(title: title, video: $0.id) != nil }
        isAsking = true
    }
}
