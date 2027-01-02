import Foundation

/// What the app can ask the core for. Swift writes each as `{"play": {"source": "…"}}`, which is how
/// Libraries/Core/src/command.rs reads them: change both together. That file also explains each one.
enum CoreCommand: Encodable, Equatable {
    // Account
    case signIn(email: String, password: String)
    /// Makes a new account. The viewer has agreed to the terms and the privacy policy of whoever keeps it.
    case signUp(email: String, password: String)
    case requestCode, checkCode, cancelCode
    /// Brings what the viewer had as a guest into the account, or leaves it behind. `Account.luggage` says how much that is.
    case bringLuggage, leaveLuggage
    case signOut
    case askAboutTrakt, addTraktLists, leaveTrakt
    case refresh
    /// Only the library, for what was watched on another device a moment ago.
    case sync

    // Lists
    case openBoard
    case showRows(from: Int, to: Int)
    case openLibrary(type: String?, sort: Library.Sort?)
    case moreOfLibrary
    /// All that is left of it in one step, to search in it or to pick from it.
    case wholeLibrary
    case forgetProgress(id: String)
    /// `nil` for the title that is open.
    case removeFromLibrary(id: String?)
    case removeManyFromLibrary(ids: [String])
    /// Searches every add-on. An empty text forgets the search.
    case search(text: String)
    case closeSearch
    /// By the id of a choice in Discover or of a row, or `nil` for the first catalogue there is. Also to try again.
    case openDiscover(choice: String?)
    case moreOfDiscover, closeDiscover
    /// `nil` for both for the month it is now.
    case openCalendar(year: Int?, month: Int?)
    case closeCalendar
    /// Asks for more about these titles, instead of the ones before. The answers are in `about`, in this order.
    case describe(titles: [Described])
    /// Loads a series beside the open title, because it goes on where that one ends. The answer is in `following`. `nil` forgets it.
    case follow(type: String, id: String?)

    // A title
    case openTitle(type: String, id: String, video: String?)
    case closeTitle
    /// `nil` for the title that is open, or else one of `about`.
    case addToLibrary(id: String?)
    /// A title of any list, without asking for its details first.
    case keepTitle(title: Listed)
    case keepTitles(titles: [Listed])
    /// Films of any list. They stay out of the library if they aren't in there.
    case markFilms(titles: [Listed], watched: Bool)
    case setWatched(watched: Bool, video: String?, season: Int?)
    /// An episode, and all before it.
    case watchedUpTo(video: String)

    // Add-ons
    case findAddon(url: String)
    case forgetAddon, installAddon
    /// Shows a list of add-ons that can be added, by its id, or `nil` for the longest. Also to try again.
    case openShop(list: String?)
    case closeShop
    case removeAddon(url: String)

    // Playback, in seconds
    case play(source: String)
    case resolve(source: String)
    case playSaved(source: String, saved: String)
    /// Asks the add-on of what played last for it once more. The answer is in `renewed`.
    case renew(source: String)
    case played(position: TimeInterval, length: TimeInterval)
    case skipped(position: TimeInterval, length: TimeInterval)
    case paused(paused: Bool)
    case ended, failed, closePlayer
}

/// What a list says of a title, for the core to remember it by.
struct Listed: Encodable, Equatable {
    var type: String
    var id: String
    var name: String
    var poster: URL?
    var shape = PosterShape.poster
}

struct Described: Encodable, Hashable {
    var type: String
    var id: String
    /// The film or episode to say something about as well.
    var video: String?
}
