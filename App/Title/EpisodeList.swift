import SwiftUI

/// The episodes of one season, and a menu with the others. A series can have a thousand, so only what is in view is made.
struct EpisodeList: View {
    let title: TitleRef
    let details: Title.Details
    /// The one that Play starts. The list opens at its season.
    let next: String?
    let isWide: Bool
    let play: (Episode) -> Void
    let choose: (Episode) -> Void
    let tell: (CoreCommand) -> Void
    /// `nil` for an episode that isn't out yet.
    let download: (Episode) -> TitleDownload?
    let seasonDownload: (Season) -> SeasonDownloadButton

    private struct Pick: Equatable { var season: Int? }

    /// `nil` until the viewer picks one.
    @State private var picked: Pick?
    /// The part of a long season that they picked, by its season.
    @State private var pickedPart: [Int?: Int] = [:]
    /// The seasons whose earlier episodes they asked for.
    @State private var opened: Set<Int?> = []
    /// The last one picked comes after the one before it, and not before it.
    @State private var goesOn = true
    @AppStorage(PlaybackSettings.Key.hidesSpoilers) private var hidesSpoilers = false
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let seasons = Season.all(of: details.videos)
        if let season = shown(of: seasons) {
            let parts = season.parts, part = parts.map { self.part(of: season, $0) }
            // What can be done for the whole season still means all of it.
            let episodes = part.map { Array(season.episodes[$0.places]) } ?? season.episodes
            VStack(alignment: .leading, spacing: isWide ? 16 : 15) {
                head(season, seasons)
                if let parts, let part { PartStrip(parts: parts, part: part) { pickedPart[season.number] = $0.id } }
                // One on the other while they change. The page goes to its new height at once, and only the lists move.
                ZStack(alignment: .topLeading) {
                    Group { if isWide { cards(episodes, season, part) } else { rows(episodes, season) } }
                        // Another season starts at its first episode again.
                        .id(season.id)
                        .transition(SeasonChange.transition(goesOn: goesOn, reduced: reducesMotion))
                }
                .animation(.easeOut(duration: 0.24), value: season.id)
            }
        } else {
            Text("No episodes yet").lettering(16).foregroundStyle(theme.muted).padding(.horizontal, measures.margin)
        }
    }

    private func shown(of seasons: [Season]) -> Season? {
        if let picked, let season = seasons.first(where: { $0.number == picked.season }) { return season }
        return seasons.first { $0.episodes.contains { $0.id == next } } ?? seasons.first
    }

    /// Without an animation, which would lay out the page below for every frame. The lists bring their own.
    private func pick(_ number: Int?, from season: Season, _ seasons: [Season]) {
        goesOn = SeasonChange.goesOn(from: season.number, to: number, in: seasons)
        picked = Pick(season: number)
    }

    private func head(_ season: Season, _ seasons: [Season]) -> some View {
        let isLarge = textSize.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(spacing: 16))
        return layout {
            SeasonMenu(season: season, seasons: seasons, size: isWide ? 22 : 20) { pick($0, from: season, seasons) }
            if !isWide, !isLarge { Spacer(minLength: 0) }
            Text([season.count, season.range].compactMap { $0 }.joined(separator: ", ")).lettering(isWide ? 15 : 14).foregroundStyle(theme.muted)
                .rolls(season.id)
            seasonDownload(season)
        }
        .padding(.horizontal, measures.margin)
    }

    private func part(of season: Season, _ parts: [EpisodePart]) -> EpisodePart {
        if let picked = pickedPart[season.number], let part = parts.first(where: { $0.id == picked }) { return part }
        let place = season.episodes.firstIndex { $0.id == next } ?? 0
        return parts.first { $0.places.contains(place) } ?? parts[0]
    }

    private func rows(_ episodes: [Episode], _ season: Season) -> some View {
        let hidden = opened.contains(season.number) ? 0 : EpisodePart.hidden(before: episodes.firstIndex { $0.id == next })
        return LazyVStack(alignment: .leading, spacing: 15) {
            if hidden > 0 {
                Button { opened.insert(season.number) } label: { Caption(tr("Show \(count: hidden) earlier episodes"), .up, size: 18) }
                    .buttonStyle(.theme(.quiet, height: 44, fills: true))
            }
            ForEach(episodes.dropFirst(hidden)) { episode in button(episode, season) { EpisodeRow(episode: episode.covered(hidesSpoilers), title: title, details: details, tells: true) } }
        }
        .padding(.horizontal, measures.margin)
    }

    private func cards(_ episodes: [Episode], _ season: Season, _ part: EpisodePart?) -> some View {
        // Then every card keeps the room, or the page would move each time one that has a story comes into view.
        let tells = episodes.contains { $0.covered(hidesSpoilers).story != nil }
        return ScrollViewReader { strip in
            Strip {
                ForEach(episodes) { episode in button(episode, season) { EpisodeCard(episode: episode.covered(hidesSpoilers), title: title, details: details, tells: tells) } }
            }
            .onAppear { if let next, episodes.first?.id != next { strip.scrollTo(next, anchor: .leading) } }
        }
        // And so does another part of it.
        .id(part?.id)
    }

    private func button(_ episode: Episode, _ season: Season, @ViewBuilder label: () -> some View) -> some View {
        Button { play(episode) } label: { label() }
            .buttonStyle(.press)
            .accessibilityHint("Plays it")
            // Without these, VoiceOver and Switch Control only get to them by holding the episode.
            .accessibilityAction(named: tr("Choose a source")) { choose(episode) }
            .accessibilityAction(named: episode.watched ? tr("Mark not watched") : tr("Mark watched")) {
                tell(.setWatched(watched: !episode.watched, video: episode.id, season: nil))
            }
            #if os(iOS)
            .contentShape(.contextMenuPreview, RoundedRectangle(cornerRadius: theme.smallCorner))
            #endif
            .contextMenu {
                MenuButton(tr("Play"), .film) { play(episode) }
                MenuButton(tr("Choose a source"), .list) { choose(episode) }
                MenuButton(episode.watched ? tr("Mark not watched") : tr("Mark watched"), episode.watched ? .eyeoff : .eye) {
                    tell(.setWatched(watched: !episode.watched, video: episode.id, season: nil))
                }
                if !episode.upcoming, season.episodes.first?.id != episode.id || (season.number ?? 0) > 1 {
                    MenuButton(tr("Mark watched up to here"), .check) { tell(.watchedUpTo(video: episode.id)) }
                }
                if let download = download(episode) { TitleDownloadReader(source: download) { MenuButton($0.name, $0.icon, act: $0.act) } }
                if let number = season.number {
                    MenuButton(season.isWatched ? tr("Mark the season not watched") : tr("Mark the season watched"), .check) {
                        tell(.setWatched(watched: !season.isWatched, video: nil, season: number))
                    }
                }
            }
    }
}

