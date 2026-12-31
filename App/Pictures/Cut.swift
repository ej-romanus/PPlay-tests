import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// How a picture is to be shown. The store makes exactly this once, so that scrolling only moves finished pictures.
struct Cut: Hashable, Sendable {
    /// In points.
    var size: CGSize
    /// Pixels in a point.
    var scale: Double
    var corner = 0.0
    /// Round bites out of the corners, in points.
    var notch = 0.0
    var border: Theme.Border?
    /// The part that stays when the picture has another shape, from 0 to 1.
    var anchor = CGPoint(x: 0.5, y: 0.5)
    /// A title's own lettering. All of it is shown, as large as it goes in `size`, and nothing of the room around it.
    var isLogo = false
    /// All of the picture is shown, as large as it goes in `size`.
    var keepsShape = false
    /// Goes over into the page, see `Melt`.
    var melts = false

    /// Names it among the stored pictures.
    var key: String {
        let sizes = [size.width, size.height, scale, corner, notch, border?.width ?? 0, anchor.x, anchor.y].map { String(format: "%g", $0) }.joined(separator: "_")
        let ways = (isLogo ? "_logo" : "") + (keepsShape ? "_whole" : "") + (melts ? "_melt" : "")
        let line = border.map { $0.tone.hex + ($0.tone.opacity < 1 ? String(format: "_%g", $0.tone.opacity) : "") } ?? ""
        return sizes + line + ways
    }

    var isWhole: Bool { corner == 0 && notch == 0 && !melts }

    /// Draws the picture. Takes a few milliseconds, so never on the main thread.
    func make(from picture: CGImageSource) -> CGImage? {
        if isLogo { return TitleLettering.make(from: picture, width: size.width * scale, height: size.height * scale) }
        var width = Int((size.width * scale).rounded()), height = Int((size.height * scale).rounded())
        guard width > 0, height > 0, let known = CGImageSourceCopyPropertiesAtIndex(picture, 0, nil) as? [CFString: Any],
              var wide = known[kCGImagePropertyPixelWidth] as? Double, var high = known[kCGImagePropertyPixelHeight] as? Double, wide > 0, high > 0
        else { return nil }
        if let turned = known[kCGImagePropertyOrientation] as? Int, turned > 4 { swap(&wide, &high) }
        if keepsShape {
            // More pixels than it has show nothing more.
            let fit = min(Double(width) / wide, Double(height) / high, 1)
            (width, height) = (max(1, Int((wide * fit).rounded())), max(1, Int((high * fit).rounded())))
        }
        // Decoding straight to the size that is needed takes much less time and memory than the whole picture.
        let fill = max(Double(width) / wide, Double(height) / high)
        guard let small = CGImageSourceCreateThumbnailAtIndex(picture, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: min(max(wide, high), (max(wide, high) * fill).rounded(.up)),
        ] as CFDictionary) else { return nil }
        guard let canvas = Self.canvas(width, height, isWhole: isWhole) else { return nil }
        canvas.interpolationQuality = .high
        let area = CGRect(x: 0, y: 0, width: width, height: height)
        if let shape = shape(in: area) {
            canvas.addPath(shape)
            canvas.clip()
        }
        let drawn = CGSize(width: wide * fill, height: high * fill)
        // CoreGraphics counts from below.
        let anchor = anchor(of: CGSize(width: wide, height: high))
        canvas.draw(small, in: CGRect(x: (area.width - drawn.width) * anchor.x, y: (area.height - drawn.height) * (1 - anchor.y),
                                      width: drawn.width, height: drawn.height))
        if let border {
            // Half of the line falls outside, and is cut off.
            canvas.setLineWidth(border.width * scale * 2)
            canvas.setStrokeColor(red: Double(border.tone.red) / 255, green: Double(border.tone.green) / 255, blue: Double(border.tone.blue) / 255,
                                  alpha: border.tone.opacity)
            canvas.addPath(shape(in: area) ?? CGPath(rect: area, transform: nil))
            canvas.strokePath()
        }
        if melts { Melt.melt(canvas, width, height) }
        return canvas.makeImage()
    }

    /// Where a poster stands in for wide artwork, its upper edge is only sky or lettering, and the faces are below that.
    func anchor(of picture: CGSize) -> CGPoint {
        anchor.y == 0 && picture.height > picture.width && size.width > size.height ? CGPoint(x: anchor.x, y: 0.4) : anchor
    }

    private func shape(in area: CGRect) -> CGPath? {
        if notch > 0 {
            let bite = notch * scale, path = CGMutablePath()
            path.move(to: CGPoint(x: bite, y: 0))
            path.addLine(to: CGPoint(x: area.maxX - bite, y: 0))
            path.addArc(center: CGPoint(x: area.maxX, y: 0), radius: bite, startAngle: .pi, endAngle: .pi / 2, clockwise: true)
            path.addLine(to: CGPoint(x: area.maxX, y: area.maxY - bite))
            path.addArc(center: CGPoint(x: area.maxX, y: area.maxY), radius: bite, startAngle: -.pi / 2, endAngle: .pi, clockwise: true)
            path.addLine(to: CGPoint(x: bite, y: area.maxY))
            path.addArc(center: CGPoint(x: 0, y: area.maxY), radius: bite, startAngle: 0, endAngle: -.pi / 2, clockwise: true)
            path.addLine(to: CGPoint(x: 0, y: bite))
            path.addArc(center: .zero, radius: bite, startAngle: .pi / 2, endAngle: 0, clockwise: true)
            path.closeSubpath()
            return path
        }
        guard corner > 0 else { return nil }
        let corner = min(corner * scale, area.width / 2, area.height / 2)
        return CGPath(roundedRect: area, cornerWidth: corner, cornerHeight: corner, transform: nil)
    }

    static func canvas(_ width: Int, _ height: Int, isWhole: Bool) -> CGContext? {
        CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                  bitmapInfo: CGBitmapInfo.byteOrder32Little.rawValue | (isWhole ? CGImageAlphaInfo.noneSkipFirst : .premultipliedFirst).rawValue)
    }
}

extension Tint {
    static func of(_ picture: CGImageSource) -> Tone? {
        guard let small = CGImageSourceCreateThumbnailAtIndex(picture, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: height * 2,
        ] as CFDictionary) else { return nil }
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        let drawn = pixels.withUnsafeMutableBytes { memory in
            guard let canvas = CGContext(data: memory.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                         space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return false }
            canvas.interpolationQuality = .medium
            canvas.draw(small, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        return drawn ? of(pixels) : nil
    }
}

extension Cut {
    /// A poster's, in the shape that the theme gives it.
    init(poster size: CGSize, scale: Double, theme: Theme) {
        self.init(size: size, scale: scale)
        (corner, notch, border) = (theme.posterCorner, theme.notch, theme.posterBorder ?? theme.pictureEdge(scale: scale))
    }
}
