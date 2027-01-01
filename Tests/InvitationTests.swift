import Foundation
import Testing
@testable import PPlay

struct InvitationTests {
    @Test(arguments: [
        "https://addon.example/manifest.json", "https://torrentio.strem.fun/providers=yts,eztv|sort=size|qualityfilter=cam/manifest.json",
    ]) func addressesWithNothingOfAnyoneGo(address: String) { #expect(Addon.isShareable(address)) }

    @Test(arguments: [
        "https://torrentio.strem.fun/sort=size|realdebrid=ABCDEF/manifest.json", "https://addon.example/eyJrZXkiOiJhIn0/manifest.json", "https://addon.example/someone/manifest.json",
        "https://addon.example/manifest.json?key=1", "https://me:secret@addon.example/manifest.json", "https://addon.example/manifest.json#a", "http://192.168.1.4:7000/manifest.json",
        "http://nas.local/manifest.json", "http://localhost:7000/manifest.json", "http://[::1]/manifest.json", "https://box.tail1234.ts.net/manifest.json", "https://addon.example/sort=size/other/manifest.json",
        "stremio://addon.example/manifest.json", "nonsense", "",
    ]) func addressesThatCanHoldAKeyStay(address: String) { #expect(!Addon.isShareable(address)) }

    /// What one sends is what the other can paste.
    @Test func aFriendFindsEveryAddOnInTheMessage() {
        let addons = ["https://one.example/manifest.json", "https://two.example/sort=size|limit=5/manifest.json"]
        #expect(AddonLinks.all(in: Invitation(addons: addons).text) == addons)
        #expect(AddonLinks.all(in: "<https://one.example/manifest.json>, https://one.example/manifest.json and stremio://two.example/manifest.json.")
            == ["https://one.example/manifest.json", "stremio://two.example/manifest.json"])
        #expect(AddonLinks.all(in: Invitation(addons: []).text).isEmpty)
    }

    @Test func itSaysWhereTheFilesAre() {
        #expect(Invitation(addons: []).text.contains("https://github.com/ej-romanus/PPlay-mac/releases/tag/ipad-1397."))
        #expect(Invitation(addons: [], touchPage: NewVersion.page(1500)).text.contains("releases/tag/ipad-1500."))
        #expect(Invitation(addons: []).text.contains("https://github.com/ej-romanus/PPlay-mac, "))
    }

    /// What everyone begins with is no news to a friend, and nobody has a key in it.
    @Test func onlyTheViewersOwnAreShared() {
        func addon(_ address: String, isOfficial: Bool) -> Addon {
            Addon(url: address, name: "Films", version: "1", types: [], fixed: false, configurable: false, mustConfigure: false, official: isOfficial)
        }
        let own = Invitation.own([addon("https://watchhub.strem.io/manifest.json", isOfficial: true), addon("https://one.example/manifest.json", isOfficial: false),
                                  addon("https://two.example/key/manifest.json", isOfficial: false)])
        #expect(own.can.map(\.url) == ["https://one.example/manifest.json"] && own.cannot.map(\.url) == ["https://two.example/key/manifest.json"])
    }

    @Test(arguments: [("stremio://one.example/manifest.json", true), ("https://one.example/a/manifest.json", true), ("https://one.example/film.mkv", false),
                      ("magnet:?xt=urn:btih:a", false), ("manifest.json", false), ("stremio:///manifest.json", false), ("", false)])
    func tellsAnAddOnFromAnotherLink(text: String, isAddon: Bool) { #expect(AddonLinks.isAddon(text) == isAddon) }

    @Test func oneAddressIsNoMessage() { #expect(AddonLinks.all(in: " https://one.example/manifest.json\n").isEmpty) }
}
