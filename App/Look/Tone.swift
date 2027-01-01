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

    /// The same hue and brightness, no stronger than this. Measured in OKLab, where one strength looks alike in every hue: blue and red
    /// shout there at a strength that is quiet in a green.
    func softened(chroma most: Double) -> Tone {
        func light(_ value: UInt8) -> Double {
            let value = Double(value) / 255
            return value <= 0.04045 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4)
        }
        func step(_ light: Double) -> UInt8 {
            let value = light <= 0.0031308 ? light * 12.92 : 1.055 * pow(light, 1 / 2.4) - 0.055
            return UInt8(max(0, min(255, (value * 255).rounded())))
        }
        let (r, g, b) = (light(red), light(green), light(blue))
        let long = cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
        let middle = cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
        let short = cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
        var across = 1.9779984951 * long - 2.4285922050 * middle + 0.4505937099 * short
        var up = 0.0259040371 * long + 0.7827717662 * middle - 0.8086757660 * short
        let chroma = hypot(across, up)
        guard chroma > most else { return self }
        let bright = 0.2104542553 * long + 0.7936177850 * middle - 0.0040720468 * short
        (across, up) = (across * most / chroma, up * most / chroma)
        let l = pow(bright + 0.3963377774 * across + 0.2158037573 * up, 3)
        let m = pow(bright - 0.1055613458 * across - 0.0638541728 * up, 3)
        let s = pow(bright - 0.0894841775 * across - 1.2914855480 * up, 3)
        return Tone(red: step(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s), green: step(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
                    blue: step(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s), opacity: opacity)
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
