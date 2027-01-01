import SwiftUI

/// The series' episodes over the film, to go to another one.
struct EpisodesPanel: View {
    let title: TitleRef
    let details: Title.Details
    /// The one that plays.
    let current: String?
    let layout: PlayerLayout
    /// The viewer writes in the field, so keys are letters.
    @Binding var isWriting: Bool
    let play: (Episode) -> Void
    let playNext: (Episode) -> Void
    let close: () -> Void

    private struct Pick: Equatable { var season: Int? }

    /// `nil` until the viewer picks one.
    @State private var picked: Pick?
    @State private var wanted = ""
    @AppStorage(PlaybackSettings.Key.hidesSpoilers) private var hidesSpoilers = false
    @Environment(\.theme) private var theme

    /// A short list is quicker to look through.
    private var hasField: Bool { details.videos.count > 20 }

    var body: some View {
        let seasons = Season.all(of: details.videos)
        let found = Self.found(wanted, in: details.videos, hidesSpoilers: hidesSpoilers)
        // Anything that makes the panel over while the viewer writes takes the field away from them, so it stays outside.
        PanelShell(name: tr("Episodes"), layout: layout, isWhole: true, hasHead: false, lowers: hasField ? 11 : 0, close: close) {
            if hasField { field.besideClose() }
            lists(seasons, found)
        }
    }

    @ViewBuilder private func lists(_ seasons: [Season], _ found: [Episode]?) -> some View {
        if let found {
            if found.isEmpty {
                Text("No episode like that").lettering(16).foregroundStyle(theme.muted).frame(maxWidth: .infinity, minHeight: 80, alignment: .leading)
            } else {
                rows(Season(number: nil, episodes: found)).id(wanted)
            }
        } else if let season = shown(of: seasons) {
            let menu = SeasonMenu(season: season, seasons: seasons, size: 20) { picked = Pick(season: $0) }
            // Below a field it is a line of its own.
            if hasField { menu } else { menu.asPanelTop() }
            ScrollViewReader { list in
                rows(season)
                    .task {
                        // The list only finds a plain id, not an optional one, and only once it is laid out.
                        guard let current else { return }
                        await Task.yield()
                        list.scrollTo(current, anchor: .center)
                    }
            }
            // Another season starts at its first episode again.
            .id(season.id)
        }
    }

    private var field: some View { PanelField(text: $wanted, prompt: tr("Name or number"), label: tr("Search episodes"), isWriting: $isWriting) }

    /// By name, or by number as in "12", "S2 E5" and "2x05". Anime also by its number in the whole series. `nil` while nothing is looked for. A hidden name isn't given away.
    static func found(_ words: String, in episodes: [Episode], hidesSpoilers: Bool = false) -> [Episode]? {
        let words = words.trimmingCharacters(in: .whitespaces)
        guard !words.isEmpty else { return nil }
        if let both = words.wholeMatch(of: #/(?i)s?\s*(\d+)\s*[ex]\s*(\d+)/#), let season = Int(both.1), let number = Int(both.2) {
            return episodes.filter { $0.season == season && $0.episode == number }
        }
        if let number = Int(words) {
            let same = episodes.filter { $0.episode == number || $0.overall == number }
            if !same.isEmpty { return same }
        }
        return Array(episodes.lazy.filter { $0.covered(hidesSpoilers).title.localizedStandardContains(words) }.prefix(60))
    }

    private func shown(of seasons: [Season]) -> Season? {
        if let picked, let season = seasons.first(where: { $0.number == picked.season }) { return season }
        return seasons.first { $0.episodes.contains { $0.id == current } } ?? seasons.first
    }

    /// Only the one that plays says what happens in it, or a card would have room for three of them.
    private func rows(_ season: Season) -> some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 14) {
                ForEach(season.episodes) { episode in
                    let isPlaying = episode.id == current
                    button(episode) { EpisodeRow(episode: episode.covered(hidesSpoilers), title: title, details: details, isPlaying: isPlaying, tells: isPlaying) }
                }
            }
            .besideScrollBar()
        }
        .barAtTheEdge()
        .scrollBounceBehavior(.basedOnSize)
        // It is as narrow as on a phone, whatever is around it.
        .environment(\.measures, Measures(window: CGSize(width: 390, height: 844)))
        .frame(maxHeight: Double(season.episodes.count) * 89 + (season.episodes.contains { $0.id == current && $0.story != nil } ? 50 : -14))
    }

    private func button(_ episode: Episode, @ViewBuilder label: () -> some View) -> some View {
        Button { if episode.id == current { close() } else { play(episode) } } label: { label() }
            .buttonStyle(.press)
            .disabled(episode.upcoming)
            .contextMenu {
                if !episode.upcoming, episode.id != current { Button("Play after this one", systemImage: "text.line.first.and.arrowtriangle.forward") { playNext(episode) } }
            }
            .accessibilityHint(episode.id == current ? "" : tr("Plays it"))
            .accessibilityAddTraits(episode.id == current ? .isSelected : [])
    }
}
