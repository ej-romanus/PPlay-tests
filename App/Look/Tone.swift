import Foundation

/// A colour as the themes count with it: in whole steps, so that the same maths gives the same colours as in the design.
struct Tone: Hashable, Sendable {
    var red, green, blue: UInt8
    var opacity = 1.0

    static let white = Tone("#FFFFFF"), black = Tone("#000000")

    init(red: UInt8, green: UInt8, blue: UInt8, opacity: Double = 1) {
        (self.red, self.green, self.blue, self.opacity) = (red, green, blue, opacity)
    }

    /// "#RRGGBB". Anything else is black, because these are written in the code.
    init(_ hex: String) { self = Tone(read: hex) ?? Tone(red: 0, green: 0, blue: 0) }

    /// For one that was saved.
    init?(read hex: String) {
        guard hex.count == 7, hex.first == "#", let value = UInt32(hex.dropFirst(), radix: 16) else { return nil }
        self.init(red: UInt8(value >> 16), green: UInt8(value >> 8 & 255), blue: UInt8(value & 255))
    }

    var hex: String { String(format: "#%02X%02X%02X", red, green, blue) }

    func opacity(_ value: Double) -> Tone { Tone(red: red, green: green, blue: blue, opacity: value) }

    func mixed(with other: Tone, by part: Double) -> Tone {
        func step(_ from: UInt8, _ to: UInt8) -> UInt8 {
            let value = Double(from) + (Double(to) - Double(from)) * part
            return UInt8(max(0, min(255, (value + 0.5).rounded(.down))))
        }
        return Tone(red: step(red, other.red), green: step(green, other.green), blue: step(blue, other.blue))
    }

    /// The same hue, brighter and stronger.
    func lit(by times: Double, strength: Double) -> Tone {
        let middle = (Double(red) + Double(green) + Double(blue)) / 3
        func step(_ value: UInt8) -> UInt8 { UInt8(max(0, min(255, ((middle + (Double(value) - middle) * strength) * times).rounded()))) }
        return Tone(red: step(red), green: step(green), blue: step(blue), opacity: opacity)
    }

    /// How bright it looks, from 0 to 1, as the rules for readable text count it.
    var luminance: Double {
        func light(_ value: UInt8) -> Double {
            let value = Double(value) / 255
            return value <= 0.03928 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * light(red) + 0.7152 * light(green) + 0.0722 * light(blue)
    }

    /// From 1 to 21. Words need 4.5.
    func contrast(with other: Tone) -> Double {
        let (one, two) = (luminance, other.luminance)
        return (max(one, two) + 0.05) / (min(one, two) + 0.05)
    }
}
