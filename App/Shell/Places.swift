import Foundation
import Observation

/// Where the bar at the top or at the bottom leads.
enum Place: String, CaseIterable, Identifiable {
    case home, search, discover, library, calendar, addons, settings

    var id: Self { self }

    /// There is less room at the bottom. The lists of Discover are reached from Search and Home, the settings from the viewer's
    /// picture on Home, and the add-ons are a page of Settings.
    static let inBottomBar: [Place] = [.home, .search, .calendar, .library]
}

/// What the bar at the top offers: a place, or films or series alone on Home.
enum TopChoice: Hashable {
    case place(Place), only(HomeKind)

    /// The add-ons and the settings are in the menu beside these.
    static let all: [TopChoice] = [.place(.search), .place(.home), .only(.series), .only(.films), .place(.discover), .place(.library), .place(.calendar)]
}

/// A page on top of a place's first one, wherever there are titles.
enum PageStep: Hashable {
    case title(TitleRef)
    /// A list of an add-on, by the id of its row or of a choice. `nil` for the first there is.
    case discover(choice: String?)
    /// What the viewer has watched.
    case past
    /// One year of that.
    case year(Int)
    /// "What shall I watch?", one title after the other.
    case deck
    /// The films they have lined up.
    case queue
    /// What someone played in and made.
    case person(Person)
    /// A public list of films and series.
    case list(TitleList)
}

/// A page of Settings or of an add-on.
enum SettingsStep: Hashable {
    case account, letterboxd, letterboxdFilms, addons, shop, appearance, playback, buttons, languages, picture, shaders, hdrFrames, sound, subtitles, animeSubtitles, letters, animeLetters, downloads, homeRows, widgets, notices, share, ratings, link, copy, tips, version, acknowledgements
    /// By its address.
    case addon(String)
    case licence(Licence)
}

/// The notice of one piece of open-source software.
struct Licence: Identifiable, Hashable {
    let id: Int
    var name: String
    var text: String
}

/// Which page is on screen, and how each place was left. Main thread only.
@MainActor @Observable
final class Places {
    /// The first page of Discover is made anew for each of these.
    struct DiscoverStart: Equatable {
        let id = UUID()
        var choice: String?
    }

    private(set) var current = Place.home
    /// Home shows films or series alone.
    private(set) var only: HomeKind?
    private(set) var hasTopBar = false

    /// What lies on the first page of the places with titles.
    var pages: [Place: [PageStep]] = [:] {
        didSet {
            dropOrigins()
            Glances.shared.close()
        }
    }
    /// What the titles' pages grew out of, by how many pages lie below them.
    @ObservationIgnored private var origins: [Place: [Int: PageOrigin]] = [:]
    var addons: [SettingsStep] = []
    var settings: [SettingsStep] = []

    private(set) var discoverStart = DiscoverStart()
    /// The list that was last chosen on a place's page of Discover.
    @ObservationIgnored var chosen: [Place: PageStep] = [:]
    /// All the choices that led to the last one, by that one.
    @ObservationIgnored var trails: [String: [String]] = [:]
    /// The page that the core's one open list is for.
    var discoverOwner: UUID?

    /// Grows each time a place is tapped whose first page is there already. That then goes back to its top.
    private(set) var topCalls: [Place: Int] = [:]
    /// Grows each time the viewer asks for Search, which then brings up the keyboard.
    private(set) var searchCalls = 0
    /// The last of them came from someone who was there already, or who wants the field whatever stands in it.
    private(set) var searchAgain = false
    /// To search for at once. The page puts it into its field.
    var searchText: String?

    /// The sheet that adds an add-on.
    var addsAddon = false
    /// What it looks at right away. The sheet takes it.
    var addonLink: String?
    /// What the lists of add-ons are to show at first. Their page takes it.
    var shopGift: Addon.Gift?
    /// The add-on whose settings were opened last, by its address. The link that comes back takes its place.
    var settingUp: String?
    /// A link from outside that can't be opened. Its page puts it into the field, where the note under it says why.
    var badLink: String?
    /// Where the way to the account, to Letterboxd, to the ratings, to the add-ons, to the downloads or to one of the pages that Home's cards lead to began, to go back there from it.
    private(set) var cameFrom: Place?
    /// The place before Settings. The bar at the bottom doesn't have Settings, so its first page leads back there.
    private var beforeSettings = Place.home

    func path(of place: Place) -> [PageStep] { pages[place] ?? [] }

    // MARK: Going somewhere

    /// The place was tapped. A second tap goes back to its first page, and a third to that page's top.
    func choose(_ place: Place) {
        cameFrom = nil
        if place == .search { (searchCalls, searchAgain) = (searchCalls + 1, isAtStart(of: .search)) }
        if place != current { return show(place) }
        if isAtStart(of: place) { topCalls[place, default: 0] += 1 } else { goToStart() }
    }

