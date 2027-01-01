import Foundation
import Testing
@testable import PPlay

struct TintTests {
    private func poster(_ parts: [(Tone, Int)]) -> [UInt8] {
        parts.flatMap { tone, count in (0..<count).flatMap { _ in [tone.red, tone.green, tone.blue, 255] } }
    }

    @Test func theCommonestStrongHueWins() throws {
        let tint = try #require(Tint.of(poster([(Tone("#2F6FB0"), 800), (Tone("#D05020"), 300), (Tone("#808080"), 436)])))
        #expect(tint.blue > tint.green && tint.green > tint.red)
    }

    @Test func everyTintIsAsDark() throws {
        for hue in ["#FF0000", "#FFFF00", "#00FF00", "#00FFFF", "#0000FF", "#FF00FF", "#C08040"] {
            let tint = try #require(Tint.of(poster([(Tone(hue), 1536)])))
            #expect(abs(tint.luminance - 0.0095) < 0.0015, "\(hue) gave \(tint.hex)")
        }
    }

    @Test func aPosterWithoutColourHasNone() {
        #expect(Tint.of(poster([(Tone("#202020"), 700), (Tone("#F0F0F0"), 836)])) == nil)
        #expect(Tint.of(poster([(Tone("#000000"), 1520), (Tone("#FF0000"), 16)])) == nil)
        #expect(Tint.of([]) == nil)
    }

    /// Reds lie on both sides of where the hues begin.
    @Test func redsOnBothSidesCountTogether() throws {
        let tint = try #require(Tint.of(poster([(Tone("#C01020"), 500), (Tone("#C02010"), 500), (Tone("#1030C0"), 536)])))
        #expect(tint.red > tint.green && tint.red > tint.blue)
    }
}
