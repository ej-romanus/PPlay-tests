import SwiftUI

/// One source: how good it is, what it is, and where it comes from and plays.
struct SourceRow: View {
    let choice: SourceChoice
    /// "Best quality", "Used before".
    let marks: [String]
    let isWide: Bool
    /// It was tried just now and never showed a picture.
    var didNotOpen = false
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
                    if let spoken = choice.spoken { Text(spoken) }
                    ForEach(faults, id: \.self) { Text($0) }
                    if !isWide || isLarge, !place.isEmpty { Text(Self.sentence(place.joined(separator: ", "))) }
                }
                .lettering(14).foregroundStyle(theme.muted)
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            if isWide, !isLarge, !place.isEmpty {
                VStack(alignment: .trailing, spacing: 1) { ForEach(place, id: \.self) { Text(Self.sentence($0)) } }
                    .lettering(14).foregroundStyle(theme.muted).multilineTextAlignment(.trailing)
            }
        }
        .foregroundStyle(isPlayable ? theme.text : theme.muted)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, minHeight: 74, alignment: .leading)
    }

    private var isPlayable: Bool { choice.source.kind != .unsupported }

    private var quality: some View {
        let isKnown = choice.facts.quality != .unknown, name = isKnown ? choice.facts.qualityName : "–"
        // Beside the badges it has a fixed width. Above them it grows as they do.
        return Text(name).textCase(nil)
            .titleLettering((name.count > 2 ? 20 : 30) * (textSize.isAccessibilitySize ? growth : 1)).lineLimit(1).minimumScaleFactor(0.6)
            .foregroundStyle(isKnown && isPlayable ? theme.text : theme.muted)
            .accessibilityLabel(isKnown ? name : tr("Size of the picture not known"))
    }

    /// Why it isn't what one would take.
    private var faults: [String] {
        let facts = choice.facts
        var faults: [String] = []
        if didNotOpen { faults.append(tr("Didn’t open")) }
        if facts.isNotReady { faults.append(tr("Not ready to play yet")) }
        if choice.isStray { faults.append(choice.strayYear.map { tr("Another film, from \(String($0))") } ?? tr("From another series")) }
        if facts.isNoFilm, !facts.isImage { faults.append(tr("Not a video")) }
        if facts.isHalf { faults.append(tr("Only a part of the film")) }
        return faults
    }

    /// "14.2 GB from Home Cloud", or from "Home Cloud and 2 others" that have the same file.
    private var origin: String {
        let names = choice.addons.filter { !$0.isEmpty }
        let from = names.isEmpty ? nil : names.count > 2 ? tr("\(names[0]) and \(count: names.count - 1) others") : Words.list(names)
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

    /// Only what is out of the ordinary. Nearly all of them play in Apple's player.
    private var place: [String] {
        switch choice.source.kind {
        case .page: [tr("Opens in the browser")]
        case .unsupported: [tr("PPlay can’t play this kind")]
        case .link, .torrent: (choice.facts.usesApplePlayer ? [] : [tr("Plays in mpv")]) + (choice.facts.isHeavy ? [tr("uses more battery")] : [])
        }
    }

    private static func sentence(_ words: String) -> String { words.prefix(1).uppercased() + words.dropFirst() }
}