    /// The field of Search, ready for other words, from wherever the viewer is.
    func find() {
        cameFrom = nil
        pages[.search] = []
        (searchCalls, searchAgain) = (searchCalls + 1, true)
        topCalls[.search, default: 0] += 1
        show(.search)
    }

    /// The results for this, and not what was left open in Search.
    func search(for text: String) {
        cameFrom = nil
        pages[.search] = []
        searchText = text
        show(.search)
    }

    /// Home with films or series alone, or with everything. Whatever lay on it goes.
    func choose(only kind: HomeKind?) {
        cameFrom = nil
        pages[.home] = []
        only = kind
        show(.home)
    }

    /// At the top, Home stands beside films and series, so it always means everything. At another place it is still as it was left.
    func choose(_ choice: TopChoice) {
        switch choice {
        case .place(.home): if only == nil { choose(.home) } else { choose(only: nil) }
        case .place(let place): choose(place)
        case .only(let kind): if only == kind { choose(.home) } else { choose(only: kind) }
        }
    }

    var topChoice: TopChoice { current == .home ? only.map(TopChoice.only) ?? .place(.home) : .place(current) }

    func show(_ place: Place) {
        if place == .settings, current != .settings { beforeSettings = current }
        current = place
        Glances.shared.close()
    }

    func open(_ step: SettingsStep) {
        if step == .addons, current == .addons { return goToStart() }
        cameFrom = [.account, .letterboxd, .ratings, .addons, .downloads, .hdrFrames, .notices, .tips, .version].contains(step) && current != .settings ? current : nil
        if step == .addons, hasTopBar {
            addons = []
            show(.addons)
        } else {
            settings = [step]
            show(.settings)
        }
    }

    /// To the lists of add-ons, for someone who has none that plays much. The viewer's own are on the way back.
    func findAddons() {
        shopGift = .sources
        if ![.addons, .settings].contains(current) { cameFrom = current }
        if hasTopBar {
            addons = [.shop]
            show(.addons)
        } else {
            settings = [.addons, .shop]
            show(.settings)
        }
    }

    /// The title whose page the way to the add-ons began at, or that lies below the sheet.
    var waitingTitle: TitleRef? {
        guard let place = cameFrom ?? ([.addons, .settings].contains(current) ? nil : current),
              case .title(let title) = path(of: place).last, !title.name.isEmpty else { return nil }
        return title
    }

    /// There is something to play now: back to the title that waited for it, or to Home.
    func leaveAddons() {
        let place = waitingTitle == nil ? nil : cameFrom ?? current
        addons = []
        settings = []
        guard let place else { return choose(only: nil) }
        cameFrom = nil
        show(place)
    }

    /// An add-on took the place of the same one with other settings, whose page may be open.
    func addonMoved(from old: String, to new: String) {
        let moved = { (step: SettingsStep) -> SettingsStep in step == .addon(old) ? .addon(new) : step }
        if addons.contains(.addon(old)) { addons = addons.map(moved) }
        if settings.contains(.addon(old)) { settings = settings.map(moved) }
        settingUp = nil
    }

    /// Opens a title's page out of the picture that was tapped.
    func open(_ title: TitleRef, in place: Place, from origin: PageOrigin?, stays: Bool = false) {
        let step = PageStep.title(title), depth = path(of: place).count
        guard var origin else { return pages[place, default: []].append(step) }
        #if os(iOS)
        // While another page still shrinks, the window has that on it. What is below was seen before that one opened.
        if let last = Openings.shared.now, last.isLeaving { origin.before = last.origin.before } else { origin.before = StillPicture.ofWindow() }
        #endif
        Openings.shared.open(from: origin, stays: stays) { [self, origin] in
            // Something else came in between, such as a link from outside.
            guard path(of: place).count == depth else { return }
            pages[place, default: []].append(step)
            origins[place, default: [:]][depth] = origin
        }
    }

    /// The page on top goes back into this, if it is still where it was.
    func origin(of place: Place) -> PageOrigin? { path(of: place).isEmpty ? nil : origins[place]?[path(of: place).count - 1] }

    func forgetOrigins() { origins = [:] }

    /// Those of pages that are gone.
    private func dropOrigins() {
        for (place, known) in origins { origins[place] = known.filter { $0.key < path(of: place).count } }
    }

    /// Opens a title's page from outside the app.
    func open(_ title: TitleRef) {
        cameFrom = nil
        if path(of: .home).last != .title(title) { pages[.home, default: []].append(.title(title)) }
        show(.home)
    }

    /// Opens a list where Discover is in this window.
    func openDiscover(_ choice: String? = nil) {
        if hasTopBar { startDiscover(.discover(choice: choice), []) } else { pages[.search] = [.discover(choice: choice)] }
        show(hasTopBar ? .discover : .search)
    }

    /// Opens what the viewer has watched, above their library.
    func openPast() {
        if path(of: .library).last != .past { pages[.library, default: []].append(.past) }
        show(.library)
    }

