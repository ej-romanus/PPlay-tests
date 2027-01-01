import Foundation

/// A site, or its audience, whose ratings a question or a list can go by.
enum Rater: String, CaseIterable, Codable, Sendable {
    case imdb, metacritic, tomatoes, audience, letterboxd, trakt, tmdb, ebert, anime
    /// All of them in one number, as MDBList works it out.
    case together

    /// Names, which are the same in every language.
    var name: String {
        switch self {
        case .imdb: "IMDb"
        case .metacritic: "Metacritic"
        case .tomatoes: "Rotten Tomatoes"
        case .audience: "Popcornmeter"
        case .letterboxd: "Letterboxd"
        case .trakt: "Trakt"
        case .tmdb: "TMDB"
        case .ebert: "RogerEbert.com"
        case .anime: "MyAnimeList"
        case .together: "MDBList"
        }
    }

    /// The highest that one can get there.
    var top: Double {
        switch self {
        case .imdb, .anime: 10
        case .letterboxd: 5
        case .ebert: 4
        case .metacritic, .tomatoes, .audience, .trakt, .tmdb, .together: 100
        }
    }

    /// Written as people know it from there: "8.4", "97%", "4.2", "82".
    func text(_ value: Double) -> String {
        switch self {
        case .imdb, .anime, .letterboxd, .ebert: String(format: "%.1f", value)
        case .tomatoes, .audience, .trakt, .tmdb: "\(Int(value.rounded()))%"
        case .metacritic, .together: "\(Int(value.rounded()))"
        }
    }

    /// What MDBList calls it among a title's ratings.
    var source: String {
        switch self {
        case .imdb: "imdb"
        case .metacritic: "metacritic"
        case .tomatoes: "tomatoes"
        case .audience: "popcorn"
        case .letterboxd: "letterboxd"
        case .trakt: "trakt"
        case .tmdb: "tmdb"
        case .ebert: "rogerebert"
        case .anime: "myanimelist"
        case .together: "score"
        }
    }

    /// The order MDBList can put everything it knows into. `nil` where it can't.
    var catalogueOrder: String? {
        switch self {
        case .imdb: "imdbrating"
        case .metacritic: "metacritic"
        case .tomatoes: "rtomatoes"
        case .audience: "rtaudience"
        case .letterboxd: "letterrating"
        case .together: "score"
        case .trakt, .tmdb, .ebert, .anime: nil
        }
    }

    /// The order MDBList can put one list into. There "asc" brings the highest first.
    var listOrder: String? {
        switch self {
        case .ebert: "rogerebert"
        case .anime: "myanimelist"
        default: catalogueOrder
        }
    }
}
