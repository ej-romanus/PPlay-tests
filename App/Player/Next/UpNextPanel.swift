import SwiftUI

/// What comes after this episode, in an order that the viewer can change.
struct UpNextPanel: View {
    @Bindable var showing: Showing
    let layout: PlayerLayout
    let touch: () -> Void
    let close: () -> Void
    @AppStorage(PlaybackSettings.Key.playsNext) private var playsNext = true
    @AppStorage(PlaybackSettings.Key.hidesSpoilers) private var hidesSpoilers = false
    @Environment(\.theme) private var theme

    var body: some View {
        let list = showing.upcoming
        PanelShell(name: tr("Up next"), layout: layout, note: tr("Only until you close the player."), isWhole: true, tallest: 600, close: close) {
            HStack {
                PanelHead(tr("Up next"))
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
            if list.isEmpty {
                Text("Nothing plays after this one.").lettering(16).foregroundStyle(theme.muted).frame(minHeight: 60)
            } else {
                let height = Double(list.count) * 56
                order(list)
                    .frame(height: layout.panel == .sheet ? min(height, layout.size.height * 0.45) : nil)
                    .frame(maxHeight: layout.panel == .card ? height : nil)
            }
        }
    }

    private func order(_ list: [Episode]) -> some View {
        List {
            ForEach(list) { episode in
                VStack(alignment: .leading, spacing: 2) {
                    Text(TitleWords.name(of: episode.covered(hidesSpoilers))).lettering(16, .medium).lineLimit(1)
                    let number = [showing.series(of: episode), episode.number].compactMap { $0 }.joined(separator: ", ")
                    if !number.isEmpty {
                        Text(number).lettering(13).foregroundStyle(theme.muted).lineLimit(1)
                    }
                }
                .foregroundStyle(theme.text)
                .frame(minHeight: 46)
                .listRowBackground(Color.clear)
                .listRowInsets(EdgeInsets(top: 4, leading: 8, bottom: 4, trailing: 8))
            }
            .onMove { from, to in
                var list = list
                list.move(fromOffsets: from, toOffset: to)
                showing.setQueue(list)
                touch()
            }
            .onDelete { gone in
                var list = list
                list.remove(atOffsets: gone)
                showing.setQueue(list)
                touch()
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        #if os(iOS)
        .environment(\.editMode, .constant(.active))
        #endif
    }
}
