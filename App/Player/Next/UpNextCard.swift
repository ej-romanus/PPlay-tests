import Accessibility
import SwiftUI

/// The next episode or film in the corner, while the one before it ends. Or the question whether anyone is still there.
struct UpNextCard: View {
    let companion: Companion
    let layout: PlayerLayout
    let showsControls: Bool
    /// There are titles to suggest once nothing follows.
    let hasMore: Bool
    let onMore: () -> Void
    let onStop: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    /// On an iPhone on its side the card would lie over the buttons in the middle.
    private var isShort: Bool { showsControls && layout.panel == .wide }

    var body: some View {
        let card = companion.upNext.card
        ZStack {
            switch card {
            case .next(let seconds, let isInCredits):
                if let episode = companion.showing?.next {
                    if isShort || card?.isSmall == true {
                        pill(Self.words(seconds, name), seconds, companion.playNext).transition(.opacity)
                    } else {
                        bare(next(episode.covered(), seconds, isInCredits)).transition(.opacity)
                    }
                }
            case .asking(let episodes): box { asks(episodes) }.transition(.opacity)
            case .over(let standsAlone):
                if hasMore, showsControls || standsAlone { pill(tr("What to watch next"), nil, onMore).transition(.opacity) }
            case nil: EmptyView()
            }
        }
        .animation(Motion.quick(reduced: reducesMotion), value: kind)
        .onChange(of: kind, initial: true) { before, kind in
            // The line that grows into a card says the same.
            if before == kind || before % 2 == 0 || kind % 2 == 0, let words = spoken { AccessibilityNotification.Announcement(words).post() }
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.horizontal, layout.side)
        .padding(.bottom, showsControls ? layout.dockTop + 14 : layout.alone)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
    }

    /// Which one is there. The seconds count on without a fade.
    private var kind: Int {
        switch companion.upNext.card {
        case nil: 0
        case .next: companion.upNext.card?.isSmall == true ? 3 : 1
        case .asking: 2
        case .over(let standsAlone): hasMore && (showsControls || standsAlone) ? 4 : 0
        }
    }

    private var name: String {
        guard let showing = companion.showing else { return tr("Next episode") }
        return showing.lacksNext ? tr("No source yet") : showing.nextName
    }

    private var spoken: String? {
        switch companion.upNext.card {
        case nil: return nil
        case .next(let seconds, _):
            guard let next = companion.showing?.next.map({ TitleWords.name(of: $0.covered()) }) else { return nil }
            return seconds.map { tr("Next, \(next). Starts in \(count: $0) seconds") } ?? tr("Next, \(next)")
        case .asking: return tr("Still watching?")
        case .over: return kind == 0 ? nil : tr("What to watch next")
        }
    }

    /// Then what has played wasn't only episodes.
    private var isAboutFilms: Bool { companion.showing.map { $0.goesToFilm || $0.title?.isSeries == false } ?? false }

    private func pill(_ words: String, _ seconds: Int?, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Text(words).lettering(16, .bold).rolls(seconds).lineLimit(1)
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
                Text(Self.words(seconds, name)).lettering(14, .medium).rolls(seconds)
                Text(TitleWords.name(of: episode)).lettering(16, .bold).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                // Its end says which season it is.
                if let series = companion.showing?.series(of: episode) {
                    Text(series).lettering(14, .medium).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                } else if let details = companion.showing?.details, let finale = TitleWords.finale(episode, in: details) {
                    Text(finale).lettering(14, .medium).fixedSize(horizontal: false, vertical: true)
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
struct NextButton: View {
    /// `nil` when it waits for a touch.
    let seconds: Int?
    let act: () -> Void
    /// The most there were, so that it fills evenly whenever it came up.
    @State private var whole: Int
    @AccessibilityFocusState private var isRead: Bool
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    init(seconds: Int?, act: @escaping () -> Void) {
        (self.seconds, self.act) = (seconds, act)
        _whole = State(initialValue: seconds ?? 0)
    }

    /// How much of it is filled at the end of the second that runs. It only ever grows.
    static func part(_ seconds: Int?, of whole: Int) -> Double {
        guard let seconds else { return 1 }
        return 1 - Double(seconds - 1) / Double(max(1, whole, seconds))
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: min(theme.corner, 23)), part = Self.part(seconds, of: whole)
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
                                // It begins anew without running back.
                                .animation(reducesMotion || seconds == nil || seconds == max(whole, seconds ?? 0) ? nil : .linear(duration: 1), value: part)
                        }
                    }
                    .clipShape(shape)
                }
                .contentShape(shape)
        }
        .buttonStyle(.press)
        .accessibilityFocused($isRead)
        .onChange(of: seconds) { whole = max(whole, seconds ?? 0) }
        .task {
            guard Device.readsScreenAloud else { return }
            // Once it was said what comes.
            try? await Task.sleep(for: .seconds(1))
            if !Task.isCancelled { isRead = true }
        }
    }
}
