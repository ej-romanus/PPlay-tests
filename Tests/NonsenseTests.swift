import Foundation
import Testing
@testable import PPlay

/// The app reads what many servers, links and files say, and Swift stops it for one number that doesn't fit. So whatever they say, these
/// may understand nothing of it, but have to come back. Each round is always the same for the same number.
struct NonsenseTests {
    private struct Dice: RandomNumberGenerator {
        var state: UInt64
        mutating func next() -> UInt64 {
            state &+= 0x9E37_79B9_7F4A_7C15
            var mixed = state
            mixed = (mixed ^ (mixed >> 30)) &* 0xBF58_476D_1CE4_E5B9
            mixed = (mixed ^ (mixed >> 27)) &* 0x94D0_49BB_1331_11EB
            return mixed ^ (mixed >> 31)
        }
        mutating func isOne(in many: Int) -> Bool { Int.random(in: 0..<many, using: &self) == 0 }
    }

    private static let numbers: [Any] = [0, -1, Int.max, Int.min, UInt64.max, 1e300, -1e300, 0.5, 4_294_967_296, 5e-324]
    private static let texts = ["", " ", ":", "::", "é", "\u{0}", "\u{1F3AC}\u{FE0F}", "%zz", "https://", "http://[::1", "-", "99999999999999999999",
                                "1e999", "nan", "-9223372036854775808", "9999-99-99", "0000-00-00T00:00:00Z", "99999999999999999:99:99.999", "TV", "tt"]

    private static func spoil(_ value: Any, _ rare: Int, _ dice: inout Dice) -> Any {
        if dice.isOne(in: rare) {
            switch value {
            case is String where !dice.isOne(in: 4): return texts.randomElement(using: &dice)!
            case is NSNumber where !dice.isOne(in: 4): return numbers.randomElement(using: &dice)!
            default: return [NSNull(), [Any](), [String: Any](), "", numbers.randomElement(using: &dice)!].randomElement(using: &dice)!
            }
        }
        if let list = value as? [Any] {
            let list = list.map { spoil($0, rare, &dice) }
            return dice.isOne(in: rare) ? list + list : list
        }
        guard var object = value as? [String: Any] else { return value }
        for key in object.keys.sorted() { object[key] = dice.isOne(in: rare * 2) ? nil : spoil(object[key]!, rare, &dice) }
        return object
    }

    /// Bytes that changed, went or came twice.
    private static func damage(_ data: Data, _ dice: inout Dice) -> Data {
        var bytes = [UInt8](data)
        for _ in 0..<Int.random(in: 1...6, using: &dice) where !bytes.isEmpty {
            let place = Int.random(in: bytes.indices, using: &dice), end = min(bytes.count, place + Int.random(in: 1...12, using: &dice))
            switch Int.random(in: 0..<5, using: &dice) {
            case 0: bytes[place] = [0, 0xFF, 0x7F, 0x80, UInt8(ascii: "9"), UInt8(ascii: "-")].randomElement(using: &dice)!
            case 1: bytes.removeSubrange(place..<end)
            case 2: bytes.insert(contentsOf: bytes[place..<end], at: place)
            case 3: bytes.replaceSubrange(place..<end, with: repeatElement(UInt8(ascii: "9"), count: end - place))
            default: bytes.removeLast(min(bytes.count, Int.random(in: 0...20, using: &dice)))
            }
        }
        return Data(bytes)
    }

    private static func json(_ text: String) -> Any { try! JSONSerialization.jsonObject(with: Data(text.utf8)) }

    /// Hands over a good answer that much or little is wrong with, a few thousand times.
    private static func answers(like good: String, _ times: Int = 3000, _ read: (Any, Data) -> Void) {
        let good = json(good)
        for round in 0..<times {
            var dice = Dice(state: UInt64(round))
            let answer = spoil(good, [3, 12, 40][round % 3], &dice)
            guard let data = try? JSONSerialization.data(withJSONObject: answer, options: .fragmentsAllowed) else { continue }
            read(answer, dice.isOne(in: 5) ? damage(data, &dice) : data)
        }
    }

    // MARK: Lists on the net

