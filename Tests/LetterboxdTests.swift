import CoreGraphics
import Foundation
import ImageIO
import Testing
import UniformTypeIdentifiers
import WebKit
@testable import PPlay

@MainActor
struct LetterboxdTests {
    private let folder = FileManager.default.temporaryDirectory.appending(path: "letterboxd-\(UUID().uuidString)", directoryHint: .isDirectory)
    private let someone = LetterboxdProfile(username: "Marlow_7", name: "Marlow Finch")

    private func picture(_ size: Int = 400) throws -> Data {
        let canvas = try #require(CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                                            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
        canvas.setFillColor(red: 0.2, green: 0.6, blue: 0.4, alpha: 1)
        canvas.fill(CGRect(x: 0, y: 0, width: size, height: size))
        let data = NSMutableData(), made = try #require(canvas.makeImage())
        let file = try #require(CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil))
        CGImageDestinationAddImage(file, made, nil)
        try #require(CGImageDestinationFinalize(file))
        return data as Data
    }

    @Test func theProfileIsThereAtTheNextStart() throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let first = Letterboxd(folder: folder)
        #expect(first.profile == nil && first.portrait == nil)
        first.keep(someone, picture: try picture())
        let next = Letterboxd(folder: folder)
        #expect(next.profile == someone)
        #expect(next.portrait?.width == 288)
    }

    @Test func thePictureStaysOnlyWithItsOwner() throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        let letterboxd = Letterboxd(folder: folder)
        letterboxd.keep(someone, picture: try picture())
        letterboxd.keep(LetterboxdProfile(username: "marlow_7", name: "Marlow"))
        #expect(letterboxd.portrait != nil && letterboxd.profile?.name == "Marlow")
        letterboxd.keep(someone, picture: Data("not a picture".utf8))
        #expect(letterboxd.portrait != nil)
        letterboxd.keep(LetterboxdProfile(username: "other", name: "Other"))
        #expect(letterboxd.portrait == nil && Letterboxd(folder: folder).portrait == nil)
    }

    @Test func damagedFilesCountAsNobody() throws {
        defer { try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try Data("{\"username\": \"../x\", \"name\": \"X\"}".utf8).write(to: folder.appending(path: "Profile.json"))
        #expect(Letterboxd(folder: folder).profile == nil)
    }

    @Test func onlyRealUsernamesMakeAnAddress() {
        #expect(LetterboxdProfile.page(of: "Marlow_7")?.absoluteString == "https://letterboxd.com/marlow_7/")
        for name in ["", "a", "a/b", "a b", "..", "marlow?x=1"] { #expect(LetterboxdProfile.page(of: name) == nil) }
    }

    @Test func knowsLetterboxdFromOthers() throws {
        func address(_ text: String) throws -> URL { try #require(URL(string: text)) }
        #expect(LetterboxdVisit.isLetterboxd(try address("https://letterboxd.com/sign-in/")))
        #expect(!LetterboxdVisit.isLetterboxd(try address("http://letterboxd.com/")))
        #expect(!LetterboxdVisit.isLetterboxd(try address("https://notletterboxd.com/")))
        #expect(!LetterboxdVisit.isLetterboxd(try address("https://letterboxd.com.example/")))
        #expect(LetterboxdVisit.isPicture(try address("https://a.ltrbxd.com/resized/avatar/x.jpg")))
        #expect(!LetterboxdVisit.isPicture(try address("https://pictures.example/avatar/x.jpg")))
        #expect(LetterboxdVisit.isProfile(try address("https://letterboxd.com/marlow_7/"), of: "Marlow_7"))
        #expect(!LetterboxdVisit.isProfile(try address("https://letterboxd.com/marlow_7/films/"), of: "Marlow_7"))
        #expect(!LetterboxdVisit.isProfile(try address("https://letterboxd.com/someone/"), of: "Marlow_7"))
    }

    @Test func readsWhoIsSignedIn() throws {
        func cookie(_ name: String, _ value: String, _ domain: String) throws -> HTTPCookie {
            try #require(HTTPCookie(properties: [.name: name, .value: value, .domain: domain, .path: "/"]))
        }
        let right = try cookie("letterboxd.signed.in.as", "Marlow_7", ".letterboxd.com")
        #expect(LetterboxdVisit.username(in: [try cookie("other", "x", ".letterboxd.com"), right]) == "Marlow_7")
        #expect(LetterboxdVisit.username(in: [try cookie("letterboxd.signed.in.as", "Marlow_7", ".films.example")]) == nil)
        #expect(LetterboxdVisit.username(in: [try cookie("letterboxd.signed.in.as", "", ".letterboxd.com")]) == nil)
        #expect(LetterboxdVisit.username(in: []) == nil)
    }

    @Test func takesTheProfilesOwnPicture() async throws {
        let found = try await read("""
        <header><div class="nav-account"><img src="https://pictures.invalid/avatar/small.jpg" alt="Marlow"></div></header>
        <div class="reviews"><a class="avatar"><img src="https://pictures.invalid/avatar/friend.jpg" alt="Friend"></a></div>
        <div class="profile-avatar"><span class="avatar"><img src="https://pictures.invalid/avatar/large.jpg" alt="Marlow Finch"></span></div>
        """)
        #expect(found == .init(name: "Marlow Finch", picture: URL(string: "https://pictures.invalid/avatar/large.jpg")))
    }

    @Test func leavesTheFacesOfOthersAlone() async throws {
        let found = try await read("""
        <div class="reviews"><a class="avatar"><img src="https://pictures.invalid/avatar/friend.jpg" alt="Friend"></a></div>
        """)
        #expect(found == .init(name: nil, picture: nil))
    }

    private func read(_ page: String) async throws -> LetterboxdVisit.Found {
        let settings = WKWebViewConfiguration()
        settings.websiteDataStore = .nonPersistent()
        let view = WKWebView(frame: CGRect(x: 0, y: 0, width: 400, height: 400), configuration: settings)
        view.loadHTMLString("<html><body>\(page)<p id=\"end\"></p></body></html>", baseURL: nil)
        for _ in 0..<200 {
            if (try? await view.evaluateJavaScript("document.getElementById('end') !== null")) as? Bool == true { break }
            try await Task.sleep(for: .milliseconds(50))
        }
        return await LetterboxdVisit.read(view)
    }
}
