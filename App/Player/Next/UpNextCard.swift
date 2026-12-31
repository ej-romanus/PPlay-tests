import Accessibility
import SwiftUI

/// The next episode or film in the corner, while the one before it ends. Or the question whether anyone is still there.
struct UpNextCard: View {
    let companion: Companion
    let layout: PlayerLayout
    let showsControls: Bool
    let onStop: () -> Void
    @Environment(\.theme) private var theme

    /// On an iPhone on its side the card would lie over the buttons in the middle.
    private var isShort: Bool { showsControls && layout.panel == .wide }

    var body: some View {
        let card = companion.upNext.card, name = companion.showing?.nextName ?? tr("Next episode")
        ZStack {
            switch card {
            case .next(let seconds, let isInCredits):
                if let episode = companion.showing?.next {
                    Group { if isShort { pill(seconds, name) } else { bare(next(episode.covered(), seconds, isInCredits)) } }
                        .transition(.opacity)
                        .onAppear { AccessibilityNotification.Announcement(tr("Next, \(TitleWords.name(of: episode.covered()))")).post() }
                }
            case .asking(let episodes):
                box { asks(episodes) }.transition(.opacity).onAppear { AccessibilityNotification.Announcement(tr("Still watching?")).post() }
            case nil: EmptyView()
            }
        }
        .animation(Motion.fade, value: kind)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.horizontal, layout.side)
        .padding(.bottom, showsControls ? layout.dockTop + 14 : layout.alone)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
    }

    /// Which one is there. The seconds count on without a fade.
    private var kind: Int {
        switch companion.upNext.card {
        case nil: 0
        case .next: 1
        case .asking: 2
        }
    }

    /// Then what has played wasn't only episodes.
    private var isAboutFilms: Bool { companion.showing.map { $0.goesToFilm || $0.title?.isSeries == false } ?? false }

    private func pill(_ seconds: Int?, _ name: String) -> some View {
        Button(action: companion.playNext) {
            HStack(spacing: 10) {
                Text(Self.words(seconds, name)).lettering(16, .bold).rolls(seconds).lineLimit(1)
                IconView(.next, size: 21)
            }
            .filmWords()
        }
        .buttonStyle(.bareWords)
    }

    /// Without a box, as everything that only offers something.
    private func bare(_ content: some View) -> some View {
        VStack(alignment: .leading, spacing: 12) { content }
            .frame(maxWidth: 320)
            // A finger that misses its buttons doesn't bring up the controls.
            .contentShape(Rectangle())
            .onTapGesture {}
            .accessibilityElement(children: .contain)
    }

    /// A question has to be read, whatever the film shows behind it.
    private func box(@ViewBuilder _ content: () -> some View) -> some View {
        let theme = self.theme.onPanel, shape = RoundedRectangle(cornerRadius: theme.panelCorner)
        return VStack(alignment: .leading, spacing: 12) { content() }
            .foregroundStyle(theme.text)
            .padding(12)
            .frame(maxWidth: 344)
            // Nothing of a line of subtitles behind it.
            .background(.black.opacity(0.88), in: shape)
            .overlay { shape.strokeBorder(theme.line, lineWidth: 1) }
            .contentShape(shape)
            .onTapGesture {}
            .accessibilityElement(children: .contain)
            .environment(\.theme, theme)
    }

    @ViewBuilder private func next(_ episode: Episode, _ seconds: Int?, _ isInCredits: Bool) -> some View {
        HStack(spacing: 13) {
            if let film = companion.showing?.film(of: episode) {
                TitlePicture(title: film, kind: .wide, size: CGSize(width: 124, height: 70), shape: .smallStill, writesName: false)
            } else if let title = companion.showing?.pictured {
                EpisodePicture(wanted: WantedStill(episode, genres: companion.showing?.details?.genres ?? []), title: title,
                               size: CGSize(width: 124, height: 70), shape: .smallStill, number: episode.episode.map(String.init))
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(Self.words(seconds, companion.showing?.nextName ?? tr("Next episode"))).lettering(14, .medium).rolls(seconds)
                Text(TitleWords.name(of: episode)).lettering(16, .bold).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                // Its end says which season it is.
                if let series = companion.showing?.series(of: episode) {
                    Text(series).lettering(14, .medium).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                }
            }
            .onFilm()
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .combine)
        buttons {
            NextButton(seconds: seconds, act: companion.playNext)
            Button(isInCredits ? tr("Watch credits") : tr("Hide"), action: companion.upNext.dismiss).buttonStyle(.theme(.film, height: 46, fills: true, padding: 10))
        }
    }

    @ViewBuilder private func asks(_ episodes: Int) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("Still watching?").lettering(18, .bold).accessibilityAddTraits(.isHeader)
            Text(isAboutFilms ? tr("Nobody has touched PPlay for a while.") : Self.asking(episodes)).lettering(15).lineSpacing(2).foregroundStyle(theme.onPanel.muted)
        }
        .padding(.horizontal, 6).padding(.top, 4)
        buttons {
            Button("Keep watching", action: companion.playNext).buttonStyle(.theme(.main, height: 46, fills: true, padding: 10))
            Button("Stop", action: onStop).buttonStyle(.theme(.quiet, height: 46, padding: 24))
        }
    }

    private func buttons(@ViewBuilder _ content: () -> some View) -> some View { HStack(spacing: 8) { content() } }

    static func words(_ seconds: Int?, _ name: String = tr("Next episode")) -> String {
        guard let seconds else { return name }
        return tr("Next in \(count: seconds) seconds")
    }

    /// "Three episodes have played without a touch."
    static func asking(_ episodes: Int) -> String {
        guard episodes > 1 else { return tr("This episode played without a touch.") }
        let formatter = NumberFormatter()
        formatter.numberStyle = .spellOut
        formatter.locale = AppLanguage.locale(english: "en")
        let number = formatter.string(from: episodes as NSNumber) ?? "\(episodes)"
        return tr("\(String(number.prefix(1).uppercased(with: AppLanguage.locale) + number.dropFirst())) episodes have played without a touch.")
    }
}

/// Fills up from the left until the next episode starts by itself.
private struct NextButton: View {
    /// `nil` when it waits for a touch.
    let seconds: Int?
    let act: () -> Void
    /// The most there were, so that it fills evenly whenever it came up.
    @State private var whole = 0
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    private var part: Double {
        guard let seconds, whole > 0 else { return 1 }
        return min(1, max(0, 1 - Double(seconds - 1) / Double(whole)))
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: min(theme.corner, 23))
        Button(action: act) {
            Caption(tr("Play now"), .play, size: 18).lettering(16, .bold).lineLimit(1).minimumScaleFactor(0.75)
                .foregroundStyle(theme.onHeroMain)
                .padding(.horizontal, 10)
                .frame(maxWidth: .infinity, minHeight: 46)
                .background {
                    ZStack(alignment: .leading) {
                        Rectangle().fill(theme.heroMain).opacity(seconds == nil ? 1 : 0.62)
                        GeometryReader { area in
                            Rectangle().fill(theme.heroMain).frame(width: area.size.width * part)
                                .animation(reducesMotion ? nil : .linear(duration: 1), value: part)
                        }
                    }
                    .clipShape(shape)
                }
                .contentShape(shape)
        }
        .buttonStyle(.press)
        .onChange(of: seconds, initial: true) { whole = max(whole, seconds ?? 0) }
    }
}
