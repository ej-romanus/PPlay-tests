import Foundation

/// The colour that a title gives its page: the commonest strong hue of its poster, set to one brightness, so that text on it
/// is always as easy to read. Worked out once for each poster, and then kept.
enum Tint {
    /// Posters are counted at this size.
    static let width = 32, height = 48

    private static let hues = 24
    private static let ofPages = 0.0095
    private static let strongest = 0.55

    /// - Parameter pixels: red, green, blue and one unused byte for each.
    /// - Returns: `nil` for a poster without colour.
    static func of(_ pixels: [UInt8]) -> Tone? {
        var weight = [Double](repeating: 0, count: hues), across = weight, up = weight, strong = weight
        for start in stride(from: 0, to: pixels.count - 3, by: 4) {
            let (red, green, blue) = (Double(pixels[start]) / 255, Double(pixels[start + 1]) / 255, Double(pixels[start + 2]) / 255)
            let high = max(red, green, blue), low = min(red, green, blue), colour = high - low
            guard high >= 0.08, colour >= 0.04 else { continue }
            var hue = high == red ? (green - blue) / colour : high == green ? 2 + (blue - red) / colour : 4 + (red - green) / colour
            hue = (hue / 6).truncatingRemainder(dividingBy: 1)
            if hue < 0 { hue += 1 }
            let place = Int(hue * Double(hues)) % hues, sum = high + low
            weight[place] += colour
            across[place] += colour * cos(hue * 2 * .pi)
            up[place] += colour * sin(hue * 2 * .pi)
            strong[place] += colour * colour / (sum <= 1 ? sum : 2 - sum)
        }
        let count = weight.reduce(0, +)
        guard count > 0, count >= Double(pixels.count / 4) * 0.02 else { return nil }
        // A hue between two places counts for both.
        func around(_ values: [Double], _ place: Int) -> Double {
            values[(place + hues - 1) % hues] / 2 + values[place] + values[(place + 1) % hues] / 2
        }
        let place = (0..<hues).max { around(weight, $0) < around(weight, $1) }!
        var hue = atan2(around(up, place), around(across, place)) / (2 * .pi)
        if hue < 0 { hue += 1 }
        return tone(hue: hue, strength: min(strongest, around(strong, place) / around(weight, place)), brightness: ofPages)
    }

    /// - Parameters:
    ///   - hue: from 0 to 1. So is the strength.
    ///   - brightness: as `Tone.luminance` counts it.
    static func tone(hue: Double, strength: Double, brightness: Double) -> Tone {
        var low = 0.0, high = 0.5
        var found = Tone.black
        for _ in 0..<16 {
            let middle = (low + high) / 2
            found = tone(hue: hue, strength: strength, lightness: middle)
            if found.luminance < brightness { low = middle } else { high = middle }
        }
        return found
    }

    private static func tone(hue: Double, strength: Double, lightness: Double) -> Tone {
        let high = lightness * (1 + strength), low = lightness * (1 - strength)       // lightness is under a half
        func part(_ shift: Double) -> UInt8 {
            let place = (hue + shift + 1).truncatingRemainder(dividingBy: 1) * 6
            let value = place < 1 ? low + (high - low) * place : place < 3 ? high : place < 4 ? low + (high - low) * (4 - place) : low
            return UInt8((value * 255).rounded())
        }
        return Tone(red: part(1.0 / 3), green: part(0), blue: part(-1.0 / 3))
    }
}
