import SwiftUI

/// One source: how good it is, what it is, and where it comes from and plays.
struct SourceRow: View {
    let choice: SourceChoice
    /// "Best quality", "Used before".
    let marks: [String]
    let isWide: Bool
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize
    @ScaledMetric(relativeTo: .title3) private var growth = 1.0

    var body: some View {
        let isLarge = textSize.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 14))
        layout {
            quality.frame(width: isLarge ? nil : 82, alignment: .leading)
            VStack(alignment: .leading, spacing: 3) {
                if !marks.isEmpty { Text(marks.joined(separator: ", ")).lettering(13, .bold).foregroundStyle(theme.ink) }
                Wrap {
                    ForEach(Array(choice.facts.badges.enumerated()), id: \.offset) { _, badge in FormatBadgeView(badge) }
                }
                .padding(.vertical, 1)
                Group {
                    Text(origin)
                    if let shared { Text(shared) }
                    if choice.facts.isNotReady { Text("Not ready to play yet") }
                    if choice.isStray { Text("From another series") }
                    if !isWide || isLarge { Text(place.joined(separator: ", ")) }
                }
                .lettering(14).foregroundStyle(theme.muted)
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            if isWide, !isLarge {
                VStack(alignment: .trailing, spacing: 1) { ForEach(places, id: \.self) { Text($0) } }
                    .lettering(14).foregroundStyle(theme.muted).multilineTextAlignment(.trailing)
            }
        }
        .foregroundStyle(isPlayable ? theme.text : theme.muted)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, minHeight: isWide ? 74 : 86, alignment: .leading)
    }

    private var isPlayable: Bool { choice.source.kind != .unsupported }

    private var quality: some View {
        // Beside the badges it has a fixed width. Above them it grows as they do.
        Text(choice.facts.qualityName).textCase(nil)
            .titleLettering((choice.facts.qualityName.count > 2 ? 20 : 30) * (textSize.isAccessibilitySize ? growth : 1)).lineLimit(1).minimumScaleFactor(0.6)
    }

    /// "14.2 GB from Home Cloud"
    private var origin: String {
        let from = choice.addon.isEmpty ? nil : choice.addon
        return switch (choice.sizeName, from) {
        case (let size?, let from?): tr("\(size) from \(from)")
        case (let size?, nil): size
        case (nil, let from?): tr("From \(from)")
        case (nil, nil): tr("Size not known")
        }
    }

    private var shared: String? {
        guard choice.facts.isTorrent, let people = choice.facts.seeders else { return nil }
        return people == 0 ? tr("Nobody shares it now") : tr("\(count: people) people share it")
    }

    private var place: [String] {
        switch choice.source.kind {
        case .page: [tr("Opens in the browser")]
        case .unsupported: [tr("PPlay can’t play this kind")]
        case .link, .torrent:
            [choice.facts.usesApplePlayer ? tr("Plays in Apple’s player") : tr("Plays in mpv")] + (choice.facts.isHeavy ? [tr("uses more battery")] : [])
        }
    }

    /// The same as lines of their own.
    private var places: [String] { place.map { $0.prefix(1).uppercased() + $0.dropFirst() } }
}
