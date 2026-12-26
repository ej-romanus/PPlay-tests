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

    static func page(of username: String) -> URL? {
        guard isUsername(username) else { return nil }
        return URL(string: "https://letterboxd.com/\(username.lowercased())/")
    }

    static func isUsername(_ text: String) -> Bool { text.wholeMatch(of: #/[A-Za-z0-9_]{2,30}/#) != nil }
}

/// The viewer's profile on Letterboxd: only the name and the picture, which stands in the corner that leads to Settings.
///
/// The viewer signs in on Letterboxd's own page (`LetterboxdVisit`). PPlay asks Letterboxd nothing by itself. Main thread only.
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

    private let folder: URL
    private var profileFile: URL { folder.appending(path: "Profile.json") }
    private var portraitFile: URL { folder.appending(path: "Portrait") }

    init(folder: URL) {
        self.folder = folder
        guard let data = try? Data(contentsOf: profileFile), let saved = try? JSONDecoder().decode(LetterboxdProfile.self, from: data),
              LetterboxdProfile.isUsername(saved.username) else { return }
        profile = saved
        portrait = (try? Data(contentsOf: portraitFile)).flatMap(Self.picture)
    }

    /// - Parameter picture: As it came from Letterboxd. Without one, the last picture stays if the profile is the same.
    func keep(_ new: LetterboxdProfile, picture: Data? = nil) {
        guard LetterboxdProfile.isUsername(new.username) else { return }
        let isSame = profile?.username.lowercased() == new.username.lowercased(), made = picture.flatMap(Self.picture)
        profile = new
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
        try? FileManager.default.removeItem(at: folder)
        await Self.pages.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast)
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
    func pretend(_ profile: LetterboxdProfile, portrait: CGImage?) { (self.profile, self.portrait) = (profile, portrait) }
    #endif
}
