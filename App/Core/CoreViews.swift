import Foundation

// What the core shows, one struct for each view. They mirror Libraries/Core/src/view.rs: change both together.

/// The core's views, numbered as in Rust.
enum CoreView: UInt32, CaseIterable {
    case account, signInCode, continueWatching, board, library, title, sources, addons, addonFound, playback, about,
         search, discover, calendar, resolved, seen, following, renewed, shop, saved, watched, toWatch
}

enum LoadState: String, Codable {
    /// Not asked for yet.
    case waiting
    case loading, ready, empty, failed
}

struct Account: Decodable, Equatable {
    enum State: String, Decodable { case guest, signingIn, signedIn }

    var state = State.guest
    var email: String?
    /// The account's add-ons didn't load, so these are the ones on this device. They can't be changed until they have.
    var addonsFailed = false
    /// The account's library didn't load, so this is what the device remembers.
    var libraryFailed = false
    /// What plays is kept on Trakt as well.
    var hasTrakt = false
    /// Where the viewer connects the two.
    var traktPage: URL?
    /// What they had here as a guest and the account doesn't have. They are asked whether it shall come along.
    var luggage: Luggage?

    struct Luggage: Decodable, Equatable {
        var addons: Int
        var titles: Int
    }
}

/// A code to approve on another device.
struct SignInCode: Decodable, Equatable {
    var state: LoadState
    var code: String?
    var link: URL?
}

enum PosterShape: String, Codable { case poster, landscape, square }

struct Poster: Codable, Identifiable, Equatable {
    var id: String
    var type: String
    var name: String
    var poster: URL?
    var shape: PosterShape
    var release: String?
    /// The day it came out, as "2026-03-08".
    var day: String?
    var genres: [String] = []
    /// Only what comes from the lists of popular titles has these two: wide artwork, and the title's own lettering.
    var background: URL?
    var logo: URL?
    /// It won one. Only those lists tell.
    var hasOscar: Bool?
}

/// A title the viewer has a history with.
struct KeptTitle: Codable, Identifiable, Equatable {
    /// The number in Rust of the view with all of them, after those of `CoreView`.
    static let knownView: UInt32 = 23

    var id: String
    var type: String
    var name: String
    var poster: URL?
    var shape: PosterShape
    /// The film or episode they were last at.
    var video: String?
    /// `nil` with an episode where every season is a title of its own.
    var season: Int?
    var episode: Int?
    /// How much of it they have seen, from 0 to 1.
    var progress: Double
    /// What is left of it, in seconds, once its length is known.
    var left: TimeInterval?
    var watched: Bool
    /// Episodes that came out since.
    var newEpisodes: Int
    /// A few seconds of a film or of a first episode, which may have been a mistake. Older versions didn't save it.
    var barelyBegun: Bool?
    // `nil` in what was saved before the core said them.
    /// Something of it was seen, and something may be left.
    var begun: Bool?
    /// How often it was watched to its end. For a series, how many episodes.
    var times: Int?
    /// When it came into the library, in seconds since 1970.
    var added: TimeInterval?
}

/// More about a title than its row says, for what Home shows large. `describe` asks for it.
struct About: Codable, Identifiable, Equatable {
    struct Video: Codable, Equatable {
        var id: String
        var title: String
        var season: Int?
        var episode: Int?
        var thumbnail: URL?
    }

    var id: String
    var type: String
    var state: LoadState
    // Known once `state` is `ready`.
    var name: String?
    var poster: URL?
    var background: URL?
    /// Its name in its own lettering.
    var logo: URL?
    var description: String?
    var release: String?
    var runtime: String?
    var rating: String?
    var genres: [String] = []
    /// How many a series has, without the specials.
    var seasons: Int?
    var inLibrary: Bool
    /// The film or episode that was asked for with it.
    var video: Video?
}

/// What the viewer has watched, in the library or not. It goes through all of it, so it is only made for the page that shows it.
struct WatchedPast: Decodable, Equatable {
    struct Entry: Decodable, Identifiable, Equatable {
        var title: KeptTitle
        /// How long they have watched it, in seconds.
        var seconds: TimeInterval
        /// The last time.
        var last: Date?
        /// How many of a series are marked as watched, by playing them or by hand.
        var episodes = 0

        var id: String { title.id }
    }

    /// Its number in Rust, after those of `CoreView`.
    static let view: UInt32 = 22

    /// In all, as far as the account knows.
    var seconds: TimeInterval
    var films: Int
    var series: Int
    /// What took most of the time.
    var most: [Entry]
    /// The last ones first.
    var titles: [Entry]
    /// All that says something about what they like: also series of which only episodes are marked, and films they saw a good part of.
    var taste: [Entry] = []
}

struct BoardRow: Codable, Identifiable, Equatable {
    /// Stays the same from launch to launch, so an order of the viewer's own can go by it.
    var id: String
    var name: String
    var type: String
    var addon: String
    /// `waiting` until `showRows` asks for it.
    var state: LoadState
    var problem: String?
    var items: [Poster]
}

