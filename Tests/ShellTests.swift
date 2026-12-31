import SwiftUI
import Testing
@testable import PPlay

@MainActor
struct PlacesTests {
    private let film = TitleRef(type: "movie", id: "tt1", name: "One"), other = TitleRef(type: "movie", id: "tt2", name: "Two")
    private let address = "https://films.example/manifest.json"

    @Test func aSecondTapGoesBackToTheStart() {
        let places = Places()
        places.pages[.home] = [.title(film), .title(other)]
        places.choose(.library)
        #expect(places.path(of: .home) == [.title(film), .title(other)])
        places.choose(.home)
        #expect(places.isOnTop(.title(other), in: .home))
        places.choose(.home)
        #expect(places.isAtStart(of: .home))
    }

    @Test func theStackLiesOnWhateverIsThere() {
        let places = Places()
        places.choose(.library)
        places.openDeck()
        places.openDeck()
        #expect(places.path(of: .library) == [.deck] && places.isOnTop(.deck, in: .library) && places.hasTint)
        places.leaveDeck()
        #expect(places.current == .home && places.path(of: .library).isEmpty)
        // Settings has no titles to put it on.
        places.show(.settings)
        places.openDeck()
        #expect(places.current == .home && places.path(of: .home) == [.deck])
        places.leaveDeck()
        #expect(places.isAtStart(of: .home))
    }

    @Test func oneMoreTapGoesToTheTop() {
        let places = Places()
        places.pages[.home] = [.title(film)]
        places.choose(.home)
        #expect(places.topCalls.isEmpty)        // that took the film's page away
        places.choose(.home)
        #expect(places.topCalls == [.home: 1])
        places.choose(.library)
        #expect(places.topCalls == [.home: 1])
    }

    @Test func aPageKnowsWhatItGrewOutOf() async throws {
        let places = Places(), origin = PageOrigin(area: CGRect(x: 10, y: 20, width: 100, height: 150), art: AnyView(Color.red), corner: 8)
        places.open(film, in: .home, from: origin)
        // The page comes once the picture has grown, or at once for someone who wants no motion.
        for _ in 0..<100 where places.path(of: .home).isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        #expect(places.path(of: .home) == [.title(film)])
        for _ in 0..<100 where Openings.shared.now != nil { try await Task.sleep(for: .milliseconds(20)) }
        #expect(places.origin(of: .home)?.area == origin.area)
        // The next one was opened from a menu.
        places.open(other, in: .home, from: nil)
        #expect(places.origin(of: .home) == nil)
        places.goBack()
        #expect(places.origin(of: .home) != nil)
        // It went with a swipe, and comes again from elsewhere.
        places.pages[.home] = []
        places.pages[.home] = [.title(film)]
        #expect(places.origin(of: .home) == nil)
    }

    /// Whoever goes back and taps the next card at once gets its page, and only once.
    @Test func aCardCanBeTappedWhileAPageStillCloses() async throws {
        let places = Places(), one = PageOrigin(area: CGRect(x: 10, y: 20, width: 100, height: 150), art: AnyView(Color.red), corner: 8)
        var two = one
        two.area.origin.x = 200
        places.open(film, in: .home, from: one)
        for _ in 0..<100 where places.path(of: .home).isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        places.goBack()
        for _ in 0..<100 where !places.path(of: .home).isEmpty { try await Task.sleep(for: .milliseconds(5)) }
        #expect(places.isAtStart(of: .home))
        places.open(other, in: .home, from: two)
        for _ in 0..<100 where places.path(of: .home).isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        #expect(places.path(of: .home) == [.title(other)] && places.origin(of: .home)?.area == two.area)
        // Nothing of the first way back ends the second way there.
        for _ in 0..<100 where Openings.shared.now != nil { try await Task.sleep(for: .milliseconds(20)) }
        #expect(places.path(of: .home) == [.title(other)] && Openings.shared.now == nil)
    }

    @Test func theQueueOpensOnceAboveTheLibrary() {
        let places = Places()
        places.openQueue()
        places.openQueue()
        #expect(places.path(of: .library) == [.queue] && places.isOnTop(.queue, in: .library))
        places.goBack()
        #expect(places.isAtStart(of: .library))
    }

    @Test func aPageOfSettingsOpensInSettings() {
        let places = Places()
        places.open(.appearance)
        #expect(places.current == .settings && places.settings == [.appearance])
    }