/// The parts of a long season beside each other.
struct PartStrip: View {
    let parts: [EpisodePart]
    let part: EpisodePart
    let pick: (EpisodePart) -> Void
    @Environment(\.measures) private var measures

    var body: some View {
        ScrollViewReader { strip in
            ScrollView(.horizontal) {
                HStack(spacing: 8) { ForEach(parts) { one in Chip(text: one.name, isOn: one == part) { pick(one) }.accessibilityLabel(tr("Episodes \(one.name)")).id(one.id) } }
            }
            .scrollIndicators(.hidden)
            .contentMargins(.horizontal, measures.margin, for: .scrollContent)
            .scrollClipDisabled()
            .showsArrows(32)
            .onAppear { strip.scrollTo(part.id, anchor: .center) }
        }
    }
}

/// A season makes way for another: a later one comes in from the right, and an earlier one from the left.
enum SeasonChange {
    /// By their places, because the specials stand last.
    static func goesOn(from old: Int?, to new: Int?, in seasons: [Season]) -> Bool {
        func place(_ number: Int?) -> Int { seasons.firstIndex { $0.number == number } ?? 0 }
        return place(new) >= place(old)
    }

    static func transition(goesOn: Bool, reduced: Bool) -> AnyTransition {
        let comes = reduced ? AnyTransition.opacity.animation(.easeOut(duration: 0.18)) : .offset(x: goesOn ? 28 : -28).combined(with: .opacity).animation(.easeOut(duration: 0.24))
        return .asymmetric(insertion: comes, removal: .opacity.animation(.easeOut(duration: 0.1)))
    }
}

/// The name of a season, which opens a menu with the others.
struct SeasonMenu: View {
    let season: Season
    let seasons: [Season]
    let size: Double
    let pick: (Int?) -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        if seasons.count > 1 {
            Menu {
                Picker("Season", selection: Binding { season.number } set: { pick($0) }) {
                    ForEach(seasons) { Text($0.fullName).tag($0.number) }
                }
                .pickerStyle(.inline)
            } label: {
                HStack(spacing: 7) {
                    Text(season.name).lettering(size, .bold)
                        .contentTransition(.opacity).animation(.easeOut(duration: 0.24), value: season.id)
                    IconView(.down, size: 19)
                }
                .foregroundStyle(theme.text)
                .frame(minHeight: 44)
                .contentShape(Rectangle())
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.press)
            .accessibilityLabel(season.name)
            .accessibilityHint("Shows another season")
            .accessibilityAddTraits(.isHeader)
        } else {
            Text(season.name).lettering(size, .bold).frame(minHeight: 44).accessibilityAddTraits(.isHeader)
        }
    }
}

/// A still from an episode, with how far the viewer is in it.
private struct EpisodeStill: View {
    let episode: Episode
    let title: TitleRef
    let details: Title.Details
    let size: CGSize
    let shape: Artwork.Shape
    let margin: Double

    var body: some View {
        EpisodePicture(wanted: WantedStill(episode, genres: details.genres), title: details.pictured(title), size: size, shape: shape, number: episode.episode.map(String.init))
            .overlay(alignment: .bottom) {
                if let part = TitleWords.progress(of: episode, in: details) {
                    MovingLine(id: "episode/\(title.id)/\(episode.id)", part: part) { ProgressLine(part: $0, margin: margin) }
                }
            }
    }
}

