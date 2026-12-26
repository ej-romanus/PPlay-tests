import Foundation
#if canImport(FoundationXML)
import FoundationXML
#endif

/// Reads the feed of a member's diary, which Letterboxd offers to everyone. It has the newest entries, and lists between them.
final class LetterboxdFeed: NSObject, XMLParserDelegate {
    /// `nil` for what isn't such a feed.
    static func read(_ data: Data) -> [LetterboxdEntry]? {
        let reader = LetterboxdFeed(), parser = XMLParser(data: data)
        parser.shouldResolveExternalEntities = false
        parser.delegate = reader
        return parser.parse() && reader.isFeed ? reader.entries : nil
    }

    private var entries: [LetterboxdEntry] = []
    private var isFeed = false
    /// The parts of the item that is being read.
    private var item: [String: String]?
    private var text = ""

    func parser(_ parser: XMLParser, didStartElement name: String, namespaceURI: String?, qualifiedName: String?, attributes: [String: String] = [:]) {
        text = ""
        if name == "rss" { isFeed = true }
        if name == "item" { item = [:] }
    }

    func parser(_ parser: XMLParser, foundCharacters characters: String) { text += characters }

    func parser(_ parser: XMLParser, didEndElement name: String, namespaceURI: String?, qualifiedName: String?) {
        if name == "item" {
            if let entry = item.flatMap(Self.entry) { entries.append(entry) }
            item = nil
        } else {
            item?[name] = text.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        text = ""
    }

    /// A list has no film.
    private static func entry(_ item: [String: String]) -> LetterboxdEntry? {
        guard let name = item["letterboxd:filmTitle"], !name.isEmpty else { return nil }
        let watched = item["letterboxd:watchedDate"].flatMap(day)
        guard let written = item["pubDate"].flatMap(written) ?? watched else { return nil }
        return LetterboxdEntry(name: name, year: item["letterboxd:filmYear"].flatMap { Int($0) }, rating: rating(item["letterboxd:memberRating"]), day: written,
                               watchedOn: watched, isLiked: item["letterboxd:memberLike"] == "Yes", isReview: item["guid"]?.contains("-review-") == true)
    }

    static func rating(_ text: String?) -> Double? { text.flatMap(Double.init).flatMap { 0.5...5 ~= $0 ? $0 : nil } }

    static func day(_ text: String) -> String? { text.wholeMatch(of: #/[0-9]{4}-[0-9]{2}-[0-9]{2}/#) == nil ? nil : text }

    /// "Thu, 24 Dec 2026 06:44:44 +1300" becomes "2026-12-23".
    private static func written(_ text: String) -> String? {
        let reader = DateFormatter()
        reader.locale = Locale(identifier: "en_US_POSIX")
        reader.dateFormat = "EEE, dd MMM yyyy HH:mm:ss Z"
        return reader.date(from: text).map(day)
    }

    /// As it is in Greenwich.
    static func day(_ date: Date) -> String { date.formatted(.iso8601.year().month().day()) }
}