    @Test func onlyWhatIsInFrontIsOnScreen() {
        let places = Places()
        places.pages[.home] = [.title(film)]
        #expect(places.isOnTop(.title(film), in: .home))
        #expect(!places.isAtStart(of: .home))
        places.pages[.library] = [.title(other)]
        #expect(!places.isOnTop(.title(other), in: .library))
        places.show(.library)
        #expect(places.isOnTop(.title(other), in: .library) && !places.isOnTop(.title(film), in: .home) && places.hasTint)
        places.goBack()
        #expect(places.isAtStart(of: .library) && !places.hasTint)
        places.goBack()
        #expect(places.path(of: .home) == [.title(film)])
    }

    @Test func theAddonsStayOnScreenWhenTheBarChanges() {
        let places = Places()
        places.open(.addons)
        #expect(places.current == .settings && places.settings == [.addons])
        places.settings.append(.addon(address))
        places.layOut(hasTopBar: true)
        #expect(places.current == .addons && places.addons == [.addon(address)] && places.settings.isEmpty)
        places.layOut(hasTopBar: false)
        #expect(places.current == .settings && places.settings == [.addons, .addon(address)])
        places.layOut(hasTopBar: true)
        places.open(.addons)
        #expect(places.isAtStart(of: .addons))
    }

    @Test func aHiddenPlaceDoesNotComeForward() {
        let places = Places()
        places.open(.addons)
        places.show(.home)
        places.layOut(hasTopBar: true)
        #expect(places.current == .home && places.settings.isEmpty)
    }

    @Test func theBarsHaveTheirPlaces() {
        #expect(Place.inBottomBar == [.home, .search, .calendar, .library])
        #expect(TopChoice.all == [.place(.search), .place(.home), .only(.series), .only(.films), .place(.discover), .place(.library), .place(.calendar)])
    }

    @Test func seriesAloneArePartOfHome() {
        let places = Places()
        #expect(places.topChoice == .place(.home))
        places.pages[.home] = [.title(film)]
        places.choose(TopChoice.only(.series))
        #expect(places.current == .home && places.only == .series && places.isAtStart(of: .home) && places.topChoice == .only(.series))
        // A second tap goes back to its first page, as at every place.
        places.pages[.home] = [.title(film)]
        places.choose(TopChoice.only(.series))
        #expect(places.only == .series && places.isAtStart(of: .home))
        places.choose(TopChoice.place(.library))
        #expect(places.topChoice == .place(.library))
        // At the bottom, Home is as it was left. At the top it means everything.
        places.choose(Place.home)
        #expect(places.only == .series)
        places.choose(TopChoice.place(.home))
        #expect(places.only == nil && places.current == .home)
    }

    @Test func discoverStaysOnScreenWhenTheBarChanges() {
        let places = Places()
        places.openDiscover("popular")
        #expect(places.current == .search && places.isOnTop(.discover(choice: "popular"), in: .search))
        places.pages[.search]?.append(.title(film))
        places.chosen[.search] = .discover(choice: "horror")
        places.layOut(hasTopBar: true)
        #expect(places.current == .discover && places.discoverStart.choice == "horror" && places.path(of: .discover) == [.title(film)])
        #expect(places.path(of: .search).isEmpty)
        let start = places.discoverStart
        places.chosen[.discover] = .discover(choice: "drama")
        places.goBack()
        #expect(places.isAtStart(of: .discover))
        places.layOut(hasTopBar: false)
        #expect(places.current == .search && places.path(of: .search) == [.discover(choice: "drama")])
        // The page is made anew, also for the same choice.
        places.layOut(hasTopBar: true)
        #expect(places.discoverStart.choice == "drama" && places.discoverStart != start)
    }

    @Test func aRowsListStaysInItsPlace() {
        let places = Places()
        let list = PageStep.discover(choice: "popular")
        places.pages[.home] = [list]
        places.layOut(hasTopBar: true)
        #expect(places.current == .home && places.isOnTop(list, in: .home) && places.holdsDiscover(.home) && !places.hasTint)
        places.pages[.home]?.append(.title(film))
        #expect(places.hasTint && places.holdsDiscover(.home))
        places.goBack()
        places.goBack()
        #expect(places.isAtStart(of: .home) && !places.holdsDiscover(.home) && places.hasTint)
    }

    @Test func theWayBackFromTheDownloadsLeadsToWhereItBegan() {
        let places = Places()
        places.open(.downloads)
        places.goBack()
        #expect(places.current == .home && places.settings.isEmpty)
    }

