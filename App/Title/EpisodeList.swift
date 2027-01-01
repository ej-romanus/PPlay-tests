import SwiftUI

/// The episodes of one season, and a menu with the others. A series can have a thousand, so only what is in view is made.
struct EpisodeList: View {
    let title: TitleRef
    let details: Title.Details
    /// The list opens at this one: what Play starts, or what the viewer waits for.
    let next: String?
    let isWide: Bool
    let play: (Episode) -> Void
    let choose: (Episode) -> Void
    let tell: (CoreCommand) -> Void
    /// `nil` for an episode that isn't out yet.
    let download: (Episode) -> TitleDownload?
    let seasonDownload: (Season) -> SeasonDownloadButton
    /// `nil` unless the tool for the training is on.
    var pictures: (Episode) -> HDRPicturesButton? = { _ in nil }

    private struct Pick: Equatable { var season: Int? }

    /// `nil` until the viewer picks one.
    @State private var picked: Pick?
    /// The part of a long season that they picked, by its season.
    @State private var pickedPart: [Int?: Int] = [:]
    /// The seasons whose earlier episodes they asked for.
    @State private var opened: Set<Int?> = []
    /// The last one picked comes after the one before it, and not before it.
    @State private var goesOn = true
    /// What was next when a film came up over the page.
    @State private var before: String?
    /// Where the row goes once that film is gone.
    @State private var goal: String?
    /// What the viewer looks for. `nil` without the field.
    @State private var wanted: String?
    @FocusState private var isWriting: Bool
    /// Asked once, so that the line doesn't vanish under the finger that just used the menu.
    @State private var explainsMenu = !UserDefaults.standard.bool(forKey: Self.knowsMenu)
    @AppStorage(PlaybackSettings.Key.hidesSpoilers) private var hidesSpoilers = false
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var textSize
    @Environment(\.measures) private var measures
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Environment(\.isUnderFilm) private var isUnderFilm
    @Environment(\.pageMover) private var page
    @Assisted private var isAssisted

    private static let knowsMenu = "KnowsEpisodeMenu"
    /// With more than so many, one who knows the number doesn't want to look through them.
    private static let many = 60

    private struct Now: Equatable {
        var next: String?
        var isUnderFilm: Bool
    }

    var body: some View {
        let seasons = Season.all(of: details.videos)
        if let season = shown(of: seasons) {
            VStack(alignment: .leading, spacing: isWide ? 16 : 15) {
                if wanted == nil { head(season, seasons) } else { field }
                if let found = wanted.flatMap({ EpisodesPanel.found($0, in: details.videos, hidesSpoilers: hidesSpoilers) }) {
                    results(Array(found.prefix(Self.many)))
                } else {
                    list(season)
                    // Whoever hears the page gets the same from each episode's actions.
                    if explainsMenu, !isAssisted { Remark(Self.hint) }
                }
            }
            .task(id: Now(next: next, isUnderFilm: isUnderFilm)) { await follow() }
        } else {
            Text("No episodes yet").lettering(16).foregroundStyle(theme.muted).padding(.horizontal, measures.margin)
        }
    }

    #if os(macOS)
    private static let hint = tr("Right-click an episode to choose its source, download it or mark it.")
    #else
    private static let hint = tr("Touch and hold an episode to choose its source, download it or mark it.")
    #endif

