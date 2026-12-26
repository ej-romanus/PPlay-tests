import Foundation
import Testing
@testable import PPlay

struct AddressTests {
    @Test(arguments: [
        // An add-on with two options, and an episode.
        ("https://a.example/sort=size|quality=480p/stream/series/tt1%3A2%3A5.json",
         "https://a.example/sort=size%7Cquality=480p/stream/series/tt1%3A2%3A5.json"),
        ("https://a.example/get/A%20Show%20[1080p].mkv?key=a%2Fb", "https://a.example/get/A%20Show%20%5B1080p%5D.mkv?key=a%2Fb"),
        ("https://a.example/A Show.mkv", "https://a.example/A%20Show.mkv"),
        ("https://a.example/100%.mkv?a={b}", "https://a.example/100%25.mkv?a=%7Bb%7D"),
        ("https://a.example/é%C3%A9", "https://a.example/%C3%A9%C3%A9"),
        ("http://[::1]:8080/a|b", "http://[::1]:8080/a%7Cb"),
        // Nothing to do.
        ("https://a.example/tt1%3A2%3A5.json?x=1&y=2#z", "https://a.example/tt1%3A2%3A5.json?x=1&y=2#z"),
    ]) func onlyWhatIsInvalidIsEncoded(address: String, sent: String) {
        #expect(URL(address: address)?.absoluteString == sent)
    }

    @Test func nothingIsNoAddress() { #expect(URL(address: "") == nil) }
}