    @Test func settingsLeadsBackToWhereItWasOpened() {
        let places = Places()
        places.show(.library)
        places.choose(.settings)
        #expect(places.isAtStart(of: .settings))
        places.settings.append(.appearance)
        places.goBack()
        #expect(places.current == .settings && places.settings.isEmpty)
        places.goBack()
        #expect(places.current == .library)
    }

    @Test func settingsNeverLeadsBackToAPlaceThatIsGone() {
        let places = Places()
        places.layOut(hasTopBar: true)
        places.show(.discover)
        places.choose(.settings)
        places.layOut(hasTopBar: false)
        places.goBack()
        #expect(places.current == .home)
    }

    @Test func theWayBackFromLetterboxdLeadsToWhereItBegan() {
        let places = Places()
        places.show(.calendar)
        places.open(.letterboxd)
        places.goBack()
        #expect(places.current == .calendar && places.settings.isEmpty)
    }

    @Test func eachCallForSearchCounts() {
        let places = Places()
        places.choose(.search)
        places.choose(.search)
        #expect(places.current == .search && places.searchCalls == 2)
    }
}

struct AddonCheckTests {
    private func addon(mustConfigure: Bool = false, gives: [Addon.Gift] = [.rows, .sources]) -> Addon {
        Addon(url: "https://films.example/key/manifest.json", name: "Films", version: "1.0.0", types: ["movie", "series"], fixed: false,
              configurable: mustConfigure, mustConfigure: mustConfigure, gives: gives)
    }

    @Test(arguments: [("https://films.example/key/manifest.json", true), ("https://watchhub.strem.io/manifest.json", false),
                      ("https://caching.stremio.net/publicdomainmovies.now.sh/manifest.json", false), ("http://127.0.0.1:11470/local-addon/manifest.json", false)])
    func whatEveryoneBeginsWithIsNotMuchToPlay(address: String, isMuch: Bool) {
        var addon = addon(gives: [.sources])
        addon.url = address
        #expect(addon.hasMuchToPlay == isMuch)
        addon.gives = [.subtitles]
        #expect(!addon.hasMuchToPlay)
    }

    private func found(_ state: LoadState, _ addon: Addon? = nil, problem: String? = nil, installed: Bool = false) -> AddonFound {
        AddonFound(url: "https://films.example/key/manifest.json", state: state, problem: problem, addon: addon, installed: installed)
    }

    private func check(_ found: AddonFound?, isNonsense: Bool = false, wasAdded: Bool = false) -> AddonCheck {
        AddonCheck(found, isNonsense: isNonsense, wasAdded: wasAdded)
    }

    @Test func tellsWhatIsThere() {
        #expect(check(nil) == .typing)
        #expect(check(nil, isNonsense: true) == .nonsense)
        #expect(check(found(.loading)) == .looking)
        #expect(check(found(.ready, addon())) == .found(addon()))
        #expect(check(found(.ready, addon(mustConfigure: true))) == .needsSetup(addon(mustConfigure: true)))
        #expect(check(found(.ready, addon(), installed: true)) == .here(addon()))
        #expect(check(found(.ready, addon(), installed: true), wasAdded: true) == .added(addon()))
        #expect(check(found(.ready, addon()), wasAdded: true) == .found(addon()))
    }

    @Test(arguments: [("The answer makes no sense", AddonCheck.notAddon), ("The server answered 404", .notAddon),
                      ("The server answered 503", .silent), ("The request timed out.", .silent)])
    func tellsAPageFromSilence(_ problem: String, _ expected: AddonCheck) {
        #expect(check(found(.failed, problem: problem)) == expected)
    }

    @Test func saysWhatAnAddonGives() {
        #expect(addon().givesText == "Rows and sources")
        #expect(addon(gives: [.details]).givesText == "Titles, artwork and episodes")
        #expect(addon(gives: [.rows, .details, .subtitles]).givesText == "Rows, details and subtitles")
        #expect(addon(gives: []).givesText.isEmpty)
        #expect(addon().settings?.absoluteString == "https://films.example/key/configure")
    }