struct Search: Decodable, Equatable {
    var text: String
    /// Of all rows together: `loading` until one has something, `empty` if none does.
    var state: LoadState
    var problem: String?
    /// Without those that found nothing.
    var rows: [BoardRow]
}

/// One catalogue at a time, with everything in it.
struct Discover: Decodable, Equatable {
    var types: [Choice]
    var catalogues: [Choice]
    var filters: [Filter]
    var state: LoadState
    var problem: String?
    var items: [Poster]
    /// `moreOfDiscover` brings the next page. Not while one is loading.
    var hasMore: Bool

    struct Choice: Decodable, Identifiable, Equatable {
        var id: String
        /// Empty for "all of them". A type's is the core's word for it, such as "movie".
        var name: String
        var addon: String?
        var selected: Bool
    }

    struct Filter: Decodable, Identifiable, Equatable {
        /// The add-on's word for it, such as "genre".
        var name: String
        var options: [Choice]

        var id: String { name }
    }
}

/// The episodes that come out in a month, of the series in the library.
struct CalendarMonth: Decodable, Equatable {
    struct Coming: Codable, Identifiable, Equatable {
        /// The episode's.
        var id: String
        /// The id of its series.
        var title: String
        var type: String
        var name: String
        var poster: URL?
        var episodeName: String?
        var season: Int?
        var episode: Int?
        var released: Date
    }

    var year: Int
    /// From 1 to 12.
    var month: Int
    var state: LoadState
    var problem: String?
    /// By date, with a day more on both sides: which day it is depends on where the viewer is.
    var episodes: [Coming]
}

struct Library: Decodable, Equatable {
    enum Sort: String, Codable, CaseIterable {
        case lastWatched = "lastwatched", name, nameReversed = "namereverse", timesWatched = "timeswatched", watched, notWatched = "notwatched"
    }

    /// `nil` for every type.
    var type: String?
    var types: [String?] = []
    /// `nil` until it was asked for.
    var sort: Sort?
    var sorts: [Sort] = []
    var items: [KeptTitle] = []
    var more = false
}

struct Title: Decodable, Identifiable, Equatable {
    struct Details: Decodable, Equatable {
        var name: String
        var poster: URL?
        var shape: PosterShape
        var background: URL?
        var logo: URL?
        var description: String?
        var release: String?
        /// When it came out or will.
        var released: Date?
        var runtime: String?
        var rating: String?
        var genres: [String]
        var cast: [String]
        var directors: [String]
        /// Where it was made, as its catalogue names them. The first counts most.
        var countries: [String] = []
        var inLibrary: Bool
        var watched: Bool
        /// The film or episode the viewer was last at, and how far into it, from 0 to 1.
        var lastVideo: String?
        var progress: Double
        /// What is left of it, in seconds, once its length is known.
        var left: TimeInterval?
        /// What its sources are asked for when there is no episode to choose.
        var defaultVideo: String?
        /// A page with its trailer.
        var trailer: URL?
        var videos: [Episode]
    }

    var id: String
    var type: String
    var state: LoadState
    var problem: String?
    /// No add-on that comes before the one that `details` are from still has to answer, so they stay.
    var settled = true
    /// Known once `state` is `ready`.
    var details: Details?
}

struct Episode: Decodable, Identifiable, Equatable {
    var id: String
    var title: String
    var season: Int?
    var episode: Int?
    var released: Date?
    var overview: String?
    var thumbnail: URL?
    var watched: Bool
    var upcoming: Bool
    /// Its number from the first episode of the series on, for anime with more than one season. AnimeCounts adds it.
    var overall: Int?
}

struct Sources: Decodable, Equatable {
    struct Group: Decodable, Identifiable, Equatable {
        /// The add-on's address. It can hold a key, so it is never logged.
        var id: String
        var addon: String
        var state: LoadState
        var problem: String?
        var items: [Source]
    }

    /// The film or episode these are for.
    var video: String
    var groups: [Group]
    /// The source the viewer used before, or its match for the next episode.
    var last: String?
    /// Whether there is such a source isn't known yet.
    var lastWaits = false
}

struct Source: Decodable, Identifiable, Equatable {
    enum Kind: String, Decodable {
        case link, torrent
        /// Opens in another app or in the browser.
        case page
        /// Needs a server PPlay doesn't have, such as an archive.
        case unsupported
    }

    var id: String
    var kind: Kind
    var name: String?
    var description: String?
    var file: String?
    var size: Int64?
    /// The torrents it is from, as far as it says.
    var hashes: [String] = []
    /// The page to open, for a source that plays elsewhere.
    var page: URL?
}

struct Addon: Decodable, Identifiable, Equatable {
    /// The address it was added from. It can hold a key, so it is never logged.
    var url: String
    var name: String
    var version: String
    var description: String?
    var logo: URL?
    var types: [String]
    /// Comes with the account and can't be removed.
    var fixed: Bool
    /// Has settings on a page of its own.
    var configurable: Bool
    /// Does nothing until those settings are filled in.
    var mustConfigure: Bool
    var gives: [Gift] = []
    /// Every account begins with it.
    var official = false
    /// What it calls itself. Two with other settings have the same.
    var manifestId: String?

