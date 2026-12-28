import SwiftUI

/// What the viewer should know first, above the rows.
struct HomeCards: View {
    let state: HomeShelf.State
    let canPlay: Bool
    let openAddons: () -> Void
    let openAccount: () -> Void
    var openDownloads: () -> Void = {}
    @Environment(Core.self) private var core

    var body: some View {
        if !canPlay, state != .loading {
            StartCard(hasAccount: core.account.state != .guest, openAddons: openAddons, openAccount: openAccount)
        }
        if state != .loading, let warning = Signing.warning(Signing.end) { SigningCard(warning: warning) }
        #if os(macOS)
        if state != .loading { UpdateCard() }
        #endif
        if core.isOffline, state == .showing { OfflineCard(openDownloads: openDownloads) }
    }
}

/// For the first launch, when nothing can play yet.
private struct StartCard: View {
    let hasAccount: Bool
    let openAddons: () -> Void
    let openAccount: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 5) {
                Text("Get something to watch").lettering(19, .bold).accessibilityAddTraits(.isHeader)
                Text("You can browse now. Films and series play once you add an add-on that has them.")
                    .lettering(15).lineSpacing(2.25).foregroundStyle(theme.muted)
            }
            .fixedSize(horizontal: false, vertical: true)
            let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(spacing: 10)) : AnyLayout(HStackLayout(spacing: 10))
            layout {
                Button("Add an add-on", action: openAddons).buttonStyle(.theme(.main, height: 48, fills: true, padding: 12))
                if !hasAccount {
                    Button(action: openAccount) { Text("Sign in").frame(minWidth: 90) }
                        .buttonStyle(.theme(.tinted, height: 48, fills: textSize.isAccessibilitySize))
                }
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
    let warning: String
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures

    var body: some View {
        HStack(spacing: 12) {
            IconView(.clock).foregroundStyle(theme.ink)
            VStack(alignment: .leading, spacing: 1) {
                Text(warning).lettering(15, .semibold)
                Text("Then it has to be signed and installed again. Nothing gets lost.").lettering(13).foregroundStyle(theme.muted)
            }
            .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 16).padding(.vertical, 12)
        .frame(maxWidth: 560, minHeight: 60, alignment: .leading)
        .background(theme.surface, in: RoundedRectangle(cornerRadius: min(theme.corner, 30)))
        .padding(.horizontal, measures.margin)
        .accessibilityElement(children: .combine)
    }
}

private struct OfflineCard: View {
    let openDownloads: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.measures) private var measures
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10))
            : AnyLayout(HStackLayout(spacing: 12))
        layout {
            HStack(spacing: 12) {
                IconView(.cloud).foregroundStyle(theme.ink)
                VStack(alignment: .leading, spacing: 0) {
                    Text("No connection").lettering(15, .semibold)
                    Text("Showing saved rows").lettering(13).foregroundStyle(theme.muted)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            Button(action: openDownloads) {
                Text("Downloads").lettering(15, .bold).foregroundStyle(theme.ink)
                    .padding(.horizontal, 14)
                    .frame(minHeight: 44)
                    .background(theme.selected, in: .rect(cornerRadius: theme.smallCorner))
            }
            .buttonStyle(.press)
            .accessibilityHint("Shows what plays without a connection")
        }
        .padding(.leading, 16).padding(.trailing, 8).padding(.vertical, 8)
        .frame(maxWidth: 560, minHeight: 60)
        .background(theme.surface, in: RoundedRectangle(cornerRadius: min(theme.corner, 30)))
        .padding(.horizontal, measures.margin)
    }
}

/// Why there is nothing on Home, and what helps.
struct HomeLack: View {
    let state: HomeShelf.State
    let canPlay: Bool
    /// The kind that was chosen alone, when there is nothing of it.
    var missing: HomeKind?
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
                Notice(icon: .cloud, title: tr("No connection"), text: tr("Your rows come in as soon as you’re online again.")) {
                    again
                    Button("Downloads", action: openDownloads).buttonStyle(.theme(.quiet, fills: true))
                }
            case .failed:
                Notice(icon: .refresh, title: tr("Home didn’t load"),
                       text: tr("None of your add-ons gave an answer. They may be busy, or your connection may be weak.")) { again }
            case .empty:
                // The card above says the same when nothing can play either.
                if canPlay {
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
