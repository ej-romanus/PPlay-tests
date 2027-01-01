import CoreGraphics
import Foundation
import ImageIO
import SwiftUI
import Testing
import UniformTypeIdentifiers
import WidgetKit
@testable import PPlay

@MainActor struct WidgetTests {
    private static let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/London")!
        return calendar
    }()

    /// A day of January 2027. The 4th is a Monday.
    private func day(_ number: Int, hour: Int = 0) -> Date { Self.calendar.date(from: DateComponents(year: 2027, month: 1, day: number, hour: hour))! }

    private func kept(_ id: String, progress: Double = 0.4, background: String? = nil) -> HomeKept {
        let title = KeptTitle(id: id, type: "movie", name: "Film \(id)", poster: URL(string: "https://films.example/\(id).jpg"), shape: .poster, progress: progress, left: 1800,
                              watched: false, newEpisodes: 0)
        return HomeKept(title: title, about: background.map { About(id: id, type: "movie", state: .ready, background: URL(string: $0), inLibrary: false) })
    }

    private func episode(_ series: String, _ number: Int, on day: Date) -> CalendarMonth.Coming {
        CalendarMonth.Coming(id: "\(series):2:\(number)", title: series, type: "series", name: "Series \(series)", poster: URL(string: "https://films.example/\(series).jpg"),
                             season: 2, episode: number, released: day)
    }

    private func wanted(_ kept: [HomeKept], _ episodes: [CalendarMonth.Coming] = [], library: Set<String> = ["a", "b"]) -> WidgetFeed.Wanted {
        WidgetFeed.Wanted(kept: kept, episodes: episodes, library: library, theme: Theme(.cinema))
    }

    // MARK: Addresses

    @Test(arguments: [WidgetLink.goOn(type: "series", id: "tt9000001"), .title(type: "movie", id: "kitsu:12 & more?x=1"), .calendar])
    func anAddressLeadsBackToWhatItWas(link: WidgetLink) { #expect(WidgetLink(link.url) == link) }

    @Test(arguments: ["magnet:?xt=urn:btih:1", "https://films.example/title?type=movie&id=1", "pplay://title?type=movie", "pplay://title?type=movie&id=", "pplay://settings"])
    func otherAddressesAreNotForWidgets(address: String) { #expect(WidgetLink(URL(string: address)!) == nil) }

    // MARK: What is in it

    @Test func theFirstTitleHasAWidePicture() throws {
        let (stock, pictures) = WidgetFeed.stock(wanted([kept("1", background: "https://films.example/wide.jpg"), kept("2", progress: 0)]), Self.calendar)
        #expect(stock.kept.map(\.name) == ["Film 1", "Film 2"])
        #expect(stock.kept.map(\.progress) == [0.4, nil])
        #expect(stock.kept.map { $0.wide != nil } == [true, false])
        #expect(stock.kept.map { $0.poster != nil } == [false, true])
        #expect(pictures[try #require(stock.kept[0].wide)]?.address.lastPathComponent == "wide.jpg")
        #expect(Set(pictures.keys) == stock.pictures)
    }

    @Test func aFewSecondsMoreAreNothingNew() {
        #expect(WidgetFeed.stock(wanted([kept("1", progress: 0.4001)])).stock == WidgetFeed.stock(wanted([kept("1", progress: 0.4004)])).stock)
        #expect(WidgetFeed.stock(wanted([kept("1", progress: 0.4)])).stock != WidgetFeed.stock(wanted([kept("1", progress: 0.42)])).stock)
    }

    @Test func eachSeriesComesOnceWithItsNextDay() {
        let episodes = [episode("a", 1, on: day(4, hour: 9)), episode("a", 2, on: day(4, hour: 10)), episode("b", 5, on: day(5, hour: 9)), episode("a", 3, on: day(11, hour: 9)),
                        episode("gone", 1, on: day(4))]
        let stock = WidgetFeed.stock(wanted([], episodes), Self.calendar).stock
        #expect(stock.coming.map(\.what) == ["2 episodes", "S2 E5", "S2 E3"])
        #expect(stock.next(now: day(4, hour: 20), Self.calendar).map(\.what) == ["2 episodes", "S2 E5"])
        // Without the app, the next day shows what comes then.
        #expect(stock.next(now: day(5), Self.calendar).map(\.what) == ["S2 E5", "S2 E3"])
        #expect(stock.next(now: day(12), Self.calendar).isEmpty)
    }

    @Test func daysHaveNames() {
        let coming = WidgetStock.Coming(title: "a", type: "series", name: "A", what: "E1", day: day(10))
        #expect(coming.when(now: day(10, hour: 23), Self.calendar) == "Today")
        #expect(coming.when(now: day(9, hour: 23), Self.calendar) == "Tomorrow")
        #expect(coming.when(now: day(4), Self.calendar) == day(10).formatted(.dateTime.weekday(.wide)))
        // A weekday could be the one after next.
        #expect(coming.when(now: day(3), Self.calendar) == day(10).formatted(.dateTime.day().month(.abbreviated)))
    }

    // MARK: From the app to the widgets

    private nonisolated static func picture() -> Data {
        let canvas = Cut.canvas(480, 720, isWhole: true)!
        canvas.setFillColor(red: 0.8, green: 0.3, blue: 0.2, alpha: 1)
        canvas.fill(CGRect(x: 0, y: 0, width: 480, height: 720))
        let data = NSMutableData()
        let file = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil)!
        CGImageDestinationAddImage(file, canvas.makeImage()!, nil)
        CGImageDestinationFinalize(file)
        return data as Data
    }

    @Test func whatTheAppLeavesIsThereForTheWidgets() async throws {
        let id = UUID().uuidString, folder = URL.temporaryDirectory.appending(path: id, directoryHint: .isDirectory)
        let drawer = WidgetDrawer(service: "com.pplay.tests.\(id)", folder: folder.appending(path: "Widgets", directoryHint: .isDirectory))
        defer {
            drawer.empty()
            try? FileManager.default.removeItem(at: folder)
        }
        #expect(drawer.readStock() == nil)
        var told = 0
        let feed = WidgetFeed(drawer: drawer, pictures: Pictures(folder: folder.appending(path: "Pictures")) { address in
            if address.lastPathComponent == "2.jpg" { throw URLError(.notConnectedToInternet) }
            return Self.picture()
        }) { told += 1 }

        await feed.bring(wanted([kept("1", background: "https://films.example/wide.jpg"), kept("2"), kept("3")], [episode("a", 1, on: day(4))]))
        #expect(told == 1)
        let stock = try #require(drawer.readStock())
        #expect(stock.kept.map(\.id) == ["1", "2", "3"])
        let shown = WidgetShown(from: drawer) { $0.kept.flatMap { [$0.wide, $0.poster] } + $0.coming.flatMap { [$0.poster, $0.large] } }
        #expect(shown.pictures.count == 4, "one couldn't be fetched")
        #expect(shown.pictures[try #require(stock.kept[0].wide)].map { [$0.width, $0.height] } == [720, 405])
        let poster = try #require(stock.kept[2].poster), small = try #require(drawer.read(poster))
        #expect(small.count < 40_000)

        // The same again is no news.
        await feed.bring(wanted([kept("1", background: "https://films.example/wide.jpg"), kept("2"), kept("3")], [episode("a", 1, on: day(4))]))
        #expect(told == 1)

        // Signed out: nothing of the last account stays.
        await feed.bring(wanted([], library: []))
        #expect(told == 2)
        #expect(drawer.names() == [WidgetDrawer.stock])
        #expect(drawer.readStock()?.kept.isEmpty == true)
    }

    @Test func anOlderStockWithoutALargePictureOpens() throws {
        let old = #"{"title":"a","type":"series","name":"A","what":"E1","day":0,"poster":"p"}"#
        #expect(try JSONDecoder().decode(WidgetStock.Coming.self, from: Data(old.utf8)).large == nil)
        let stock = WidgetFeed.stock(wanted([], [episode("b", 1, on: day(6)), episode("a", 1, on: day(4))]), Self.calendar).stock
        #expect(stock.coming.map { $0.large != nil } == [false, true], "only the next one has it")
    }

    @Test func theWidgetsAreInTheApp() throws {
        let folder = try #require(Bundle.main.builtInPlugInsURL)
        let widgets = try #require(Bundle(url: folder.appending(path: "PPlayWidgets.appex")))
        #expect(widgets.bundleIdentifier == Bundle.main.bundleIdentifier.map { "\($0).widgets" })
        #expect((widgets.infoDictionary?["NSExtension"] as? [String: Any])?["NSExtensionPointIdentifier"] as? String == "com.apple.widgetkit-extension")
    }

    @Test(arguments: [(Theme.Name.cinema, false), (.blackout, false), (.daylight, true), (.drivein, false), (.ticket, true)])
    func darkColoursAreNotDrawnOverAPicture(name: Theme.Name, isDark: Bool) {
        let colours = WidgetStock.Colours()
        #expect(colours.isDark(Theme(name).progress.hex) == isDark)
    }

    @Test(arguments: [true, false]) func everySizeCanBeDrawn(isKnown: Bool) throws {
        let stock = WidgetFeed.stock(wanted((1...5).map { kept("\($0)") }, [episode("a", 1, on: day(4)), episode("b", 2, on: day(6))]), Self.calendar).stock
        let shown = WidgetShown(stock: isKnown ? stock : nil, now: day(4, hour: 12))
        for (family, size) in [(WidgetFamily.systemSmall, CGSize(width: 126, height: 126)), (.systemMedium, CGSize(width: 306, height: 126)), (.systemLarge, CGSize(width: 306, height: 322))] {
            for view in [AnyView(ContinueWidgetView(shown: shown, family: family)), AnyView(ComingWidgetView(shown: shown, family: family))] {
                let picture = try #require(ImageRenderer(content: view.frame(width: size.width, height: size.height)).cgImage)
                #expect(picture.width == Int(size.width))
            }
        }
    }
}