    @Test func findsAnAddonInAList() {
        func item(_ name: String, _ about: String?, _ gives: [Addon.Gift]) -> Shop.Item {
            var one = addon(gives: gives)
            (one.url, one.name, one.description) = ("https://\(name).example/manifest.json", name, about)
            return Shop.Item(addon: one, installed: false)
        }
        let shop = Shop(lists: [], state: .ready, items: [
            item("Mirror", "Copies of old films", [.sources]), item("Films", nil, [.rows, .sources]), item("Words", "Subtitles for Films", [.subtitles]),
        ])
        #expect(shop.gifts == [.rows, .sources, .subtitles])
        #expect(shop.items(matching: " ", giving: nil).map(\.addon.name) == ["Mirror", "Films", "Words"])
        #expect(shop.items(matching: "films", giving: nil).map(\.addon.name) == ["Films", "Mirror", "Words"])
        #expect(shop.items(matching: "FILMS sub", giving: nil).map(\.addon.name) == ["Words"])
        #expect(shop.items(matching: "films", giving: .sources).map(\.addon.name) == ["Films", "Mirror"])
        #expect(shop.items(matching: "nothing", giving: nil).isEmpty)
        #expect(Shop.name(of: .init(id: "1", name: "community", selected: true)) == "Community")
    }

    @Test func namesTypes() {
        #expect(TypeName.list(["movie", "series"]) == "Films and series")
        #expect(TypeName.list(["series", "tv", "podcast"]) == "Series, TV and Podcast")
        #expect(TypeName.of("anime") == "Anime")
    }
}

struct PosterGridTests {
    /// The design's own two, and the narrowest phone.
    @Test(arguments: [(350.0, 10.0, true, 3, 110.0), (892, 10, false, 5, 170), (280, 12, true, 3, 85)])
    func fits(_ width: Double, _ gap: Double, _ isPhone: Bool, _ columns: Int, _ side: Double) {
        let grid = PosterGrid(width: width, gap: gap, isPhone: isPhone)
        #expect(grid.columns == columns)
        #expect(Double(grid.poster.width) == side)
        #expect(grid.gap >= gap && abs(side * Double(columns) + grid.gap * Double(columns - 1) - width) < 0.001)
    }

    @Test func largerPostersAreFewer() {
        let counts = PosterSize.allCases.map { PosterGrid(width: 1126, gap: 8, isPhone: false, scale: $0.scale).columns }
        #expect(counts == counts.sorted(by: >) && Set(counts).count == 3)
        #expect(PosterGrid(width: 350, gap: 8, isPhone: true, scale: PosterSize.larger.scale).columns == 2)
        let measures = Measures()
        #expect(measures.with(.usual) == measures && measures.poster == CGSize(width: 116, height: 174))
        #expect(measures.with(.larger).poster.width > 116 && measures.with(.smaller).poster.width < 116)
    }

    @Test func neverIsNothing() { #expect(PosterGrid(width: -20, gap: 10, isPhone: true).poster.width == 1) }
}

struct MeasuresTests {
    private func measures(_ width: Double, _ height: Double, clock: Double = 24) -> Measures {
        Measures(window: CGSize(width: width, height: height), safe: .init(top: clock, leading: 0, bottom: 20, trailing: 0))
    }

