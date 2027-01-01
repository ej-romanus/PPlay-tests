import SwiftUI

/// The viewer's picture from Letterboxd, or a person in outline as long as there is none.
struct Portrait: View {
    let size: Double
    /// Behind the letter or the outline.
    var disc: Tone
    var ink: Tone

    var body: some View {
        Group {
            if let picture = Letterboxd.shared.portrait {
                Image(decorative: picture, scale: 1).resizable().scaledToFill().accessibilityIgnoresInvertColors()
            } else if let first = Letterboxd.shared.profile?.name.first {
                Text(first.uppercased()).lettering((size * 0.45).rounded(), .bold)
            } else {
                IconView(.user, size: (size * 0.56).rounded())
            }
        }
        // The letter and the outline would grow out of their disc.
        .dynamicTypeSize(.large)
        .foregroundStyle(ink)
        .frame(width: size, height: size)
        .background(disc)
        .clipShape(Circle())
        .accessibilityHidden(true)
    }
}

/// The viewer in the corner, with what belongs to them and not to a film: the account, the downloads, the add-ons and the
/// settings. It is there whether or not anyone is signed in.
struct AccountMenu: View {
    var size = 40.0
    var disc: Tone
    var ink: Tone
    @Environment(Core.self) private var core
    @Environment(Places.self) private var places
    @Environment(\.theme) private var theme

    private struct Viewer: Equatable {
        var isReady: Bool
        var email: String?
    }

    var body: some View {
        let isCurrent = [.addons, .settings].contains(places.current)
        Menu {
            item(Place.settings.name, Place.settings.icon) { places.choose(.settings) }
            item(core.account.state == .signedIn ? tr("Account") : tr("Sign in"), .user) { places.open(.account) }
            item(Place.addons.name, Place.addons.icon) { places.open(.addons) }
            DownloadsItem { places.open(.downloads) }
            item(tr("Queue"), .rows) { places.openQueue() }
            item(tr("What you’ve watched"), .stats) { places.openPast() }
            if let year = Years.shared.year(of: core.account) { item(YearWords.name(year.number), .bolt) { places.openYear(year.number) } }
            item(Letterboxd.shared.profile == nil ? tr("Sign in to Letterboxd") : tr("Letterboxd"), .eye) { places.open(.letterboxd) }
            if HDRFrameCollector.shared.isWanted, core.givesSources { item("HDR training frames", .picture) { places.open(.hdrFrames) } }
        } label: {
            Portrait(size: size, disc: disc, ink: ink)
                .overlay { DownloadMark(size: size + 6, ground: theme.bar) }
                .overlay { if isCurrent { Circle().strokeBorder(ink, lineWidth: 2) } }
                .frame(minHeight: 44)
                .contentShape(Rectangle())
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        // Settings stays at the top, also when the menu opens upwards.
        .menuOrder(.fixed)
        .buttonStyle(.press)
        .task(id: Viewer(isReady: core.phase == .ready, email: core.account.email)) {
            // Not while the app starts.
            guard core.phase == .ready else { return }
            do { try await Task.sleep(for: .seconds(4)) } catch { return }
            await Years.shared.look(with: core)
        }
        .accessibilityLabel("Account and settings")
        .helped(tr("Account and settings"))
        .accessibilityAddTraits(isCurrent ? .isSelected : [])
        .accessibilityShowsLargeContentViewer { Label { Text("Account and settings") } icon: { Image("icon-user") } }
    }

    /// The system draws the menu, so its icons are plain pictures.
    private func item(_ name: String, _ icon: Icon, act: @escaping () -> Void) -> some View {
        Button(action: act) { Label { Text(name) } icon: { Image("icon-\(icon.rawValue)") } }
    }
}
