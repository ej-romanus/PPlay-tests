import SwiftUI

/// What comes after this episode or film, in an order that the viewer can change: the series' own episodes, and then the queue of films.
struct UpNextPanel: View {
    @Bindable var showing: Showing
    let layout: PlayerLayout
    @Binding var open: PlayerPanel?
    let touch: () -> Void
    let close: () -> Void
    @AppStorage(PlaybackSettings.Key.playsNext) private var playsNext = true
    @AppStorage(PlaybackSettings.Key.hidesSpoilers) private var hidesSpoilers = false
    @Environment(\.theme) private var theme

    private var isSeries: Bool { showing.title?.isSeries ?? false }

    var body: some View {
        let episodes = showing.upcoming, films = showing.waiting.films.filter { $0.id != showing.title?.id }
        let name = isSeries ? tr("Up next") : tr("Queue")
        PanelShell(name: name, layout: layout, note: isSeries ? tr("The order of the episodes is only kept until you close the player.") : nil, isWhole: true, tallest: 600,
                   close: close) {
            HStack {
                PanelHead(name)
                Spacer(minLength: 0)
                if showing.queue != nil {
                    Button("Usual order") { showing.setQueue(nil); touch() }.buttonStyle(.theme(.quiet, height: 40, padding: 14))
                }
            }
            .besideClose()
            .asPanelTop()
            if playsNext {
                PanelSwitch(text: tr("Play the next one by itself"), isOn: !showing.staysHere) { showing.staysHere = !$0; touch() }
            }
            if episodes.isEmpty, films.isEmpty {
                Text(isSeries ? tr("Nothing plays after this one.") : tr("Films that you add play after this one, one after the other."))
                    .lettering(16).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true).frame(minHeight: 60)
            } else {
                // Both have a name only where both are there.
                let hasNames = !episodes.isEmpty && !films.isEmpty, height = Double(episodes.count + films.count + (hasNames ? 1 : 0)) * 56
                order(episodes, films, hasNames)
                    .frame(height: layout.panel == .sheet ? min(height, layout.size.height * 0.45) : nil)
                    .frame(maxHeight: layout.panel == .card ? height : nil)
            }
            ActLine(text: tr("Add films to the queue"), icon: .plus) { open = .addFilms; touch() }
        }
    }

    private func order(_ episodes: [Episode], _ films: [TitleRef], _ hasNames: Bool) -> some View {
        List {
            ForEach(episodes) { episode in
                line(TitleWords.name(of: episode.covered(hidesSpoilers)),
                     [showing.series(of: episode), episode.number].compactMap { $0 }.joined(separator: ", "))
            }
            .onMove { from, to in
                var list = episodes
                list.move(fromOffsets: from, toOffset: to)
                showing.setQueue(list)
                touch()
            }
            .onDelete { gone in
                var list = episodes
                list.remove(atOffsets: gone)
                showing.setQueue(list)
                touch()
            }
            if hasNames {
                PanelHead(tr("Then your queue")).foregroundStyle(theme.text).frame(minHeight: 46, alignment: .bottomLeading).inList()
                    .moveDisabled(true).deleteDisabled(true)
            }
            ForEach(films, id: \.id) { film in
                #if os(macOS)
                // Nothing in a list there shows how to take a line out.
                HStack {
                    line(film.name, "")
                    Spacer(minLength: 0)
                    IconButton(tr("Remove \(film.name) from the queue"), .close, size: 18) { showing.waiting.remove(film.id); touch() }.foregroundStyle(theme.muted)
                }
                #else
                line(film.name, "")
                #endif
            }
            .onMove { from, to in
                showing.waiting.move(films, from: from, to: to)
                touch()
            }
            .onDelete { gone in
                for film in gone.map({ films[$0] }) { showing.waiting.remove(film.id) }
                touch()
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        #if os(iOS)
        .environment(\.editMode, .constant(.active))
        #endif
    }

    private func line(_ name: String, _ note: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(name).lettering(16, .medium).lineLimit(1)
            if !note.isEmpty { Text(note).lettering(13).foregroundStyle(theme.muted).lineLimit(1) }
        }
        .foregroundStyle(theme.text)
        .frame(minHeight: 46)
        .inList()
    }
}

private extension View {
    func inList() -> some View {
        listRowBackground(Color.clear).listRowInsets(EdgeInsets(top: 4, leading: 8, bottom: 4, trailing: 8))
    }
}