    @Test func thePlacesStandAtTheTopWhereThereIsRoom() {
        for (width, height) in [(1210.0, 834.0), (834, 1210), (1376, 1032), (744, 1133), (720, 480)] { #expect(measures(width, height).hasTopBar) }
        // An iPhone either way up, and an iPad's narrow window.
        for (width, height) in [(402.0, 874.0), (956, 440), (440, 956), (390, 1194)] { #expect(!measures(width, height).hasTopBar) }
    }

    /// The bar at the top stands beside the window's buttons. Without it the page begins below them.
    @Test func aNarrowWindowBeginsBelowItsButtons() {
        var narrow = measures(375, 1000), wide = measures(1000, 800), whole = measures(375, 1000)
        narrow.makeRoom(for: CGSize(width: 70, height: 60))
        #expect(narrow.top == 60 && narrow.buttons == 36)
        wide.makeRoom(for: CGSize(width: 70, height: 60))
        #expect(wide.safe.top == 24 && wide.buttons == 0)
        whole.makeRoom(for: .zero)
        #expect(whole.top == 24 && whole.buttons == 0)
    }

    @Test func aFeaturedCardLeavesTheFirstRowInSight() {
        for (width, height) in [(1210.0, 834.0), (834, 1210), (1376, 1032), (1032, 1376), (1133, 744), (744, 1133)] {
            let measures = measures(width, height)
            #expect(measures.pageHeight - measures.top - measures.homeHero >= 190)
            #expect(measures.homeHero >= 440)
        }
    }

    /// What was being watched can be read on a page that was just opened, and how much of it is left.
    @Test func aFeaturedCardLeavesTheNamesOfTheFirstRowInSight() {
        for (width, height) in [(1210.0, 834.0), (1180, 820), (1376, 1032), (1440, 900)] {
            let measures = measures(width, height), hero = measures.homeHero(aboveRow: true)
            #expect(measures.top + hero + 26 + 247 <= measures.pageHeight && hero >= 420)
        }
        // An iPad mini has no room for all of it, and nothing changes where the card is upright, on an iPhone or without such a row.
        #expect(measures(1133, 744).homeHero(aboveRow: true) == 420)
        for (width, height) in [(834.0, 1210.0), (402, 874), (956, 440)] { #expect(measures(width, height).homeHero(aboveRow: true) == measures(width, height).homeHero) }
        #expect(measures(1210, 834).homeHero(aboveRow: false) == measures(1210, 834).homeHero)
    }

    /// Its words are in the middle on an upright iPhone, and beside the picture's subject everywhere else.
    @Test func homesCardFitsEveryWindow() {
        for (width, height) in [(320.0, 568.0), (393, 852), (440, 956), (375, 1000)] {
            let measures = measures(width, height)
            #expect(measures.isHomeCardTall && measures.homeCard == measures.column && measures.homeHero <= height * 0.6)
        }
        let aside = measures(852, 393)
        #expect(!aside.isHomeCardTall && aside.homeCard == aside.column && aside.homeHero < 300)
    }
}

struct LeanTests {
    @Test func aCardLeansWithTheHandAndComesToRest() {
        var lean = Lean()
        #expect(!lean.feel(x: 0, y: -0.7) && lean.across == 0)        // however it is held at first
        for _ in 0..<10 { _ = lean.feel(x: 0.4, y: -0.7) }
        #expect(lean.across > 2 && lean.across < Lean.most && abs(lean.along) < 0.2)
        for _ in 0..<400 { _ = lean.feel(x: 0.4, y: -0.7) }
        #expect(lean.across == 0)         // that is the usual way now
        for _ in 0..<50 { _ = lean.feel(x: -1, y: 1) }
        #expect(abs(lean.across) <= Lean.most && abs(lean.along) <= Lean.most)
    }
}

/// Where the larger card goes when a pointer rests on a poster.
struct GlancePlaceTests {
    private let room = CGRect(x: 0, y: 80, width: 1200, height: 740)

    @Test func itLiesOverTheMiddleOfItsCard() {
        let card = CGRect(x: 500, y: 400, width: 160, height: 240), area = GlancePlace.area(over: card, in: room)
        #expect(abs(area.midX - card.midX) <= 1 && abs(area.midY - card.midY) <= 1)
        #expect(area.width > card.width && area.width <= 420)
    }

    @Test(arguments: [CGPoint(x: -60, y: 60), CGPoint(x: 1150, y: 760), CGPoint(x: 20, y: 700), CGPoint(x: 1100, y: 82)])
    func itStaysInTheWindowAndBelowTheBar(corner: CGPoint) {
        let area = GlancePlace.area(over: CGRect(origin: corner, size: CGSize(width: 160, height: 240)), in: room)
        #expect(room.insetBy(dx: GlancePlace.edge - 1, dy: GlancePlace.edge - 1).contains(area))
    }

    @Test func aSmallWindowKeepsItsTop() {
        let low = CGRect(x: 0, y: 60, width: 330, height: 200), area = GlancePlace.area(over: CGRect(x: 10, y: 100, width: 100, height: 150), in: low)
        #expect(area.minY == low.minY + GlancePlace.edge && area.width <= low.width)
    }
}

struct TitleLettersTests {
    @Test(arguments: Theme.Name.allCases) @MainActor func theSystemsLettersTakeOverWhereAThemeHasNone(name: Theme.Name) {
        Lettering.load(name)
        let theme = Theme(name)
        for text in ["Library", "Bibliothèque", "Kütüphane", "Your 2026", "WALL·E", "1917", ""] { #expect(Lettering.substitute(for: text, 38, theme) == nil, "\(text)") }
        for text in ["ライブラリ", "보관함", "资料库"] { #expect(Lettering.substitute(for: text, 38, theme) != nil, "\(text)") }
        // Only Blackout's title font has Cyrillic letters.
        #expect((Lettering.substitute(for: "Медиатека", 38, theme) == nil) == (name == .blackout))
    }
}