    @Test func listsOfWhatToSkip() {
        let video = VideoNumber(title: TitleRef(type: "series", id: "tt1", name: "A"), video: "tt1:1:2")!
        let ours = """
        {"intro": [{"start_ms": 1000, "end_ms": 90000, "confidence": 0.9}], "outro": {"start_sec": 1300, "end_sec": null}, "no_intro": false,
         "segments": {"credits": [{"start_ms": 1300000, "end_ms": 1390000, "match": "out-of-range"}]},
         "results": [{"skipType": "mixed-op", "interval": {"startTime": 10.5, "endTime": 100.5}, "episodeLength": 1400}]}
        """
        Self.answers(like: ours) { answer, _ in
            for list in [SkipList.theIntroDB, .introDB, .skipDB, .introHater, .aniSkip] {
                for length in [0, 1400, .infinity] {
                    let found = list.read(answer, for: video, length: length)
                    _ = SkipVote.all(found.parts, [], length: length, isAnime: true)
                }
            }
        }
    }

    @Test func numbersOfAnime() async {
        let video = VideoNumber(title: TitleRef(type: "series", id: "tt1", name: "A"), video: "tt1:2:20")!
        let entries = """
        [{"myanimelist": 5, "media": "TV", "thetvdb-season": 2, "kitsu": 7, "imdb": "tt1"}, {"myanimelist": 9, "media": "TV", "thetvdb-season": 2, "kitsu": 8}]
        """, count = #"{"data": {"attributes": {"episodeCount": 12}}}"#
        for round in 0..<3000 {
            let numbers = AnimeNumbers { address in
                var dice = Dice(state: UInt64(round))
                return Self.spoil(Self.json(address.path().contains("anime") ? count : entries), [3, 12, 40][round % 3], &dice)
            }
            _ = await numbers.find(video)
        }
    }

    @Test func whatIsKnownOfTitles() {
        Self.answers(like: """
        {"metas": [{"id": "tt1", "type": "movie", "name": "A", "poster": "https://a.example/a.jpg", "releaseInfo": "1994", "released": "1994-09-10T00:00:00Z",
         "genres": ["Drama"], "director": ["B"], "cast": ["C"], "country": "D, E", "imdbRating": "9.3", "runtime": "142 min", "popularities": {"trakt": 5.5}}],
         "meta": {"id": "tt1", "type": "movie", "name": "A"},
         "ratings": [{"source": "imdb", "value": 9.3, "score": 93, "votes": 10}, {"source": "tomatoes", "value": 91, "score": 91, "votes": 5}]}
        """) { _, data in
            _ = AlikeTitle.read(data)?.map(\.year)
            _ = Rating.read(data)
        }
    }

    @Test func pictures() {
        Self.answers(like: """
        [{"id": 4, "name": "A", "season": 2, "number": 3, "airstamp": "2020-01-01T00:00:00+00:00", "airdate": "2020-01-01", "image": {"original": "https://a.example/b.jpg", "medium": "https://a.example/c.jpg"}}]
        """) { answer, data in
            _ = TVmaze.readEpisodes(data)
            if let first = (answer as? [Any])?.first, let one = try? JSONSerialization.data(withJSONObject: first, options: .fragmentsAllowed) { _ = TVmaze.readShow(one) }
        }
    }

    // MARK: Text

    @Test func namesOfSources() {
        let good = Data("Film.2024.2160p.UHD.BluRay.REMUX.DV.HDR10+.HEVC.DDP5.1.Atmos-X.mkv\n👤 1,234 💾 63,5 GB ⚙️ 7.1\n[RD+] 4K S01E02 8K upscaled 12bit 3840x1600 Seeders: 89 1.4TB".utf8)
        for round in 0..<6000 {
            var dice = Dice(state: UInt64(round))
            let text = String(decoding: Self.damage(good, &dice), as: UTF8.self)
            for field in [SourceText.Field.file, .name, .description] { _ = SourceText(text, as: field) }
        }
    }

