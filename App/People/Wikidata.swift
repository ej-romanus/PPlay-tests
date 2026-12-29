import Foundation

/// Questions to Wikidata, an open list that anyone may ask. It gets a title's number on IMDb or a number of its own, never more.
enum Wikidata {
    static func address(_ question: String) -> URL? {
        var parts = URLComponents(string: "https://query.wikidata.org/sparql")
        parts?.queryItems = [URLQueryItem(name: "format", value: "json"), URLQueryItem(name: "query", value: question)]
        return parts?.url
    }

    /// What it found, each with its values by their names. `nil` for what isn't an answer.
    static func rows(_ answer: Data) -> [[String: String]]? {
        struct Answer: Decodable {
            struct Results: Decodable { var bindings: [[String: Word]] }
            struct Word: Decodable { var value: String }

            var results: Results
        }
        return (try? JSONDecoder().decode(Answer.self, from: answer))?.results.bindings.map { $0.mapValues(\.value) }
    }

    /// IMDb's number of a title, "tt0111161". Nothing else is put into a question.
    static func isTitle(_ id: String) -> Bool { id.wholeMatch(of: #/tt[0-9]{1,12}/#) != nil }

    /// Its own number, "Q43416", also at the end of an address.
    static func number(_ text: String?) -> String? {
        guard let last = text?.split(separator: "/").last, last.wholeMatch(of: #/Q[0-9]{1,12}/#) != nil else { return nil }
        return String(last)
    }

    /// The day of "1999-03-31T00:00:00Z". Years before Christ and other oddities have none.
    static func day(_ text: String?) -> String? {
        guard let day = text?.prefix(10), day.wholeMatch(of: #/[0-9]{4}-[0-9]{2}-[0-9]{2}/#) != nil else { return nil }
        return String(day)
    }
}
