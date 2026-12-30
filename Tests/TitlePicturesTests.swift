import Foundation
import Testing
@testable import PPlay

/// Stands in for TVmaze and the list of anime. It counts what it is asked.
private final class Lists: @unchecked Sendable {
    private let lock = NSLock()
    private var addresses: [String] = []
    private var _status = 200

    var asked: [String] { lock.withLock { addresses } }
    var status: Int { get { lock.withLock { _status } } set { lock.withLock { _status = newValue } } }

    func answer(_ address: URL) -> (status: Int, answer: Data) {
        lock.withLock {
            addresses.append(address.absoluteString)
            if _status != 200 { return (_status, Data()) }
            if address.host() == "arm.haglund.dev" { return (200, Data(#"{"kitsu": 42765, "imdb": "tt12343534"}"#.utf8)) }
            switch address.query() {
            case "imdb=tt12343534":
                return (200, Data(#"{"id": 48450, "image": {"medium": "https://pictures.example/m/show.jpg", "original": "https://pictures.example/show.jpg"}}"#.utf8))
            case "imdb=tt5": return (200, Data(#"{"id": 5, "image": null}"#.utf8))
            default: return (404, Data("null".utf8))
            }
        }
    }
}

@MainActor
struct TitlePicturesTests {
    private let lists = Lists()
    private let folder = URL.temporaryDirectory.appending(path: "titles-\(UUID().uuidString)", directoryHint: .isDirectory)

    private func pictures() -> TitlePictures {
        let fetch: PublicList.Fetch = { [lists] in lists.answer($0) }
        return TitlePictures(list: TVmaze(folder: folder, fetch: fetch, anime: AnimeIndex(file: folder.appending(path: "Anime.json"), fetch: fetch)))
    }

    private func wanted(_ id: String, _ kind: TitlePictures.Kind = .poster, type: String = "series", poster: String? = nil, background: String? = nil,
                        isDecided: Bool = true) -> TitlePictures.Wanted {
        TitlePictures.Wanted(TitleRef(type: type, id: id, name: "A", poster: poster.flatMap { URL(string: $0) }, background: background.flatMap { URL(string: $0) }),
                             kind, isDecided: isDecided)
    }

    /// Every address that is tried when nothing is at any of them.
    private func tried(_ wanted: TitlePictures.Wanted, _ pictures: TitlePictures) async -> [String] {
        var search = pictures.search(for: wanted), all: [String] = []
        while !search.isOver {
            if let address = search.address { all.append(address.absoluteString) }
            search = await pictures.next(after: search, for: wanted)
        }
        return all
    }

    @Test func aPosterThatIsThereAsksNobody() {
        let search = pictures().search(for: wanted("tt1", poster: "https://films.example/1.jpg"))
        #expect(search.address?.host() == "films.example" && !search.isAsking && !search.isOver)
        #expect(lists.asked.isEmpty)
    }

    @Test func aPosterIsLookedForInEveryPlace() async {
        #expect(await tried(wanted("tt12343534", poster: "https://films.example/1.jpg"), pictures())
            == ["https://films.example/1.jpg", "https://images.metahub.space/poster/medium/tt12343534/img", "https://pictures.example/show.jpg"])
        #expect(lists.asked == ["https://api.tvmaze.com/lookup/shows?imdb=tt12343534"])
    }

    @Test func thePlaceThatHasNothingIsNotAskedTwice() async {
        let dead = "https://images.metahub.space/poster/small/tt5/img"
        #expect(await tried(wanted("tt5", poster: dead), pictures()) == [dead])
        // TVmaze has no films, and nobody knows a number of the add-on's own.
        #expect(await tried(wanted("tt5", type: "movie", poster: dead), pictures()) == [dead])
        #expect(await tried(wanted("home:3", type: "movie"), pictures()).isEmpty)
        #expect(lists.asked.count == 1)
    }

    @Test func aPosterStandsInForAWidePicture() async {
        #expect(await tried(wanted("tt5", .wide, type: "movie", poster: "https://films.example/p.jpg", background: "https://films.example/b.jpg"), pictures())
            == ["https://films.example/b.jpg", "https://images.metahub.space/background/medium/tt5/img", "https://films.example/p.jpg",
                "https://images.metahub.space/poster/medium/tt5/img"])
    }

    @Test func nothingElseIsTriedWhileMoreMayBecomeKnown() async {
        let pictures = pictures()
        #expect(await tried(wanted("tt12343534", .wide, poster: "https://films.example/p.jpg", isDecided: false), pictures).isEmpty)
        #expect(await tried(wanted("tt12343534", .wide, background: "https://films.example/b.jpg", isDecided: false), pictures) == ["https://films.example/b.jpg"])
        #expect(lists.asked.isEmpty)
    }

    @Test func aSeasonOfAnAnimeHasThePosterOfItsSeries() async {
        #expect(await tried(wanted("kitsu:42765"), pictures()) == ["https://pictures.example/show.jpg"])
    }

    @Test func whatWasFoundIsKept() async {
        let pictures = pictures(), series = wanted("tt12343534")
        #expect(await pictures.next(after: PictureSearch(left: [.listed]), for: series).address?.lastPathComponent == "show.jpg")
        #expect(pictures.search(for: series).address?.lastPathComponent == "show.jpg")
        // On the device too, for when the list can't be reached.
        lists.status = 503
        #expect(await self.pictures().next(after: PictureSearch(left: [.listed]), for: series).address?.lastPathComponent == "show.jpg")
    }

    @Test func aListThatDoesNotAnswerIsAskedAgain() async {
        lists.status = 503
        let pictures = pictures(), series = wanted("tt5")
        #expect(await pictures.next(after: PictureSearch(left: [.listed]), for: series).isOver)
        #expect(!pictures.search(for: series).isOver)
    }

    @Test func aDrawingKeepsItsColoursAndWordsCanBeReadOnIt() {
        let names = ["Curses", "The Long Low Tide", "ナルト", "A", ""]
        for name in names {
            let title = TitleRef(type: "series", id: "tt1", name: name), drawing = Drawing(title)
            #expect(drawing.tones == Drawing(title).tones && 0..<1 ~= drawing.hue)
            for tone in drawing.tones { #expect(tone.contrast(with: .white) > 4.5) }
        }
        #expect(Set(names.map { Drawing(TitleRef(type: "movie", id: "", name: $0)).tones[0] }).count == names.count)
        // The same at every launch.
        #expect(Drawing(TitleRef(type: "movie", id: "", name: "A")).hue == Double((2_166_136_261 ^ 97 as UInt32) &* 16_777_619 % 360) / 360)
        // An episode's number takes the place of the name.
        #expect(!Drawing(TitleRef(type: "series", id: "", name: "A"), number: "4").writesName)
    }
}
