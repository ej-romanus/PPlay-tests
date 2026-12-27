import SwiftUI

struct SettingsPage: View {
    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(Places.self) private var places

    var body: some View {
        NamedPage(name: "Settings", goBack: { places.goBack() }) {
            Card {
                line("Account", .user, core.account.state == .signedIn ? "Signed in" : "Sign in", .account)
                Rule()
                line("Letterboxd", .eye, Letterboxd.shared.profile?.name ?? "Sign in", .letterboxd)
                Rule()
                line("Add-ons", .puzzle, "\(core.addons.count)", .addons)
            }
            Card {
                line("Appearance", .palette, look.theme().title, .appearance)
                Rule()
                line("Home", .home, "", .homeRows)
                Rule()
                line("Playback", .film, "", .playback)
                Rule()
                line("Player buttons", .grip, "", .buttons)
                Rule()
                line("Languages", .globe, "", .languages)
                Rule()
                line("Picture", .picture, "", .picture)
                Rule()
                line("Sound", .sound, "", .sound)
                Rule()
                line("Subtitles", .subs, "", .subtitles)
                Rule()
                line("Ratings", .stats, "", .ratings)
            }
            Card {
                NavigationLink(value: SettingsStep.downloads) { DownloadsLine() }.buttonStyle(.press)
                Rule()
                line("Notifications", .bell, Notices.shared.wanted.isEmpty ? "Off" : "On", .notices)
                Rule()
                line("Open a link", .link, "", .link)
                Rule()
                line("Copy your settings", .doc, "", .copy)
                Rule()
                line("This version", .info, VersionPage.number, .version)
            }
        }
    }

    private func line(_ text: String, _ icon: Icon, _ value: String, _ step: SettingsStep) -> some View {
        NavigationLink(value: step) { Line(text: text, icon: icon, value: value) }.buttonStyle(.press)
    }
}

/// Apart from the rest, because the space used changes all the time while something loads.
private struct DownloadsLine: View {
    var body: some View {
        let used = Downloads.shared.used
        Line(text: "Downloads", icon: .drop, value: used > 0 ? DownloadWords.size(used) : "")
    }
}

/// The page that a line leads to.
struct SettingsStepPage: View {
    let step: SettingsStep
    @Environment(Places.self) private var places

    var body: some View {
        let goBack = { places.goBack() }
        switch step {
        case .account: AccountPage(goBack: goBack)
        case .letterboxd: LetterboxdPage(goBack: goBack)
        case .letterboxdFilms: LetterboxdFilmsPage(goBack: goBack)
        case .addons: AddonsPage(goBack: goBack)
        case .shop: ShopPage(goBack: goBack)
        case .addon(let address): AddonPage(address: address, goBack: goBack)
        case .appearance: AppearancePage(goBack: goBack)
        case .playback: PlaybackPage(goBack: goBack)
        case .buttons: ButtonsPage(goBack: goBack)
        case .languages: LanguagesPage(goBack: goBack)
        case .picture: PicturePage(goBack: goBack)
        case .shaders: ShadersPage(goBack: goBack)
        case .sound: SoundPage(goBack: goBack)
        case .subtitles: SubtitlesPage(goBack: goBack)
        case .animeSubtitles: SubtitlesPage(isAnime: true, goBack: goBack)
        case .letters: LettersPage(goBack: goBack)
        case .animeLetters: LettersPage(isAnime: true, goBack: goBack)
        case .downloads: DownloadsPage(goBack: goBack)
        case .homeRows: HomeRowsPage(goBack: goBack)
        case .notices: NoticesPage(goBack: goBack)
        case .ratings: RatingsPage(goBack: goBack)
        case .link: OpenLinkPage(goBack: goBack)
        case .copy: CopyPage(goBack: goBack)
        case .version: VersionPage(goBack: goBack)
        case .acknowledgements: AcknowledgementsPage(goBack: goBack)
        case .licence(let licence): LicencePage(licence: licence, goBack: goBack)
        }
    }
}