struct EpisodeRow: View {
    let episode: Episode
    let title: TitleRef
    let details: Title.Details
    /// It is the one on screen.
    var isPlaying = false
    /// With what happens in it, as far as that is known.
    var tells = false
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let isLarge = textSize.isAccessibilitySize, isNarrow = measures.kind == .phone || isLarge
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(spacing: 13))
        VStack(alignment: .leading, spacing: 8) {
            layout {
                EpisodeStill(episode: episode, title: title, details: details, size: CGSize(width: 132, height: 75), shape: .smallStill, margin: 7)
                HStack(spacing: 0) {
                    VStack(alignment: .leading, spacing: 5) {
                        EpisodeText(episode: episode, details: details, isPlaying: isPlaying, spacing: 3, lines: isLarge ? 5 : 3)
                        if tells, !isNarrow, let story = episode.story { EpisodeStory(text: story, lines: 2) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    // Without one it takes no room.
                    DoneCheck(isDone: episode.watched) { IconView(.check, size: 22).foregroundStyle(theme.ink).padding(.leading, 13) }
                }
            }
            .frame(maxWidth: .infinity, minHeight: 75, alignment: .leading)
            // Beside the still there is no room for it.
            if tells, isNarrow, let story = episode.story { EpisodeStory(text: story, lines: isLarge ? 6 : 3) }
        }
    }
}

struct EpisodeCard: View {
    let episode: Episode
    let title: TitleRef
    let details: Title.Details
    var isPlaying = false
    /// Keeps room for what happens in it, and says it as far as that is known.
    var tells = false
    var size = CGSize(width: 252, height: 142)

    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            EpisodeStill(episode: episode, title: title, details: details, size: size, shape: .still, margin: 10)
                .overlay(alignment: .topTrailing) {
                    DoneCheck(isDone: episode.watched) {
                        IconView(.check, size: 17).foregroundStyle(.white)
                            .frame(minWidth: 28, minHeight: 28)
                            .background(theme.veil(0.7), in: .circle)
                            .padding(8)
                    }
                }
            VStack(alignment: .leading, spacing: 5) {
                EpisodeText(episode: episode, details: details, isPlaying: isPlaying, spacing: 2, lines: 2)
                if tells { EpisodeStory(text: episode.story ?? "", lines: 3, keepsRoom: true) }
            }
            .frame(width: size.width, alignment: .leading)
        }
    }
}

private struct EpisodeText: View {
    let episode: Episode
    let details: Title.Details
    let isPlaying: Bool
    let spacing: Double
    let lines: Int
    @Environment(\.theme) private var theme

    private func notes(isSpoken: Bool) -> String {
        [episode.overall.map { tr("\($0) overall") }, isPlaying ? tr("Playing now") : TitleWords.note(on: episode, in: details, isSpoken: isSpoken)]
            .compactMap { $0 }.joined(separator: ", ")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: spacing) {
            Text(TitleWords.name(of: episode)).lettering(16, .semibold).foregroundStyle(theme.text).lineLimit(lines)
            let notes = self.notes(isSpoken: false)
            if !notes.isEmpty { Text(notes).lettering(14).foregroundStyle(theme.muted).accessibilityLabel(self.notes(isSpoken: true)) }
        }
        .multilineTextAlignment(.leading)
    }
}

/// What happens in an episode, in a few lines.
private struct EpisodeStory: View {
    let text: String
    let lines: Int
    var keepsRoom = false
    @Environment(\.theme) private var theme

    var body: some View {
        Text(text).lettering(14).foregroundStyle(theme.muted)
            .lineLimit(lines, reservesSpace: keepsRoom)
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// In the place of the episodes until they are here.
struct EpisodeBlanks: View {
    let isWide: Bool
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        VStack(alignment: .leading, spacing: isWide ? 16 : 15) {
            TitleBlank(width: 120, height: 24).padding(.vertical, 10)
            if isWide {
                HStack(spacing: theme.gap) { ForEach(0..<3, id: \.self) { card.breathes($0) } }
            } else {
                ForEach(0..<4, id: \.self) { row.breathes($0) }
            }
        }
        .padding(.horizontal, measures.margin)
    }

    private var card: some View {
        RoundedRectangle(cornerRadius: theme.stillCorner).fill(theme.surface).frame(maxWidth: 252).frame(height: 142).accessibilityHidden(true)
            .padding(.bottom, 10 + 40)
            .overlay(alignment: .bottomLeading) {
                VStack(alignment: .leading, spacing: 8) {
                    TitleBlank(width: 150, height: 15)
                    TitleBlank(width: 70, height: 13)
                }
            }
    }

    private var row: some View {
        HStack(spacing: 13) {
            RoundedRectangle(cornerRadius: theme.smallCorner).fill(theme.surface).frame(width: 132, height: 75).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 8) {
                TitleBlank(width: 150, height: 15)
                TitleBlank(width: 70, height: 13)
            }
            Spacer(minLength: 0)
        }
    }
}