    @Test func links() {
        let good = [
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=A%20film+x&tr.1=udp%3A%2F%2Ft.example%3A80&so=2-5",
            "https://viewer:word@films.example:8080/a%20b/Big.Film.mkv?key=%C3%A9&b=[1]#t=5", "tt2560140:3:5", "kitsu:7442:5",
        ]
        for round in 0..<6000 {
            var dice = Dice(state: UInt64(round))
            let text = String(decoding: Self.damage(Data(good[round % good.count].utf8), &dice), as: UTF8.self)
            _ = try? Magnet(text)
            _ = LinkParser.url(from: text).map(LinkParser.title)
            _ = VideoNumber(title: TitleRef(type: "series", id: text, name: ""), video: text)
            _ = AnimeNumber(text)
        }
    }

    @Test func subtitlesAndWhereTheyFit() {
        var talk = Dice(state: 1)
        let heard = Heard(levels: (0..<3000).map { _ in Float.random(in: -60...0, using: &talk) }, voices: (0..<3000).map { _ in Float.random(in: 0...1, using: &talk) })
        let speech = Speech(heard, in: 0..<60)
        let good = (0..<40).map { "\($0)\n00:00:\($0 + 10),500 --> 00:00:\($0 + 11),250\nWords\n" }.joined(separator: "\n")
            + "\nDialogue: 0,0:00:01.00,0:00:02.50,Default,,0,0,0,,Words\n"
        for round in 0..<300 {
            var dice = Dice(state: UInt64(round))
            let lines = SubtitleFit.lines(in: Self.damage(Data(good.utf8), &dice)), starts = SubtitleFit.inOrder(lines.map(\.lowerBound))
            _ = SubtitleFit.timing(of: starts, to: starts.map { $0 + 3 })
            guard let speech else { continue }
            if round % 60 == 0 { _ = speech.fit(lines, at: 60) }
            let places = SubtitleFit.places(for: lines, timing: SubtitleTiming(delay: 1, rate: 24.0 / 25), at: 30, speech: speech)
            #expect(zip(places.pairs, places.pairs.dropFirst()).allSatisfy { $0.film < $1.film && $0.file < $1.file })
        }
    }

    // MARK: Files

    @Test func theFileFromLetterboxd() {
        let table = Data("Date,Name,Year,Letterboxd URI,Rating,Watched Date\n2024-01-02,\"A, \"\"film\"\"\",1994,https://a.example,4.5,2024-01-01\n".utf8)
        // One file as it is, in an archive.
        func number(_ value: Int, _ bytes: Int) -> [UInt8] { (0..<bytes).map { UInt8(value >> ($0 * 8) & 255) } }
        let name = Array("watched.csv".utf8), sizes = number(table.count, 4) + number(table.count, 4)
        let file = number(0x0403_4B50, 4) + number(20, 2) + number(0, 12) + sizes + number(name.count, 2) + number(0, 2) + name + table
        let list = number(0x0201_4B50, 4) + number(20, 2) + number(20, 2) + number(0, 12) + sizes + number(name.count, 2) + number(0, 12) + number(0, 4) + name
        let archive = Data(file + list + number(0x0605_4B50, 4) + number(0, 4) + number(1, 2) + number(1, 2) + number(list.count, 4) + number(file.count, 4) + number(0, 2))
        #expect(LetterboxdExport.read(archive, on: .now)?.films.count == 1, "the good one")
        for round in 0..<4000 {
            var dice = Dice(state: UInt64(round))
            _ = LetterboxdExport.read(Self.damage(archive, &dice), on: .now)
            _ = LetterboxdExport.read(tables: ["watched.csv": table, "diary.csv": Self.damage(table, &dice), "ratings.csv": Self.damage(table, &dice)], on: .now)
        }
    }

    @Test func whatTheAppKept() {
        let magnet = #"{"hash": "0123456789abcdef0123456789abcdef01234567", "trackers": ["udp://a"], "file": 2}"#
        Self.answers(like: """
        [{"url": "https://a.example/b.mkv", "title": "A", "position": 5.5, "duration": 90, "opened": 7000000, "magnet": \(magnet)}]
        """) { _, data in
            let example = RecentLink(url: URL(filePath: "/"), title: "", opened: .distantPast, magnet: .example)
            _ = Saved.list(data, like: example, needed: ["url", "magnet.hash"])
        }
    }
}