    @ViewBuilder private func list(_ season: Season) -> some View {
        let parts = season.parts, part = parts.map { self.part(of: season, $0) }
        // What can be done for the whole season still means all of it.
        let episodes = part.map { Array(season.episodes[$0.places]) } ?? season.episodes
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

    /// Whoever comes back from a film finds the list where they are now. What is marked by hand on an open page moves nothing.
    private func follow() async {
        if isUnderFilm { return before = before ?? next }
        guard let before else { return }
        if let next, next != before {
            let season = details.videos.first { $0.id == next }?.season
            if picked != Pick(season: season) { picked = nil }
            pickedPart.removeValue(forKey: season)
            goal = next
        }
        // The last word about the film can come when it is already gone.
        try? await Task.sleep(for: .seconds(1.5))
        if !Task.isCancelled { (self.before, goal) = (nil, nil) }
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
        var download = seasonDownload(season)
        if !isWide, !isLarge { download.outset = 11 }
        let samples = season.episodes.prefix(3).compactMap { pictures($0) }
        return layout {
            SeasonMenu(season: season, seasons: seasons, size: measures.rowHead, pick: { pick($0, from: season, seasons) }, mark: mark,
                       savePictures: samples.isEmpty ? nil : { for sample in samples { sample.save() } })
            if !isWide, !isLarge { Spacer(minLength: 0) }
            // The menu has the range too, so that goes first where there is little room.
            ViewThatFits(in: .horizontal) {
                if let range = season.range { count("\(season.count), \(range)", season) }
                count(season.count, season)
            }
            HStack(spacing: 4) {
                if details.videos.count > Self.many { IconButton(tr("Search episodes"), .search, size: 22) { wanted = "" }.foregroundStyle(theme.text) }
                download
            }
        }
        .padding(.horizontal, measures.margin)
    }

    private func count(_ words: String, _ season: Season) -> some View {
        Text(words).lettering(isWide ? 15 : 14).foregroundStyle(theme.muted).rolls(season.id)
    }

    private func mark(_ season: Season) {
        if let number = season.number { tell(.setWatched(watched: !season.isWatched, video: nil, season: number)) }
    }

    // MARK: Looking for one

    /// In the place of the season's name, and as high.
    private var field: some View {
        HStack(spacing: 8) {
            // What the field says while it goes away doesn't bring it back.
            SearchField(text: Binding { wanted ?? "" } set: { if wanted != nil { wanted = $0 } }, isFocused: $isWriting, prompt: tr("Name or number"), label: tr("Search episodes")) {
                if (wanted ?? "").allSatisfy(\.isWhitespace) { wanted = nil } else { isWriting = false }
            }
            .padding(.vertical, -4)
            .onKeyPress(.escape) {
                wanted = nil
                return .handled
            }
            WordButton(tr("Cancel")) { wanted = nil }.keyboardShortcut(.cancelAction)
        }
        .frame(maxWidth: 560, alignment: .leading)
        .padding(.horizontal, measures.margin)
        .id("episode search")
        .takesKeys(true)
        .task {
            isWriting = true
            #if os(iOS)
            // The keyboard brings the field into view, but not what is found below it.
            try? await Task.sleep(for: .milliseconds(350))
            if !Task.isCancelled, let page { withAnimation(Motion.page(reduced: reducesMotion)) { page.scrollTo("episode search", anchor: UnitPoint(x: 0.5, y: 0.16)) } }
            #endif
        }
    }

    @ViewBuilder private func results(_ found: [Episode]) -> some View {
        if found.isEmpty {
            Text("No episode like that").lettering(16).foregroundStyle(theme.muted)
                .frame(maxWidth: .infinity, minHeight: isWide ? EpisodeCard.still(in: measures).height : 80, alignment: .topLeading)
                .padding(.horizontal, measures.margin)
        } else if isWide {
            let tells = tells(found)
            Strip { ForEach(found) { card($0, isFirst: false, tells: tells, isFound: true) } }.id(wanted)
        } else {
            LazyVStack(alignment: .leading, spacing: rowGap) { ForEach(found) { row($0, isFirst: false, isFound: true) } }.padding(.horizontal, measures.margin)
        }
    }

    // MARK: The episodes

    private func part(of season: Season, _ parts: [EpisodePart]) -> EpisodePart {
        if let picked = pickedPart[season.number], let part = parts.first(where: { $0.id == picked }) { return part }
        let place = season.episodes.firstIndex { $0.id == next } ?? 0
        return parts.first { $0.places.contains(place) } ?? parts[0]
    }

    private func rows(_ episodes: [Episode], _ season: Season) -> some View {
        let hidden = opened.contains(season.number) ? 0 : EpisodePart.hidden(before: episodes.firstIndex { $0.id == next })
        return LazyVStack(alignment: .leading, spacing: rowGap) {
            if hidden > 0 {
                Button { opened.insert(season.number) } label: { Caption(tr("Show \(count: hidden) earlier episodes"), .up, size: 18) }
                    .buttonStyle(.theme(.quiet, height: 44, fills: true))
            }
            ForEach(episodes.dropFirst(hidden)) { row($0, isFirst: begins($0, season)) }
        }
        .padding(.horizontal, measures.margin)
    }

    private func cards(_ episodes: [Episode], _ season: Season, _ part: EpisodePart?) -> some View {
        let tells = tells(episodes)
        return ScrollViewReader { strip in
            Strip { ForEach(episodes) { card($0, isFirst: begins($0, season), tells: tells) } }
                .onAppear { if let next, episodes.first?.id != next { strip.scrollTo(next, anchor: .leading) } }
                // Under a film that is going away, so nobody sees it jump.
                .onChange(of: goal) { if let goal, episodes.contains(where: { $0.id == goal }) { strip.scrollTo(goal, anchor: .leading) } }
        }
        // And so does another part of it.
        .id(part?.id)
    }

    /// Then every card keeps the room, or the page would move each time one that has a story comes into view.
    private func tells(_ episodes: [Episode]) -> Bool { episodes.contains { $0.covered(hidesSpoilers).story != nil } }

    /// Nothing comes before it.
    private func begins(_ episode: Episode, _ season: Season) -> Bool { season.episodes.first?.id == episode.id && (season.number ?? 0) <= 1 }

    private var still: CGSize { EpisodeRow.still(in: measures, isLarge: textSize.isAccessibilitySize) }
    private var rowGap: Double { still == EpisodeRow.small ? 15 : 20 }

    private func row(_ episode: Episode, isFirst: Bool, isFound: Bool = false) -> some View {
        button(episode, isFirst) {
            EpisodeRow(episode: episode.covered(hidesSpoilers), title: title, details: details, tells: true, size: still, saysDownload: true, saysNumber: isFound)
        }
    }

    private func card(_ episode: Episode, isFirst: Bool, tells: Bool, isFound: Bool = false) -> some View {
        button(episode, isFirst) {
            EpisodeCard(episode: episode.covered(hidesSpoilers), title: title, details: details, tells: tells, saysDownload: true, saysNumber: isFound)
        }
    }

    private func button(_ episode: Episode, _ isFirst: Bool, @ViewBuilder label: () -> some View) -> some View {
        // Now and then there is a copy before the day. The list of sources says calmly when there is none.
        Button { if episode.upcoming { choose(episode) } else { play(episode) } } label: { label() }
            .buttonStyle(.press)
            .accessibilityHint(episode.upcoming ? tr("Not out yet. Shows its sources") : tr("Plays it"))
            // Without these, VoiceOver and Switch Control only get to them by holding the episode.
            .accessibilityActions {
                Button("Choose a source") { choose(episode) }
                if !episode.upcoming { Button(episode.watched ? tr("Mark as not watched") : tr("Mark as watched")) { mark(episode) } }
            }
            #if os(iOS)
            .contentShape(.contextMenuPreview, RoundedRectangle(cornerRadius: theme.smallCorner))
            #endif
            .contextMenu {
                if !episode.upcoming { MenuButton(tr("Play"), .film) { learned { play(episode) } } }
                MenuButton(tr("Choose a source"), .list) { learned { choose(episode) } }
                if !episode.upcoming {
                    MenuButton(episode.watched ? tr("Mark as not watched") : tr("Mark as watched"), episode.watched ? .eyeoff : .eye) { learned { mark(episode) } }
                    if !isFirst { MenuButton(tr("Mark as watched up to here"), .check) { learned { tell(.watchedUpTo(video: episode.id)) } } }
                }
                if let download = download(episode) {
                    TitleDownloadReader(source: download) { action in MenuButton(action.name, action.icon) { learned(action.act) } }
                }
                if let pictures = pictures(episode) { pictures }
            }
    }

    private func mark(_ episode: Episode) { tell(.setWatched(watched: !episode.watched, video: episode.id, season: nil)) }

    /// Whoever used the menu once doesn't need to be told of it the next time.
    private func learned(_ act: () -> Void) {
        UserDefaults.standard.set(true, forKey: Self.knowsMenu)
        act()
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
                HStack(spacing: 6) { ForEach(parts) { one in Chip(text: one.name, isOn: one == part) { pick(one) }.accessibilityLabel(tr("Episodes \(one.name)")).id(one.id) } }
            }
            .scrollIndicators(.never)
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
    /// Marks all of a season as watched, or takes that back. With it, the menu also says how far one is in each.
    var mark: ((Season) -> Void)?
    /// Of the first three episodes, for the training.
    var savePictures: (() -> Void)?
    @Environment(\.theme) private var theme

    private var canMark: Bool { mark != nil && season.number != nil && season.episodes.contains { !$0.upcoming } }

    var body: some View {
        if seasons.count > 1 || canMark {
            Menu {
                if seasons.count > 1 {
                    Picker("Season", selection: Binding { season.number } set: { pick($0) }) {
                        ForEach(seasons) { Text(name(of: $0)).tag($0.number) }
                    }
                    .pickerStyle(.inline)
                }
                if canMark, let mark {
                    if seasons.count > 1 { Divider() }
                    MenuButton(season.isWatched ? tr("Mark season as not watched") : tr("Mark season as watched"), season.isWatched ? .eyeoff : .eye) { mark(season) }
                }
                if let savePictures { MenuButton("Save pictures of 3 episodes", .picture, act: savePictures) }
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
            .accessibilityHint(seasons.count > 1 ? tr("Shows another season") : tr("Marks the season"))
            .accessibilityAddTraits(.isHeader)
        } else {
            Text(season.name).lettering(size, .bold).frame(minHeight: 44).accessibilityAddTraits(.isHeader)
        }
    }

    private func name(of season: Season) -> String {
        let out = season.episodes.count { !$0.upcoming }, seen = season.episodes.count { !$0.upcoming && $0.watched }
        guard mark != nil, seen > 0 else { return season.fullName }
        return seen == out ? tr("\(season.fullName), watched") : tr("\(season.fullName), \(seen) of \(out) watched")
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
            // It can't be watched yet.
            .opacity(episode.upcoming ? 0.55 : 1)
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
    /// Of its picture.
    var size = small
    /// Whether it is on the device, or on its way there.
    var saysDownload = false
    /// Its season too, among episodes of others.
    var saysNumber = false
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    static let small = CGSize(width: 132, height: 75)

    /// Larger where a window is wide enough and yet has its episodes below each other, as on an iPad held upright.
    static func still(in measures: Measures, isLarge: Bool) -> CGSize { measures.kind == .phone || isLarge ? small : measures.grown(212, 119) }

    var body: some View {
        let isLarge = textSize.isAccessibilitySize, isNarrow = measures.kind == .phone || isLarge, hasRoom = size.width > Self.small.width
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(spacing: hasRoom ? 18 : 13))
        VStack(alignment: .leading, spacing: 8) {
            layout {
                EpisodeStill(episode: episode, title: title, details: details, size: size, shape: hasRoom ? .still : .smallStill, margin: hasRoom ? 10 : 7)
                HStack(spacing: 0) {
                    VStack(alignment: .leading, spacing: 5) {
                        text(lines: isLarge ? 5 : 3, size: hasRoom ? 17 : 16)
                        if tells, !isNarrow, let story = episode.story {
                            EpisodeStory(text: story, lines: hasRoom ? 3 : 2).frame(maxWidth: hasRoom ? 520 : .infinity, alignment: .leading)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    // Without one it takes no room.
                    DoneCheck(isDone: episode.watched) { IconView(.check, size: 22).foregroundStyle(theme.ink).padding(.leading, 13) }
                }
            }
            .frame(maxWidth: .infinity, minHeight: size.height, alignment: .leading)
            // Beside the still there is no room for it.
            if tells, isNarrow, let story = episode.story { EpisodeStory(text: story, lines: isLarge ? 6 : 3) }
        }
    }

    private func text(lines: Int, size: Double) -> some View {
        EpisodeText(episode: episode, details: details, isPlaying: isPlaying, spacing: 3, lines: lines, size: size, series: saysDownload ? title.id : nil, saysNumber: saysNumber)
    }
}

struct EpisodeCard: View {
    let episode: Episode
    let title: TitleRef
    let details: Title.Details
    var isPlaying = false
    /// Keeps room for what happens in it, and says it as far as that is known.
    var tells = false
    /// Whether it is on the device, or on its way there.
    var saysDownload = false
    /// Its season too, among episodes of others.
    var saysNumber = false

    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    static func still(in measures: Measures) -> CGSize { measures.grown(252, 142) }

    var body: some View {
        let size = Self.still(in: measures)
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
                EpisodeText(episode: episode, details: details, isPlaying: isPlaying, spacing: 2, lines: 2, series: saysDownload ? title.id : nil, saysNumber: saysNumber)
                if tells { EpisodeStory(text: episode.story ?? "", lines: 3, keepsRoom: true) }
            }
            // The next one's words begin right after the picture.
            .padding(.trailing, 14)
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
    var size = 16.0
    /// Its id, for how the episode's download stands. `nil` where that isn't said.
    var series: String?
    let saysNumber: Bool
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: spacing) {
            Text(TitleWords.name(of: episode)).lettering(size, .semibold).foregroundStyle(theme.text).lineLimit(lines)
            if let series { EpisodeDownloadReader(series: series, video: episode.id) { line($0) } } else { line(nil) }
        }
        .multilineTextAlignment(.leading)
    }

    @ViewBuilder private func line(_ download: Download?) -> some View {
        let notes = notes(download, isSpoken: false), icon: Icon? = download?.state == .done ? .drop : download?.state.isFailed == true ? .info : episode.upcoming ? .calendar : nil
        if !notes.isEmpty || icon != nil {
            HStack(spacing: 5) {
                if let icon { IconView(icon, size: 14).foregroundStyle(download == nil ? theme.muted : theme.ink) }
                if !notes.isEmpty { Text(notes).lettering(14).foregroundStyle(theme.muted) }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(self.notes(download, isSpoken: true))
        }
    }

    private func notes(_ download: Download?, isSpoken: Bool) -> String {
        // The arrow says it by itself.
        let state = download.flatMap { $0.state == .done && !isSpoken ? nil : DownloadWords.action($0, isAsking: false, hold: Downloads.shared.hold) }
        return [saysNumber ? episode.number : nil, state, isPlaying ? tr("Playing now") : TitleWords.note(on: episode, in: details, isSpoken: isSpoken),
                saysNumber ? nil : episode.overall.map { tr("\($0) overall") }].compactMap { $0 }.joined(separator: ", ")
    }
}

/// Only this follows the store, which changes several times a second while something loads.
private struct EpisodeDownloadReader<Content: View>: View {
    let series, video: String
    @ViewBuilder let content: (Download?) -> Content

    var body: some View { content(Downloads.shared.find(title: series, video: video)) }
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
    /// Set when it takes long.
    var askAgain: (() -> Void)?
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let wide = EpisodeCard.still(in: measures), still = EpisodeRow.still(in: measures, isLarge: textSize.isAccessibilitySize)
        VStack(alignment: .leading, spacing: isWide ? 16 : 15) {
            if let askAgain { SlowLine(askAgain: askAgain) } else { TitleBlank(width: 120, height: 24).padding(.vertical, 10) }
            if isWide {
                // As many as there will be. The last one goes on to the window's edge, as in the row that comes.
                HStack(spacing: theme.gap) { ForEach(0..<max(1, Int((measures.column / (wide.width + theme.gap)).rounded(.up))), id: \.self) { card(wide).breathes($0) } }
                    .frame(width: measures.column, alignment: .leading)
            } else {
                VStack(alignment: .leading, spacing: still == EpisodeRow.small ? 15 : 20) { ForEach(0..<4, id: \.self) { row(still).breathes($0) } }
            }
        }
        .padding(.horizontal, measures.margin)
    }

    private func card(_ still: CGSize) -> some View {
        RoundedRectangle(cornerRadius: theme.stillCorner).fill(theme.surface).frame(width: still.width, height: still.height).accessibilityHidden(true)
            // Room for a name, a note and a story.
            .padding(.bottom, 126 * measures.letters)
            .overlay(alignment: .topLeading) { words.padding(.top, still.height + 14) }
    }

    private func row(_ still: CGSize) -> some View {
        HStack(spacing: still == EpisodeRow.small ? 13 : 18) {
            RoundedRectangle(cornerRadius: still == EpisodeRow.small ? theme.smallCorner : theme.stillCorner).fill(theme.surface)
                .frame(width: still.width, height: still.height).accessibilityHidden(true)
            words
            Spacer(minLength: 0)
        }
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 8) {
            TitleBlank(width: 150, height: 15)
            TitleBlank(width: 70, height: 13)
        }
    }
}
