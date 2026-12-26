import Foundation

/// What the app can ask the core for. Swift writes each as `{"play": {"source": "…"}}`, which is how
/// Libraries/Core/src/command.rs reads them: change both together. That file also explains each one.
enum CoreCommand: Encodable, Equatable {
    // Account
    case signIn(email: String, password: String)
    case requestCode, checkCode, cancelCode
    case signOut
    case refresh

    // Lists
    case openBoard
    case showRows(from: Int, to: Int)
    case openLibrary(type: String?, sort: Library.Sort?)
    case moreOfLibrary
    case forgetProgress(id: String)
    /// `nil` for the title that is open.
    case removeFromLibrary(id: String?)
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

    // A title
    case openTitle(type: String, id: String, video: String?)
    case closeTitle
    /// `nil` for the title that is open, or else one of `about`.
    case addToLibrary(id: String?)
    case setWatched(watched: Bool, video: String?, season: Int?)

    // Add-ons
    case findAddon(url: String)
    case forgetAddon, installAddon
    case removeAddon(url: String)

    // Playback, in seconds
    case play(source: String)
    case resolve(source: String)
    case playSaved(source: String, saved: String)
    case played(position: TimeInterval, length: TimeInterval)
    case skipped(position: TimeInterval, length: TimeInterval)
    case paused(paused: Bool)
    case ended, failed, closePlayer
}

struct Described: Encodable, Hashable {
    var type: String
    var id: String
    /// The film or episode to say something about as well.
    var video: String?
}
