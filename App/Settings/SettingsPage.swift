import SwiftUI

struct SettingsPage: View {
    @Environment(Core.self) private var core
    @Environment(Look.self) private var look
    @Environment(Places.self) private var places
    @Environment(\.measures) private var measures
    @State private var text = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        NamedPage(name: tr("Settings"), goBack: { places.goBack() }) {
            SearchField(text: $text, isFocused: $isFocused, prompt: tr("Find a setting"), label: tr("Find a setting")) { isFocused = false }
                .padding(.horizontal, measures.margin)
            if text.allSatisfy(\.isWhitespace) { everything } else { found }
        }
        .scrollDismissesKeyboard(.immediately)
    }

    @ViewBuilder private var found: some View {
        let entries = SettingsFinder.find(text, showsTool: HDRFrameCollector.shared.isShown)
        if entries.isEmpty {
            Notice(icon: .search, title: tr("No such setting"), text: tr("Try another word for it, such as “intro” or “captions”.")) {}
                .padding(.horizontal, 24).padding(.top, 30)
        } else {
            Card {
                ForEach(entries) { entry in
                    let page = SettingsFinder.page(entry.step)
                    line(entry.name, page.icon, page.name == entry.name ? "" : page.name, entry.step)
                    if entry.id != entries.last?.id { Rule() }
                }
            }
        }
    }

    private var everything: some View {
        VStack(alignment: .leading, spacing: 28) {
            HomeSection(name: tr("You")) {
                Card {
                    line(tr("Account"), .user, core.account.state == .signedIn ? tr("Signed in") : tr("Sign in"), .account)
                    Rule()
                    line("Letterboxd", .eye, Letterboxd.shared.profile?.name ?? tr("Sign in"), .letterboxd)
                    Rule()
                    line(tr("Add-ons"), .puzzle, core.givesSources ? "\(core.addons.count)" : "", .addons,
                         note: core.givesSources ? tr("Where films and series come from") : tr("Add one to play films and series"))
                }
            }
            HomeSection(name: tr("Watching")) {
                Card {
                    line(tr("Playback"), .film, "", .playback, note: tr("Skipping, next episode, quality"))
                    Rule()
                    line(tr("Languages"), .globe, "", .languages, note: tr("What you hear and read"))
                    Rule()
                    line(tr("Subtitles"), .subs, "", .subtitles, note: tr("Size, place, letters and timing"))
                    Rule()
                    line(tr("Picture"), .picture, "", .picture, note: tr("Sharper films, HDR, black bars"))
                    Rule()
                    line(tr("Sound"), .sound, "", .sound, note: tr("Louder, in time, spatial audio"))
                    Rule()
                    line(tr("Player buttons"), .grip, "", .buttons, note: tr("Which ones, and in what order"))
                }
            }
            HomeSection(name: tr("How PPlay looks")) {
                Card {
                    line(tr("Appearance"), .palette, look.theme().title, .appearance, note: tr("Theme, posters, app icon"))
                    Rule()
                    line(tr("Home"), .home, "", .homeRows, note: tr("Its rows, and what leads them"))
                    Rule()
                    line(tr("Ratings"), .stats, "", .ratings, note: tr("Scores from more sites"))
                }
            }
            HomeSection(name: tr("This device")) {
                Card {
                    NavigationLink(value: SettingsStep.downloads) { DownloadsLine() }.buttonStyle(.press)
                    Rule()
                    line(tr("Notifications"), .bell, Notices.shared.wanted.isEmpty ? tr("Off") : tr("On"), .notices, note: tr("New episodes and finished downloads"))
                    Rule()
                    line(tr("Widgets and Spotlight"), .rows, "", .widgets,
                         note: Device.isMac ? tr("On the desktop and in the system’s search") : tr("On the Home Screen and in the system’s search"))
                    Rule()
                    line(tr("Open a link or file"), .link, "", .link, note: tr("A web address, a magnet link or a film of yours"))
                    Rule()
                    line(tr("Copy your settings"), .doc, "", .copy, note: tr("To another device"))
                }
            }
            HomeSection(name: tr("Help")) {
                Card {
                    line(tr("Tips"), .bolt, "", .tips, note: tr("What touches and searches can do"))
                    Rule()
                    line(tr("Share PPlay"), .send, "", .share, note: tr("With your add-ons, for a friend"))
                    Rule()
                    line(tr("This version"), .info, VersionPage.number, .version)
                }
            }
        }
    }

    private func line(_ text: String, _ icon: Icon, _ value: String, _ step: SettingsStep, note: String = "") -> some View {
        NavigationLink(value: step) { Line(text: text, icon: icon, value: value, note: note) }.buttonStyle(.press)
    }
}

/// Apart from the rest, because the space used changes all the time while something loads.
private struct DownloadsLine: View {
    var body: some View {
        let used = Downloads.shared.used
        Line(text: tr("Downloads"), icon: .drop, value: used > 0 ? DownloadWords.size(used) : "")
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
        case .hdrFrames: HDRFramesPage(goBack: goBack)
        case .sound: SoundPage(goBack: goBack)
        case .subtitles: SubtitlesPage(goBack: goBack)
        case .animeSubtitles: SubtitlesPage(isAnime: true, goBack: goBack)
        case .letters: LettersPage(goBack: goBack)
        case .animeLetters: LettersPage(isAnime: true, goBack: goBack)
        case .downloads: DownloadsPage(goBack: goBack)
        case .homeRows: HomeRowsPage(goBack: goBack)
        case .widgets: WidgetsPage(goBack: goBack)
        case .notices: NoticesPage(goBack: goBack)
        case .ratings: RatingsPage(goBack: goBack)
        case .link: OpenLinkPage(goBack: goBack)
        case .share: SharePage(goBack: goBack)
        case .copy: CopyPage(goBack: goBack)
        case .tips: TipsPage(goBack: goBack)
        case .version: VersionPage(goBack: goBack)
        case .acknowledgements: AcknowledgementsPage(goBack: goBack)
        case .licence(let licence): LicencePage(licence: licence, goBack: goBack)
        }
    }
}
