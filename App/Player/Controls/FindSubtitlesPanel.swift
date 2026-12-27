import SwiftUI

/// The subtitles that add-ons found, by language and by add-on.
struct FindSubtitlesPanel: View {
    let model: PlayerModel
    let layout: PlayerLayout
    /// Some add-ons haven't answered yet.
    let isSeeking: Bool
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void

    private enum Pick: Equatable { case language(String), all }

    /// `nil` until the viewer picks one.
    @State private var picked: Pick?
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let list = FoundList(model.subtitles, mine: PlaybackSettings.subtitles())
        PanelShell(name: "Find subtitles", layout: layout, isWhole: true, close: close) {
            HStack(spacing: 4) {
                IconButton("Back to audio and subtitles", .back) { open = .tracks; touch() }.padding(.leading, -11)
                PanelHead("Find subtitles")
                Spacer(minLength: 0)
                if isSeeking { Text("Still looking").lettering(14).foregroundStyle(theme.muted) }
            }
            .padding(.vertical, -6)
            if list.count == 0 {
                Text(isSeeking ? "Your add-ons are being asked." : "None of your add-ons found subtitles for this film.")
                    .lettering(16).foregroundStyle(theme.muted)
                    .frame(maxWidth: .infinity, minHeight: 88, alignment: .leading)
            } else if isStacked {
                ScrollView(.horizontal) { HStack(spacing: 6) { languages(list, asChips: true) }.padding(.horizontal, 20) }
                    .scrollIndicators(.hidden)
                    .padding(.horizontal, -20)
                found(list).frame(height: layout.panel == .sheet ? max(180, layout.size.height * 0.4) : nil)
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
    }

    private var isStacked: Bool { layout.panel == .sheet || typeSize.isAccessibilitySize || layout.size.width < 560 }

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
        language("Every language", list.count, .all, shown, asChips)
        ForEach(list.languages.dropFirst()) { language($0.name, $0.count, .language($0.id), shown, asChips) }
    }

    @ViewBuilder private func language(_ name: String, _ count: Int, _ pick: Pick, _ shown: Pick, _ isChip: Bool) -> some View {
        let isOn = pick == shown
        if isChip {
            Chip(text: name, isOn: isOn) { picked = pick; touch() }
        } else {
            Button { picked = pick; touch() } label: {
                HStack(spacing: 8) {
                    Text(name).lettering(15, .semibold).multilineTextAlignment(.leading).frame(maxWidth: .infinity, alignment: .leading)
                    Text("\(count)").lettering(15, .medium)
                }
                .foregroundStyle(isOn ? theme.onAccent : theme.text)
                .padding(.horizontal, 14)
                .frame(minHeight: 44)
                .background { if isOn { RoundedRectangle(cornerRadius: min(theme.corner, 22)).fill(theme.accent) } }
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
                    Text("From \(group.addon.isEmpty ? "an add-on" : group.addon)").lettering(14, .bold).foregroundStyle(theme.muted)
                        .padding(.top, group.id == groups.first?.id ? 0 : 14)
                        .accessibilityAddTraits(.isHeader)
                    ForEach(group.tracks) { track in
                        PickLine(text: track.name, isOn: track.selected) { model.selectSubtitles(track.id); touch() }
                    }
                }
            }
        }
        // Another language starts at its top again.
        .id(shown == .all ? "" : groups.first?.tracks.first?.label.language ?? "")
        .scrollBounceBehavior(.basedOnSize)
    }
}