    /// Opens the year above what else the viewer has watched.
    func openYear(_ year: Int) {
        if path(of: .library).last != .year(year) { pages[.library, default: []].append(.year(year)) }
        show(.library)
    }

    /// Opens the stack of titles above what is there, or above Home from a place without titles.
    func openDeck() {
        let place = [.addons, .settings].contains(current) ? Place.home : current
        if path(of: place).last != .deck { pages[place, default: []].append(.deck) }
        if place != current { show(place) }
    }

    /// From there to Home, wherever it was opened.
    func leaveDeck() {
        if path(of: current).last == .deck { _ = pages[current]?.popLast() }
        pages[.home] = []
        show(.home)
    }

    /// Opens the films that are lined up, above the library too.
    func openQueue() {
        if path(of: .library).last != .queue { pages[.library, default: []].append(.queue) }
        show(.library)
    }

    /// Opens someone's page above the title they are in.
    func open(_ person: Person) { pages[current, default: []].append(.person(person)) }

    /// Lays a page above what is there.
    func push(_ step: PageStep) { pages[current, default: []].append(step) }

    func goBack() { goBack(from: nil) }

    /// - Parameter pulled: where a finger let go of the page on top.
    func goBack(from pulled: PulledPage?) {
        switch current {
        case .home, .search, .discover, .library, .calendar:
            let place = current, depth = path(of: place).count
            guard let origin = origin(of: place) else { _ = pages[place]?.popLast(); return }
            #if os(iOS)
            // The page itself shrinks, with its words, rather than an empty one in its colour.
            let pulled = pulled ?? Pulls.shared.still()
            #endif
            Openings.shared.close(into: origin, from: pulled) { [self] in if path(of: place).count == depth { _ = pages[place]?.popLast() } }
        case .addons: _ = addons.popLast()
        case .settings:
            if settings.isEmpty { return leaveSettings() }
            _ = settings.popLast()
            if settings.isEmpty, let place = cameFrom {
                cameFrom = nil
                show(place)
            }
        }
    }

    private func leaveSettings() {
        cameFrom = nil
        // The bar may have moved in the meantime, and these two are only places beside the one at the top.
        show(!hasTopBar && [.addons, .discover].contains(beforeSettings) ? .home : beforeSettings)
    }

    private func goToStart() {
        switch current {
        case .home, .search, .discover, .library, .calendar: pages[current] = []
        case .addons: addons = []
        case .settings: settings = []
        }
    }

    /// The bar went to the top or to the bottom. Whoever is at the add-ons or at Discover stays there.
    func layOut(hasTopBar: Bool) {
        guard hasTopBar != self.hasTopBar else { return }
        self.hasTopBar = hasTopBar
        if hasTopBar {
            if settings.first == .addons {
                addons = Array(settings.dropFirst())
                settings = []
                if current == .settings { show(.addons) }
            }
            if let first = path(of: .search).first, case .discover = first {
                startDiscover(chosen[.search] ?? first, Array(path(of: .search).dropFirst()))
                pages[.search] = []
                if current == .search { show(.discover) }
            }
        } else if current == .addons {
            settings = [.addons] + addons
            addons = []
            show(.settings)
        } else if current == .discover {
            pages[.search] = [chosen[.discover] ?? .discover(choice: discoverStart.choice)] + path(of: .discover)
            chosen[.search] = chosen[.discover]
            pages[.discover] = []
            show(.search)
        }
    }

    private func startDiscover(_ step: PageStep, _ above: [PageStep]) {
        guard case .discover(let choice) = step else { return }
        discoverStart = DiscoverStart(choice: choice)
        chosen[.discover] = step
        pages[.discover] = above
    }

    func addAddon(_ link: String? = nil) {
        addonLink = link
        addsAddon = true
    }

    // MARK: What is on screen

    func isAtStart(of place: Place) -> Bool {
        guard place == current else { return false }
        return switch place {
        case .home, .search, .discover, .library, .calendar: path(of: place).isEmpty
        case .addons: addons.isEmpty
        case .settings: settings.isEmpty
        }
    }

    func isOnTop(_ step: PageStep, in place: Place) -> Bool { place == current && path(of: place).last == step }

    /// The core has one title open. A title's page needs it for its own.
    func leavesCore(to title: String) -> Bool {
        if case .title(let top) = path(of: current).last { top.id == title } else { true }
    }

    /// A page of Discover lies in this place, maybe under others.
    func holdsDiscover(_ place: Place) -> Bool {
        if place == .discover { return !path(of: place).isEmpty }
        return path(of: place).contains { if case .discover = $0 { true } else { false } }
    }

    /// Home, a title, a year, the stack of titles, a person and a list have a colour of their own.
    var hasTint: Bool {
        guard let top = path(of: current).last else { return current == .home }
        return switch top {
        case .title, .person, .year, .deck, .list: true
        default: false
        }
    }
}
