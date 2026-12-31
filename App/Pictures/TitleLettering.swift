import CoreGraphics
import Foundation
import ImageIO

/// A film's or series' own lettering. Add-ons send it as a picture in which only the letters are there, often with much empty
/// room around them.
enum TitleLettering {
    /// What the pixels tell.
    struct Look: Equatable {
        /// Where the letters are, from 0 to 1, counted from the upper left.
        var area: CGRect
        /// They would be lost on the dark side of the artwork.
        var isDark: Bool
    }

    /// It is looked at in this size.
    private static let glance = 320.0
    /// A small one gets no larger than this, because it would look worn beside the sharp text.
    private static let growth = 1.6

    /// The letters alone, as large as they go in a box of so many pixels. `nil` for a picture that isn't lettering, such as
    /// one with a background of its own.
    static func make(from source: CGImageSource, width: Double, height: Double) -> CGImage? {
        guard let whole = CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: 1600,
        ] as CFDictionary), let look = look(at: whole) else { return nil }
        let size = CGSize(width: whole.width, height: whole.height)
        let part = CGRect(x: look.area.minX * size.width, y: look.area.minY * size.height,
                          width: look.area.width * size.width, height: look.area.height * size.height).integral
        guard part.width >= 40, part.height >= 8, let letters = whole.cropping(to: part) else { return nil }
        let fit = min(width / part.width, height / part.height, growth)
        let area = CGRect(x: 0, y: 0, width: max(1, (part.width * fit).rounded()), height: max(1, (part.height * fit).rounded()))
        guard let canvas = Cut.canvas(Int(area.width), Int(area.height), isWhole: false) else { return nil }
        canvas.interpolationQuality = .high
        canvas.draw(letters, in: area)
        if look.isDark {
            canvas.setBlendMode(.sourceIn)
            canvas.setFillColor(red: 1, green: 1, blue: 1, alpha: 1)
            canvas.fill(area)
        }
        return canvas.makeImage()
    }

    private static func look(at picture: CGImage) -> Look? {
        let small = min(1, glance / Double(max(picture.width, picture.height)))
        let width = max(1, Int(Double(picture.width) * small)), height = max(1, Int(Double(picture.height) * small))
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        let isDrawn = pixels.withUnsafeMutableBytes { memory in
            guard let canvas = CGContext(data: memory.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                         space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
            canvas.interpolationQuality = .medium
            canvas.draw(picture, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        return isDrawn ? look(at: pixels, width: width) : nil
    }

    /// - Parameter pixels: red, green and blue times how much is there, and how much is there, from the upper left.
    static func look(at pixels: [UInt8], width: Int) -> Look? {
        let height = pixels.count / 4 / max(1, width)
        var left = width, right = -1, top = height, bottom = -1, there = 0, bright = 0
        for y in 0..<height {
            for x in 0..<width {
                let at = (y * width + x) * 4, cover = pixels[at + 3]
                guard cover > 24 else { continue }
                (left, right, top, bottom) = (min(left, x), max(right, x), min(top, y), max(bottom, y))
                guard cover > 127 else { continue }
                there += 1
                func light(_ part: Int) -> Double {
                    let value = Double(pixels[at + part]) / Double(cover)
                    return value * value
                }
                if 0.2126 * light(0) + 0.7152 * light(1) + 0.0722 * light(2) > 0.07 { bright += 1 }
            }
        }
        guard there > 0 else { return nil }
        let filled = Double(there) / Double((right - left + 1) * (bottom - top + 1))
        // A whole box has a background of its own.
        guard filled < 0.96 else { return nil }
        // One pixel more on each side, because the edges are soft.
        (left, right, top, bottom) = (max(0, left - 1), min(width - 1, right + 1), max(0, top - 1), min(height - 1, bottom + 1))
        return Look(area: CGRect(x: Double(left) / Double(width), y: Double(top) / Double(height),
                                 width: Double(right - left + 1) / Double(width), height: Double(bottom - top + 1) / Double(height)),
                    // Letters on a dark box would turn into a white box.
                    isDark: Double(bright) < Double(there) * 0.15 && filled < 0.8)
    }
}