    enum Gift: String, Decodable, CaseIterable { case rows, details, sources, subtitles }

    var id: String { url }

    /// It has films or series that play. Everyone begins with a few add-ons that say so too, but one only has links to other
    /// services, one a handful of very old films, and one what Stremio's own app finds on a computer.
    var hasMuchToPlay: Bool {
        guard gives.contains(.sources) else { return false }
        return !["://watchhub.strem.io/", "://caching.stremio.net/publicdomainmovies", "://127.0.0.1:11470/"].contains(where: url.contains)
    }
}

extension Core {
    /// Without such an add-on there is only something to read, and nothing offers to play.
    var givesSources: Bool { addons.contains(where: \.hasMuchToPlay) }
}

extension Addon {
    /// Its logo where that can be shown. Many small add-ons have Stremio's for want of their own, and nothing is asked of a
    /// computer at home for a picture.
    var shownLogo: URL? {
        guard let logo, logo.scheme?.lowercased() == "https", let host = logo.host()?.lowercased(), !Self.isAtHome(host),
              !["strem.io", "stremio.com", "stremio.net"].contains(where: { host == $0 || host.hasSuffix(".\($0)") }) else { return nil }
        return logo
    }
}

/// An add-on looked up by its address, before it is added.
struct AddonFound: Decodable, Equatable {
    var url: String
    var state: LoadState
    var problem: String?
    var addon: Addon?
    var installed: Bool
}

/// A list of add-ons that can be added, and the other lists there are.
struct Shop: Decodable, Equatable {
    struct Item: Decodable, Identifiable, Equatable {
        var addon: Addon
        /// It is one of the viewer's own.
        var installed: Bool

        var id: String { addon.id }
    }

    var lists: [Discover.Choice]
    var state: LoadState
    var problem: String?
    var items: [Item]
}

/// What the player needs for the source that was chosen.
struct Playback: Decodable, Equatable {
    struct Torrent: Decodable, Equatable {
        var hash: String
        var file: Int?
        var trackers: [String]
    }

    struct Subtitle: Decodable, Equatable {
        var url: URL?
        var language: String
        var label: String?
        /// The add-on that found it. `nil` if it came with the source.
        var addon: String?
    }

    var source: String
    var kind: Source.Kind
    var url: URL?
    /// Pairs of a name and a value.
    var headers: [[String]]
    var torrent: Torrent?
    var name: String?
    var episodeName: String?
    var season: Int?
    var episode: Int?
    /// Where to start, in seconds. It moves along while the film plays.
    var start: TimeInterval
    var subtitles: [Subtitle]
    /// Add-ons are still looking for more subtitles.
    var seeksSubtitles: Bool
}

/// The source that plays, asked for once more because its link may have run out.
struct Renewed: Decodable, Equatable {
    /// As it was called when it began to play.
    var source: String
    /// `loading`, then `ready` with the same file at an address of now, or `empty` if the add-on no longer has it.
    var state: LoadState
    var playback: Playback?
}

/// What it takes to keep a source on the device, and to play it from there.
struct Resolved: Decodable, Equatable {
    var playback: Playback
    var file: String?
    var size: Int64?
    /// Where add-ons answer with more subtitles for it.
    var moreSubtitles: [URL]
    /// For the command `playSaved`.
    var saved: String

    private enum Keys: String, CodingKey { case file, size, moreSubtitles, saved }

    init(from decoder: Decoder) throws {
        playback = try Playback(from: decoder)
        let values = try decoder.container(keyedBy: Keys.self)
        file = try values.decodeIfPresent(String.self, forKey: .file)
        size = try values.decodeIfPresent(Int64.self, forKey: .size)
        moreSubtitles = try values.decode([String].self, forKey: .moreSubtitles).compactMap { URL(address: $0) }
        saved = try values.decode(String.self, forKey: .saved)
    }
}

/// Something that failed in the background.
struct CoreNotice: Decodable, Equatable {
    enum Kind: String, Decodable {
        case signInFailed, addonsNotLoaded, addonNotChanged, addonsNotSent, libraryNotLoaded, progressNotSent, notStored, other
        /// The account service ended the session, such as after a changed password. The viewer is a guest now.
        case signedOut
    }

    /// Why the viewer couldn't be signed in.
    enum Reason: String, Decodable {
        case noAccount, wrongPassword, emailTaken
        /// The account service wasn't reached, or its answer made no sense.
        case unreached
    }

    var kind: Kind
    /// The reason, from the account service or the network. English only.
    var message: String
    /// `nil` for what the core doesn't know, and for everything but signing in.
    var reason: Reason?
}

/// Add-ons send whatever they like, and one bad address must not lose the whole view. The structs above use this
/// instead of the standard one, because a method for exactly `URL` wins from one for every type.
extension KeyedDecodingContainer {
    func decodeIfPresent(_ type: URL.Type, forKey key: Key) throws -> URL? {
        try decodeIfPresent(String.self, forKey: key).flatMap { URL(address: $0) }
    }
}
