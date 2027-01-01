import SwiftUI

/// What the viewer should know first, above the rows.
struct HomeCards: View {
    let state: HomeShelf.State
    let canPlay: Bool
    let offersVersion: Bool
    var openDownloads: () -> Void = {}
    @Environment(Core.self) private var core

    var body: some View {
        // The card without a connection says enough.
        if !canPlay, state != .loading, core.account.addonsFailed, !core.isOffline {
            ShortCard(icon: .refresh, title: tr("Your add-ons didn’t load"), text: tr("Films play again once your account answers."), act: (tr("Try again"), { core.refresh() }))
        }
        if state != .loading { SigningCard() }
        if state != .loading {
            #if os(macOS)
            UpdateCard()
            #else
            if offersVersion { NewVersionCard() }
            #endif
            if canPlay { ElsewhereCard() }
        }
        if core.isOffline, state == .showing {
            ShortCard(icon: .cloud, title: tr("You’re offline"), text: tr("These are the rows from last time."), act: (tr("Downloads"), openDownloads), hint: tr("Shows what plays without a connection"))
        }
        if state == .showing { GesturesCard() }
    }
}

/// For the first launch, when nothing can play yet.
struct StartCard: View {
    let hasAccount: Bool
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 5) {
                Text("Get something to watch").lettering(measures.rowHead, .bold).accessibilityAddTraits(.isHeader)
                Text(hasAccount ? tr("You can browse now. Films and series play once you add an add-on that has them.")
                    : tr("You can browse now. Films and series play once you add an add-on that has them, or sign in to bring yours."))
                    .lettering(15).lineSpacing(2.25).foregroundStyle(theme.muted)
            }
            .fixedSize(horizontal: false, vertical: true)
            let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(spacing: 10)) : AnyLayout(HStackLayout(spacing: 10))
            layout {
                Button("Find an add-on") { places.findAddons() }.buttonStyle(.theme(.main, height: 50, fills: true, padding: 12))
                Button { if hasAccount { places.addAddon() } else { places.open(.account) } } label: { Text(hasAccount ? tr("I have a link") : tr("Sign in")).frame(minWidth: 90) }
                    .buttonStyle(.theme(.tinted, height: 50, fills: textSize.isAccessibilitySize))
            }
        }
        .padding(20)
        .frame(maxWidth: 560, alignment: .leading)
        .background(theme.surface, in: RoundedRectangle(cornerRadius: theme.stillCorner))
        .padding(.horizontal, measures.margin)
    }
}

/// While there is still time to sign it again.
private struct SigningCard: View {
    /// When the viewer last took it away, in seconds.
    @AppStorage("SigningCardClosed") private var closed = 0.0
    @Environment(Places.self) private var places

    var body: some View {
        if let days = Signing.warning(Signing.term, closed: closed > 0 ? Date(timeIntervalSince1970: closed) : nil) {
            ShortCard(icon: .clock, title: Signing.words(days), text: tr("Sign and install it again before then, with the same app as last time. Nothing gets lost."),
                      act: (tr("How"), { places.open(.version) }), close: days > 0 ? { closed = Date().timeIntervalSince1970 } : nil)
        }
    }
}

/// Points to the gestures that nobody can guess, once, after the first film.
struct GesturesCard: View {
    enum Turn: Int {
        /// Nothing was watched here yet.
        case waiting
        case due, done
    }

    static let key = "TipsCard"
    @AppStorage(GesturesCard.key) private var turn = Turn.done.rawValue
    @Environment(Places.self) private var places

    var body: some View {
        if turn == Turn.due.rawValue {
            ShortCard(icon: .bolt, title: tr("Good to know"), text: Device.isMac ? tr("Space pauses, the arrows skip.") : tr("Tap twice at a side to skip, swipe down to close."),
                      act: (tr("All tips"), {
                          turn = Turn.done.rawValue
                          places.open(.tips)
                      }), close: { turn = Turn.done.rawValue })
        }
    }

    /// Call this once the core is ready. Whoever watched something with an earlier version knows their way.
    static func begin(hasWatched: Bool, in defaults: UserDefaults = .standard) {
        if defaults.object(forKey: key) == nil { defaults.set((hasWatched ? Turn.done : .waiting).rawValue, forKey: key) }
    }

    /// A film was closed after so long.
    static func watched(for time: Duration, in defaults: UserDefaults = .standard) {
        guard defaults.object(forKey: key) != nil, defaults.integer(forKey: key) == Turn.waiting.rawValue, time >= .seconds(120) else { return }
        defaults.set(Turn.due.rawValue, forKey: key)
    }
}

/// Why there is nothing on Home, and what helps.
struct HomeLack: View {
    let state: HomeShelf.State
    let canPlay: Bool
    /// The kind that was chosen alone, when there is nothing of it.
    var missing: HomeKind?
    /// The rows that Home makes by itself, if it does.
    let endless: EndlessRows?
    let tryAgain: () -> Void
    let openAddons: () -> Void
    var openDownloads: () -> Void = {}

    var body: some View {
        Group {
            switch state {
            case .loading: EmptyView()
            case .showing:
                if let missing {
                    Notice(icon: missing == .films ? .film : .tv, title: missing == .films ? tr("No films here yet") : tr("No series here yet"),
                           text: missing == .films ? tr("None of your add-ons has rows of films for Home.") : tr("None of your add-ons has rows of series for Home.")) {
                        Button("Add an add-on", action: openAddons).buttonStyle(.theme(.main, fills: true))
                    }
                }
            case .offline:
                Notice(icon: .cloud, title: tr("You’re offline"), text: tr("Your rows come in as soon as you’re online again.")) {
                    again
                    Button("Downloads", action: openDownloads).buttonStyle(.theme(.quiet, fills: true))
                }
            case .failed:
                Notice(icon: .refresh, title: tr("Home didn’t load"),
                       text: tr("None of your add-ons gave an answer. They may be busy, or your connection may be weak.")) { again }
            case .empty:
                // The card above says the same when nothing can play either. And where Home fills itself there is something to show.
                if canPlay, endless.map({ $0.rows.isEmpty && !$0.hasMore }) ?? true {
                    Notice(icon: .puzzle, title: tr("Nothing to show yet"), text: tr("None of your add-ons has rows of films or series for Home.")) {
                        Button("Add an add-on", action: openAddons).buttonStyle(.theme(.main, fills: true))
                    }
                }
            }
        }
        .padding(.horizontal, 20)
        .padding(.top, 20)
    }

    private var again: some View { Button("Try again", action: tryAgain).buttonStyle(.theme(.main, fills: true)) }
}
