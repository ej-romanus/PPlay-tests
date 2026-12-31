import SwiftUI

/// From Play until the first picture.
struct OpeningView<Ways: View>: View {
    let about: FilmAbout
    /// What happens now, such as "Opening 4K Dolby Vision from Home Cloud".
    let note: String
    /// Only the artwork, for a film that is there in a moment. Words would just flash.
    var isQuiet = false
    let onClose: () -> Void
    /// What else can be done while it takes long.
    @ViewBuilder let ways: Ways
    @Environment(\.theme) private var theme

    var body: some View {
        FilmBackdrop(about: about, onClose: onClose) {
            Group {
                TitleName(name: about.title, logo: about.logo, size: 44, width: 340, isCentred: true).foregroundStyle(theme.heroText)
                if let detail = about.detail { Text(detail).lettering(16).foregroundStyle(Tone.filmMuted) }
                FilmRing().padding(.top, 12).padding(.bottom, 2).accessibilityHidden(true)
                Text(note).lettering(15).monospacedDigit().foregroundStyle(Tone.filmMuted)
                ways
            }
            .opacity(isQuiet ? 0 : 1)
            .accessibilityHidden(isQuiet)
            .allowsHitTesting(!isQuiet)
        }
    }
}

extension OpeningView where Ways == EmptyView {
    init(about: FilmAbout, note: String, onClose: @escaping () -> Void) {
        self.init(about: about, note: note, onClose: onClose) { EmptyView() }
    }
}

/// The same for a film that a player is opening. For a torrent it also says how many people send it, and how fast.
struct FilmOpening: View {
    let model: PlayerModel
    let about: FilmAbout
    /// It was opened ahead, so it is there in a moment.
    var isQuiet = false
    /// What became of the source before.
    var before: String?
    let onOtherSource: (() -> Void)?
    let onClose: () -> Void
    @State private var isSlow = false
    /// Decided once, so that it stays for as long as this one opens.
    @State private var tellsAboutSharing = !UserDefaults.standard.bool(forKey: "ToldAboutSharing")

    var body: some View {
        OpeningView(about: about, note: note, isQuiet: isQuiet, onClose: onClose) {
            // A torrent that nobody sends never fails.
            HStack(spacing: 10) {
                if isSlow, let onOtherSource { Button("Try another source", action: onOtherSource) }
                if model.videos.count > 1 { Button("Choose another video") { model.choosesVideo = true } }
            }
            .buttonStyle(.theme(.film, height: 50))
            .padding(.top, 8)
            if tellsAboutSharing, model.item.magnet != nil {
                Text(TorrentStats.warning).lettering(14).foregroundStyle(Tone.filmMuted).multilineTextAlignment(.center).frame(maxWidth: 420)
                    .onAppear { if !isQuiet { UserDefaults.standard.set(true, forKey: "ToldAboutSharing") } }
            }
        }
            .onChange(of: before, initial: true) { if let before { AccessibilityNotification.Announcement(before).post() } }
            .task {
                try? await Task.sleep(for: .seconds(10))
                if !Task.isCancelled { isSlow = true }
            }
            .task {
                while model.item.magnet != nil, !Task.isCancelled {
                    await model.refreshActivity()
                    try? await Task.sleep(for: .seconds(1))
                }
            }
    }

    private var note: String {
        let opening = [before, PlayerWords.opening(about.source)].compactMap { $0 }.joined(separator: "\n")
        return model.item.magnet == nil ? opening : opening + "\n" + (model.activity?.words ?? TorrentStats.looking)
    }
}

/// Between two films there is only black for a moment. If the next one takes longer, there is a sign of it, and a way out.
struct NextOnItsWay: View {
    let onClose: () -> Void
    @State private var isSlow = false

    var body: some View {
        PlayerSpace { layout in
            ZStack {
                if isSlow {
                    FilmRing().position(x: layout.size.width / 2, y: layout.size.height / 2)
                    FilmButton(tr("Close"), .close, layout, action: onClose).foregroundStyle(.white)
                        .padding(.trailing, layout.side - 6).padding(.top, layout.top)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                }
            }
        }
        .task {
            try? await Task.sleep(for: .seconds(2))
            if !Task.isCancelled { isSlow = true }
        }
    }
}
