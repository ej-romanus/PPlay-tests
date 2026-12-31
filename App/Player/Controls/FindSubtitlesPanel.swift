import SwiftUI

/// Subtitles from the internet and from add-ons, by language and by where they are from. For a file or a link that nobody knows, or when
/// nothing there fits, the viewer names the film or series themselves.
struct FindSubtitlesPanel: View {
    let model: PlayerModel
    let search: SubtitleSearch
    let layout: PlayerLayout
    /// What the film's file is called.
    let file: String
    /// Some add-ons haven't answered yet.
    let isAsking: Bool
    @Binding var open: PlayerPanel?
    @Binding var isWriting: Bool
    let touch: () -> Void
    let close: () -> Void

    private enum Pick: Equatable { case language(String), all }

    /// `nil` until the viewer picks one.
    @State private var picked: Pick?
    /// The name of a film or series.
    @State private var text = ""
    @State private var titleSearch = PanelSearch()
    /// From the file's name, until the viewer writes something else.
    @State private var year: Int?
    @Environment(Core.self) private var core
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var typeSize

    private var words: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }
    /// With the year of the film's file, which tells it from others that are called the same.
    private var wanted: String { words.isEmpty ? "" : [words, year.map(String.init)].compactMap { $0 }.joined(separator: " ") }
    private var isSeeking: Bool { search.state == .seeking || isAsking && search.other == nil }

    var body: some View {
        PanelShell(name: tr("Find subtitles"), layout: layout, isWhole: true, tallest: 600, close: close) {
            HStack(spacing: 4) {
                PanelBack(tr("Find subtitles"), to: tr("audio and subtitles")) { open = .tracks; touch() }
                Spacer(minLength: 0)
                if words.isEmpty, isSeeking { Text("Still looking").lettering(14).foregroundStyle(theme.muted) }
            }
            .besideClose()
            .asPanelTop()
            // Anything that makes the panel over while the viewer writes takes the field away from them, so it is always here.
            PanelField(text: $text, prompt: tr("Another film or series"), label: tr("Search for another film or series"), isWriting: $isWriting)
            if !words.isEmpty { AnyView(titles) } else {
                if let other = search.other { AnyView(chosen(other)) }
                AnyView(subtitles)
            }
        }
        .task(id: wanted) { await titleSearch.look(for: wanted, with: core) }
        .task(id: titleSearch.step(core)) { await titleSearch.sort(titleSearch.step(core)) }
        .onChange(of: text) { _, now in if now != ReleaseName.guess(file).name { year = nil } }
        .onAppear {
            search.look(for: file)
            // Its name is all there is to go on.
            if !search.knowsFilm, search.other == nil, text.isEmpty {
                let guess = ReleaseName.guess(file)
                (text, year) = (guess.name, guess.year)
            }
        }
        // The page of Search asks again for its own words once it is on screen.
        .onDisappear { if core.search != nil { core.send(.closeSearch) } }
    }

    private var isStacked: Bool { layout.panel == .sheet || typeSize.isAccessibilitySize || layout.size.width < 560 }
    private var sheetHeight: CGFloat? { layout.panel == .sheet ? max(180, layout.size.height * 0.4) : nil }

    private func say(_ words: String) -> some View {
        Text(words).lettering(16).foregroundStyle(theme.muted).frame(maxWidth: .infinity, minHeight: 60, alignment: .leading)
    }

    // MARK: Another title

    private var titles: some View {
        let found = Self.titles(titleSearch.titles), isDone = titleSearch.isDone(wanted)
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(found, id: \.key) { title in FoundTitle(title: title) { pick(title) } }
                if found.isEmpty { say(isDone ? tr("Nothing found") : tr("Searching")) }
            }
            .besideScrollBar()
        }
        .barAtTheEdge()
        .scrollBounceBehavior(.basedOnSize)
        .scrollDismissesKeyboard(.interactively)
        .frame(height: sheetHeight)
    }

    /// Each only once, and only those that a list of subtitles can know.
    static func titles(_ all: [Poster]) -> [Poster] {
        Array(all.filter { ["movie", "series"].contains($0.type) && VideoNumber(title: TitleRef($0), video: nil).map { $0.site != .tmdb } ?? false }.unique.prefix(40))
    }

    private func pick(_ title: Poster) {
        let guess = search.knowsFilm ? nil : ReleaseName.guess(file)
        search.pick(TitleRef(title), season: guess?.season, episode: guess?.episode, for: file)
        (text, picked, isWriting) = ("", nil, false)
        touch()
    }

    private func chosen(_ other: SubtitleSearch.Subject) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Text(other.name).lettering(16, .bold).lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
                if search.knowsFilm {
                    IconButton(tr("Back to what plays"), .close, size: 18) { search.forgetOther(for: file); picked = nil; touch() }.foregroundStyle(theme.muted)
                }
            }
            if other.number.isSeries {
                let parts = isStacked ? AnyLayout(VStackLayout(spacing: 0)) : AnyLayout(HStackLayout(spacing: 34))
                parts {
                    if !other.number.isAnime {
                        StepLine(text: tr("Season"), value: "\(other.number.season ?? 1)") { search.step(season: Int($0), for: file); touch() }
                    }
                    StepLine(text: tr("Episode"), value: "\(other.number.episode ?? 1)") { search.step(episode: Int($0), for: file); touch() }
                }
            }
        }
    }

    // MARK: What there is

    @ViewBuilder private var subtitles: some View {
        let list = FoundList(model.subtitles, online: search.found, at: { model.file(of: $0)?.url }, isOther: search.other != nil, mine: PlaybackSettings.subtitles())
        if list.count == 0 {
            lack
        } else if isStacked {
            ScrollView(.horizontal) { HStack(spacing: 6) { languages(list, asChips: true) }.padding(.horizontal, 20) }
                .scrollIndicators(.hidden)
                .padding(.horizontal, -20)
            found(list).frame(height: sheetHeight)
        } else {
            HStack(alignment: .top, spacing: 34) {
                ScrollView { VStack(spacing: 2) { languages(list, asChips: false) } }
                    .scrollIndicators(.hidden)
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(width: 196)
                found(list)
            }
        }
    }

    @ViewBuilder private var lack: some View {
        if isSeeking {
            say(tr("OpenSubtitles and your add-ons are being asked."))
        } else if search.state == .failed {
            say(tr("OpenSubtitles didn’t answer."))
            ActLine(text: tr("Try again"), icon: .refresh) { search.look(for: file); touch() }
        } else if !search.knowsFilm, search.other == nil {
            say(tr("Write what the film or series is called to find its subtitles."))
        } else {
            say(tr("Nobody has subtitles for this. Another name may have some."))
        }
    }

    /// What is shown now: the viewer's own language, if there is anything in it.
    private func shown(_ list: FoundList) -> Pick {
        if let picked, picked == .all || list.languages.contains(where: { picked == .language($0.id) }) { return picked }
        let mine = PlaybackSettings.subtitles()
        return list.languages.first?.id == mine ? .language(mine) : .all
    }

    @ViewBuilder private func languages(_ list: FoundList, asChips: Bool) -> some View {
        let shown = shown(list)
        // Second, because at the end of a long list nobody would find it.
        ForEach(list.languages.prefix(1)) { language($0.name, $0.count, .language($0.id), shown, asChips) }
        language(tr("Every language"), list.count, .all, shown, asChips)
        ForEach(list.languages.dropFirst()) { language($0.name, $0.count, .language($0.id), shown, asChips) }
    }

    @ViewBuilder private func language(_ name: String, _ count: Int, _ pick: Pick, _ shown: Pick, _ isChip: Bool) -> some View {
        let isOn = pick == shown
        if isChip {
            Chip(text: name, isOn: isOn) { picked = pick; touch() }
        } else {
            Button { picked = pick; touch() } label: {
                HStack(spacing: 8) {
                    ChosenTick(isOn: isOn)
                    Text(name).lettering(15, .semibold).multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
                    Text("\(count)").lettering(15, .medium)
                }
                .foregroundStyle(isOn ? theme.background : theme.text)
                .padding(.horizontal, 14)
                .frame(minHeight: 44)
                .background { if isOn { RoundedRectangle(cornerRadius: ChipFace.round).fill(theme.text) } }
            }
            .buttonStyle(.press)
            .accessibilityLabel(name)
            .accessibilityValue("\(count)")
            .accessibilityAddTraits(isOn ? .isSelected : [])
        }
    }

    private func found(_ list: FoundList) -> some View {
        let shown = shown(list)
        let groups = list.groups(in: { if case .language(let language) = shown { language } else { nil } }())
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(groups) { group in
                    Text(group.addon.isEmpty ? tr("From an add-on") : tr("From \(group.addon)")).lettering(14, .bold).foregroundStyle(theme.muted)
                        .padding(.top, group.id == groups.first?.id ? 0 : 14)
                        .accessibilityAddTraits(.isHeader)
                    ForEach(group.lines) { line in
                        PickLine(text: line.name, note: note(line, isMixed: shown == .all), isOn: line.isOn, isLoading: line.isLoading) { pick(line) }
                    }
                }
            }
        }
        // Another language starts at its top again.
        .id(shown == .all ? "" : groups.first?.lines.first?.language ?? "")
        .scrollBounceBehavior(.basedOnSize)
    }

    /// - Parameter isMixed: there are other languages beside it.
    private func note(_ line: FoundList.Line, isMixed: Bool) -> String {
        [isMixed && line.hasFileName ? Spoken.name(line.language) : nil, line.isForDeaf ? tr("For the hard of hearing") : nil, line.match.words]
            .compactMap { $0 }.joined(separator: " · ")
    }

    private func pick(_ line: FoundList.Line) {
        touch()
        switch line.id {
        case .track(let id): model.selectSubtitles(id)
        case .online(let url):
            guard model.phase != .opening, let found = search.found.first(where: { $0.id == url }) else { return }
            model.add(found.subtitle.forPlayer)
        }
    }
}

private struct FoundTitle: View {
    let title: Poster
    let tap: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: tap) {
            HStack(spacing: 13) {
                TitlePicture(title: TitleRef(title), size: CGSize(width: 38, height: 57), shape: .smallStill, writesName: false)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title.name).lettering(16, .medium).lineLimit(2)
                    Text([title.type == "series" ? tr("Series") : tr("Film"), title.release].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · "))
                        .lettering(14).foregroundStyle(theme.muted)
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.vertical, 5)
            .contentShape(Rectangle())
        }
        .buttonStyle(.press)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
    }
}
