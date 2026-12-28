import CoreGraphics
import Foundation
import ImageIO
import Observation
import WebKit

/// Whose profile on Letterboxd is the viewer's.
struct LetterboxdProfile: Codable, Equatable, Sendable {
    var username: String
    /// The one that is shown, which can have spaces and more.
    var name: String

    /// Its page there.
    var page: URL? { Self.page(of: username) }

    /// The feed of its diary, which Letterboxd offers to everyone.
    var diary: URL? { page?.appending(path: "rss/") }

    static func page(of username: String) -> URL? {
        guard isUsername(username) else { return nil }
        return URL(string: "https://letterboxd.com/\(username.lowercased())/")
    }

    static func isUsername(_ text: String) -> Bool { text.wholeMatch(of: #/[A-Za-z0-9_]{2,30}/#) != nil }
}

/// The viewer's profile on Letterboxd: the name, the picture that stands in the corner that leads to Settings, and the films they
/// have watched and rated.
///
/// The viewer signs in on Letterboxd's own page (`LetterboxdVisit`), and rates and reviews there too. The only thing that PPlay
/// asks for by itself is the public feed of their diary, now and then. Main thread only.
@MainActor @Observable
final class Letterboxd {
    static let shared: Letterboxd = {
        #if DEBUG
        if CoreNetwork.isDemo { return Letterboxd(folder: CoreNetwork.demoFolder.appending(path: "Letterboxd", directoryHint: .isDirectory)) }
        #endif
        return Letterboxd(folder: .appSupport.appending(path: "Letterboxd", directoryHint: .isDirectory))
    }()

    private(set) var profile: LetterboxdProfile?
    /// `nil` also for a profile whose picture wasn't found.
    private(set) var portrait: CGImage?

    private(set) var films = LetterboxdFilms()
    /// The films they rated 4 stars or more, or liked, the newest first, with their ids at IMDb. Empty when nobody is signed in.
    private(set) var loved: [AlikeTitle] = []

    private let folder: URL
    private let fetch: PublicList.Fetch
    @ObservationIgnored private var finder: LetterboxdFinder
    /// The last change to the films. Each waits for the one before it, and the first reads what is on the device.
    @ObservationIgnored private var changing: Task<Void, Never>?
    @ObservationIgnored private var asked: Date?
    @ObservationIgnored private var isPretending = false
    private var diaryFile: URL { folder.appending(path: "Diary.json") }
    private var profileFile: URL { folder.appending(path: "Profile.json") }
    private var portraitFile: URL { folder.appending(path: "Portrait") }

    init(folder: URL, fetch: @escaping PublicList.Fetch = PublicList.live) {
        (self.folder, self.fetch) = (folder, fetch)
        finder = LetterboxdFinder(folder: folder, fetch: fetch)
        guard let data = try? Data(contentsOf: profileFile), let saved = try? JSONDecoder().decode(LetterboxdProfile.self, from: data),
              LetterboxdProfile.isUsername(saved.username) else { return }
        profile = saved
        portrait = (try? Data(contentsOf: portraitFile)).flatMap(Self.picture)
        let file = diaryFile, owner = saved.username
        changing = Task {
            // Thousands of films take a moment.
            let films = await Task.detached { LetterboxdFilms(file: file) }.value
            if isStill(owner), let films { self.films = films }
        }
    }

    /// - Parameter picture: As it came from Letterboxd. Without one, the last picture stays if the profile is the same.
    func keep(_ new: LetterboxdProfile, picture: Data? = nil) {
        guard LetterboxdProfile.isUsername(new.username) else { return }
        let isSame = profile?.username.lowercased() == new.username.lowercased(), made = picture.flatMap(Self.picture)
        profile = new
        if !isSame { forgetFilms() }
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try? JSONEncoder().encode(new).write(to: profileFile, options: .atomic)
        if let made {
            portrait = made
            try? picture?.write(to: portraitFile, options: .atomic)
        } else if !isSame {
            portrait = nil
            try? FileManager.default.removeItem(at: portraitFile)
        }
    }

    /// Takes away the profile, and what Letterboxd's pages left on this device.
    func signOut() async {
        (profile, portrait) = (nil, nil)
        forgetFilms()
        try? FileManager.default.removeItem(at: folder)
        await Self.pages.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast)
    }

    private func forgetFilms() {
        (films, loved, asked) = (LetterboxdFilms(), [], nil)
        finder = LetterboxdFinder(folder: folder, fetch: fetch)
        for file in [diaryFile, folder.appending(path: "Found.json")] { try? FileManager.default.removeItem(at: file) }
    }

    // MARK: The films

    /// Another one can sign in while something is on its way.
    private func isStill(_ username: String) -> Bool { profile?.username.lowercased() == username.lowercased() }

    /// Reads the newest lines of the diary, unless that was a short while ago. Whatever goes wrong only means that nothing is new.
    func refresh(atOnce: Bool = false) async {
        guard let profile, let address = profile.diary, !isPretending else { return }
        if !atOnce, let asked, Date().timeIntervalSince(asked) < 30 * 60 { return }
        asked = Date()
        if let (status, answer) = try? await fetch(address), status == 200, isStill(profile.username),
           let entries = await Task.detached(operation: { LetterboxdFeed.read(answer) }).value {
            await change { $0.take(entries) }
        }
        await findLoved()
    }

    /// Takes over the file that Letterboxd makes of everything the viewer has there.
    /// - Returns: false when it isn't such a file.
    func bringIn(_ file: Data) async -> Bool {
        let now = Date()
        guard profile != nil, let diary = await Task.detached(operation: { LetterboxdExport.read(file, on: now) }).value else { return false }
        await change { $0 = diary }
        // The feed knows who wrote what in the last minutes, and the ids of the loved ones are still to be found.
        await refresh(atOnce: true)
        return true
    }

    func rate(_ name: String, _ year: Int?, _ rating: Double) async {
        let day = LetterboxdFeed.day(Date())
        await change { $0.rate(name, year, rating, on: day) }
    }

    private func change(_ change: @escaping @Sendable (inout LetterboxdDiary) -> Void) async {
        guard let owner = profile?.username else { return }
        let before = changing
        let task = Task {
            await before?.value
            let old = films.diary
            let made = await Task.detached { () -> (LetterboxdFilms, Data?)? in
                var new = old
                change(&new)
                return new == old ? nil : (LetterboxdFilms(new), try? JSONEncoder().encode(new))
            }.value
            guard let (new, data) = made, isStill(owner) else { return }
            films = new
            try? data?.write(to: diaryFile, options: .atomic)
        }
        changing = task
        await task.value
    }

    private func findLoved() async {
        guard let owner = profile?.username else { return }
        await changing?.value
        let diary = films.diary, finder = self.finder
        let found = await Task.detached { await finder.titles(for: diary.loved) }.value
        if isStill(owner), found != loved { loved = found }
    }

    /// Letterboxd's pages keep what they need in a place of their own, so that the viewer stays signed in there.
    static let pages = WKWebsiteDataStore(forIdentifier: UUID(uuidString: "6B1F0C52-6D0B-4C39-9E0B-2B3E5C1D7A41")!)

    /// No larger than it is ever shown.
    nonisolated private static func picture(_ data: Data) -> CGImage? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        let wanted: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                                       kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: 288]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, wanted as CFDictionary)
    }

    #if DEBUG
    /// A made-up profile for looking at pages, kept nowhere.
    func pretend(_ profile: LetterboxdProfile, portrait: CGImage?, films: [LetterboxdFilm] = []) {
        isPretending = true
        (self.profile, self.portrait, self.films) = (profile, portrait, LetterboxdFilms(LetterboxdDiary(films: films, broughtIn: Date())))
    }
    #endif
}
