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

    /// The page of the title that has nothing to play waits.
    @Test(arguments: [false, true]) func theWayToAFirstAddonLeadsBackToTheTitle(hasTopBar: Bool) {
        let places = Places()
        places.layOut(hasTopBar: hasTopBar)
        places.pages[.home] = [.title(film)]
        places.findAddons()
        #expect(places.shopGift == .sources && places.waitingTitle == film)
        #expect(hasTopBar ? places.current == .addons && places.addons == [.shop] : places.current == .settings && places.settings == [.addons, .shop])
        places.leaveAddons()
        #expect(places.current == .home && places.path(of: .home) == [.title(film)] && places.addons.isEmpty && places.settings.isEmpty)
        // Without a title Home is where one finds something.
        places.show(.library)
        places.findAddons()
        #expect(places.waitingTitle == nil)
        places.leaveAddons()
        #expect(places.current == .home && places.isAtStart(of: .home))
    }

    @Test func theWayBackFromTheAddonsLeadsToWhereItBegan() {
        let places = Places()
        places.pages[.home] = [.title(film)]
        places.open(.addons)
        places.goBack()
        #expect(places.current == .home && places.path(of: .home) == [.title(film)])
        places.findAddons()
        places.goBack()
        #expect(places.settings == [.addons])
        places.goBack()
        #expect(places.current == .home && places.path(of: .home) == [.title(film)])
    }

    @Test func thePageOfAnAddonGoesAlongToItsNewAddress() {
        let places = Places(), new = "https://films.example/new/manifest.json"
        places.open(.addons)
        places.settings.append(.addon(address))
        places.settingUp = address
        places.addonMoved(from: address, to: new)
        #expect(places.settings == [.addons, .addon(new)] && places.settingUp == nil)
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

    @Test func aListLiesWhereItWasFoundAlsoAfterTheWayToAKey() {
        let places = Places(), list = PageStep.list(TitleList(path: "lists/1", name: "Heists"))
        places.show(.search)
        places.push(list)
        #expect(places.isOnTop(list, in: .search) && places.hasTint)
        places.open(.ratings)
        places.goBack()
        #expect(places.isOnTop(list, in: .search) && places.settings.isEmpty)
    }

    @Test func eachCallForSearchCounts() {
        let places = Places()
        places.choose(.search)
        places.choose(.search)
        #expect(places.current == .search && places.searchCalls == 2)
    }

    @Test func aSecondCallForSearchBringsTheKeyboardAgain() {
        let places = Places(), film = PageStep.title(TitleRef(type: "movie", id: "tt1", name: "Tide"))
        places.choose(.search)
        #expect(!places.searchAgain, "what was found last time is still there to look at")
        places.choose(.search)
        #expect(places.searchAgain)
        places.show(.library)
        places.pages[.search] = [film]
        places.find()
        #expect(places.isAtStart(of: .search) && places.searchAgain && places.searchCalls == 3)
    }

    @Test func searchingForSomethingShowsItsResults() {
        let places = Places()
        places.choose(.search)
        places.pages[.search] = [.title(TitleRef(type: "movie", id: "tt1", name: "Tide"))]
        places.search(for: "x")
        #expect(places.isAtStart(of: .search) && places.searchText == "x" && places.searchCalls == 1)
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

    @Test func theSameOneWithOtherSettingsTakesThePlaceOfTheOld() {
        func same(_ address: String, id: String? = "example.films", fixed: Bool = false) -> Addon {
            var one = addon()
            (one.url, one.manifestId, one.fixed) = (address, id, fixed)
            return one
        }
        let new = same("https://films.example/key/manifest.json"), old = same("https://films.example/a/manifest.json"), other = same("https://films.example/b/manifest.json")
        func check(_ found: Addon, _ own: [Addon], settingUp: String? = nil) -> AddonCheck {
            AddonCheck(self.found(.ready, found), isNonsense: false, wasAdded: false, own: own, settingUp: settingUp)
        }
        #expect(check(new, [old, other]) == .replaces(new, old: old))
        #expect(check(new, [old, other], settingUp: other.url) == .replaces(new, old: other))
        #expect(check(new, [same(old.url, id: "example.words"), same(other.url, fixed: true)]) == .found(new))
        // An older core doesn't say what it calls itself.
        #expect(check(same(new.url, id: nil), [same(old.url, id: nil)]) == .found(same(new.url, id: nil)))
    }

    @Test(arguments: [("https://films.example/logo.png", true), ("http://films.example/logo.png", false), ("https://www.stremio.com/logo.png", false),
                      ("https://images.strem.io/logo.png", false), ("https://192.168.1.4/logo.png", false), ("https://notstremio.com/logo.png", true)])
    func onlyLogosOfTheirOwnAreShown(address: String, isShown: Bool) {
        var addon = addon()
        addon.logo = URL(string: address)
        #expect((addon.shownLogo != nil) == isShown)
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

struct FirstDayTests {
    @Test(arguments: [("", nil, false, false, SignInProblem.email), ("me@example", nil, false, false, .email), ("@example.com", nil, false, false, .email),
                      ("me@example.com", nil, false, false, nil), (" me@example.com ", "right", true, true, nil), ("me@example.com", "other", true, true, .again),
                      ("me@example.com", "right", false, true, .terms)] as [(String, String?, Bool, Bool, SignInProblem?)])
    func oneProblemIsSaidAtATime(email: String, again: String?, agrees: Bool, isNew: Bool, expected: SignInProblem?) {
        #expect(SignInProblem.first(email: email, password: "right", again: again ?? "", agrees: agrees, isNew: isNew) == expected)
    }

    /// Once, after the first film, and never for someone who had PPlay before.
    @Test func theGesturesAreToldOnce() throws {
        let name = "FirstDayTests \(UUID())", defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        var turn: GesturesCard.Turn? { GesturesCard.Turn(rawValue: defaults.integer(forKey: GesturesCard.key)) }
        GesturesCard.watched(for: .seconds(500), in: defaults)
        #expect(defaults.object(forKey: GesturesCard.key) == nil, "nobody knows yet whether they are new")
        GesturesCard.begin(hasWatched: false, in: defaults)
        GesturesCard.watched(for: .seconds(119), in: defaults)
        #expect(turn == .waiting)
        GesturesCard.watched(for: .seconds(120), in: defaults)
        #expect(turn == .due)
        GesturesCard.begin(hasWatched: true, in: defaults)
        #expect(turn == .due)
        defaults.set(GesturesCard.Turn.done.rawValue, forKey: GesturesCard.key)
        GesturesCard.watched(for: .seconds(500), in: defaults)
        #expect(turn == .done)
        defaults.removeObject(forKey: GesturesCard.key)
        GesturesCard.begin(hasWatched: true, in: defaults)
        #expect(turn == .done)
    }

    @Test func aPageForTheBrowserIsNothingToPlay() {
        func sources(_ kinds: [Source.Kind]) -> Sources {
            Sources(video: "tt1", groups: [.init(id: "https://films.example/manifest.json", addon: "Films", state: .ready, items: kinds.map { Source(id: "1", kind: $0) })])
        }
        #expect(TitleSources.step(sources([.page]), best: nil, hasMuch: false) == .noAddons(hasPages: true))
        #expect(TitleSources.step(sources([]), best: nil, hasMuch: false) == .noAddons(hasPages: false))
        #expect(TitleSources.step(sources([.page]), best: nil, hasMuch: true) == .elsewhere(1))
        #expect(TitleSources.step(sources([]), best: nil, hasMuch: true) == .nothing(1))
    }

    @Test func beingToldIsOfferedForASeries() {
        #expect(ComingLine.offer(isSeries: true, wanted: [], isTold: false) == .ask)
        #expect(ComingLine.offer(isSeries: true, wanted: [.downloads], isTold: false) == .ask)
        #expect(ComingLine.offer(isSeries: true, wanted: [.episodes], isTold: true) == .told)
        #expect(ComingLine.offer(isSeries: true, wanted: [.episodes], isTold: false) == nil)
        #expect(ComingLine.offer(isSeries: false, wanted: [], isTold: false) == nil)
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

    /// Nothing changes on a tablet, a phone or a small laptop. Words grow half as much as pictures.
    @Test func everythingIsLargerInAVeryLargeWindow() {
        for (width, height) in [(1376.0, 1032.0), (1032, 1376), (1210, 834), (402, 874), (1280, 674), (800, 865), (1440, 900), (2560, 600)] {
            #expect(measures(width, height).growth == 1 && measures(width, height).letters == 1)
        }
        let large = measures(1920, 1050), huge = measures(3840, 2100), step = measures(1925, 1052)
        #expect(large.growth == 1.3 && abs(large.letters - 1.15) < 0.001 && step.growth == large.growth)
        #expect(large.poster == CGSize(width: 216, height: 324) && large.still.width == 354 && large.grid == 1920)
        #expect(huge.growth == 1.6 && huge.grid == 2400)
        // Over a film everything keeps its size.
        var film = large
        film.grows = false
        #expect(film.growth == 1 && film.poster.width == 166)
        // And more posters still fit beside each other than in a small one.
        #expect(large.column / large.poster.width > measures(1280, 800).column / measures(1280, 800).poster.width)
    }

    /// The name, Play and its source lie in the artwork of every window on its side, also a low one, and the episodes begin right below.
    @Test func aTitlesArtworkHoldsItsButtons() {
        for (width, height) in [(1280.0, 674.0), (1280, 800), (1512, 865), (1920, 1050), (1000, 600), (800, 500)] {
            let measures = measures(width, height)
            #expect(measures.hasWideHero && measures.hasTopBar && measures.titleHero >= 330)
            #expect(measures.top + measures.titleHero <= measures.pageHeight * 0.83)
        }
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

    /// Otherwise a pointer that rests near a card's edge stands beside it at once, and it goes again.
    @Test(arguments: [CGSize(width: 1400, height: 840), CGSize(width: 1920, height: 1050), CGSize(width: 2560, height: 1415)])
    func itCoversTheWholeOfAWideCard(window: CGSize) {
        let measures = Measures(window: window), still = measures.wideCard
        let card = CGRect(origin: CGPoint(x: window.width / 2, y: window.height / 2), size: still)
        let area = GlancePlace.area(over: card, in: CGRect(origin: .zero, size: window), growth: measures.growth, foot: GlancePlace.foot * measures.letters)
        #expect(area.contains(card))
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
