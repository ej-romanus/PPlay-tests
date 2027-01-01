#if os(iOS)
import AVFoundation
import UIKit

/// Finds out once for each version what this device makes of HDR, and says so in the log. On a MacBook Pro the darkest parts of every HDR film come out lighter than
/// they were made, and films made for a screen of 4000 nits darker as a whole. Whether an iPad does the same decides whether PPlay corrects it.
///
/// Small patches of known brightness lie behind the film, where nobody sees them, and the system draws a picture of them. The last row has values that
/// nothing should be left to change in: if those come back otherwise, the rest can't be trusted either.
enum LightCheck {
    private static let nits: [Double] = [0, 0.05, 0.1, 0.2, 0.5, 1, 2, 5, 10, 20, 50, 100, 203, 400, 1000, 4000]
    private static let key = "LightCheckedIn", side = 8

    static func soon(behind surface: UIView) {
        guard UserDefaults.standard.string(forKey: key) != VersionPage.number, PictureDisplay.showsHDR else { return }
        Task { @MainActor [weak surface] in
            // The screen takes a while to make room for HDR.
            try? await Task.sleep(for: .seconds(20))
            guard let surface, surface.window != nil, UIApplication.shared.applicationState == .active, UserDefaults.standard.string(forKey: key) != VersionPage.number else { return }
            // Before anything else, so that whatever goes wrong goes wrong once.
            UserDefaults.standard.set(VersionPage.number, forKey: key)
            PlayerLog.note(await look(behind: surface) ?? "HDR on this device: the system gave no picture of it")
        }
    }

    @MainActor static func look(behind surface: UIView) async -> String? {
        let rows: [(String, CVPixelBuffer?)] = [("HDR10", patches(madeFor: nil)), ("made for 1000", patches(madeFor: 1000)), ("made for 4000", patches(madeFor: 4000)), ("known", known())]
        let size = CGSize(width: nits.count * side, height: rows.count * side), view = UIView(frame: CGRect(origin: .zero, size: size))
        view.isUserInteractionEnabled = false
        view.accessibilityElementsHidden = true
        view.backgroundColor = .black
        view.center = CGPoint(x: surface.bounds.midX, y: surface.bounds.midY)
        for (at, row) in rows.enumerated() {
            guard let picture = row.1, let sample = sample(picture) else { continue }
            let layer = AVSampleBufferDisplayLayer()
            layer.frame = CGRect(x: 0, y: CGFloat(at * side), width: size.width, height: CGFloat(side))
            layer.videoGravity = .resize
            if #available(iOS 26, *) { layer.preferredDynamicRange = .high } else { layer.wantsExtendedDynamicRangeContent = true }
            view.layer.addSublayer(layer)
            layer.sampleBufferRenderer.enqueue(sample)
        }
        surface.insertSubview(view, at: 0)
        defer { view.removeFromSuperview() }
        try? await Task.sleep(for: .seconds(1.5))
        guard surface.window != nil else { return nil }
        let format = UIGraphicsImageRendererFormat()
        format.preferredRange = .extended
        format.scale = 1
        var isDrawn = false
        let picture = UIGraphicsImageRenderer(bounds: view.bounds, format: format).image { _ in isDrawn = view.drawHierarchy(in: view.bounds, afterScreenUpdates: false) }
        guard isDrawn, let values = values(picture) else { return nil }
        let words = rows.enumerated().map { at, row in
            "\(row.0) " + nits.indices.map { String(format: "%.4g", values[(at * side + side / 2) * Int(size.width) + $0 * side + side / 2] * 100) }.joined(separator: " ")
        }
        return "HDR on this device, \(PictureDisplay.lightWords(for: surface)), of \(nits.map { String(format: "%.4g", $0) }.joined(separator: " ")) nits: " + words.joined(separator: "; ")
    }

    /// Red of every dot, where 1 is the white of ordinary pictures. All patches are grey.
    private static func values(_ picture: UIImage) -> [Double]? {
        guard let image = picture.cgImage, let space = CGColorSpace(name: CGColorSpace.extendedLinearITUR_2020) else { return nil }
        let info = CGBitmapInfo.floatComponents.rawValue | CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.noneSkipLast.rawValue
        guard let context = CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 32, bytesPerRow: image.width * 16, space: space, bitmapInfo: info) else { return nil }
        context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        guard let data = context.data else { return nil }
        let all = data.bindMemory(to: Float32.self, capacity: image.width * image.height * 4)
        return (0..<image.width * image.height).map { Double(all[$0 * 4]) }
    }

    private static func buffer(_ format: OSType) -> CVPixelBuffer? {
        var made: CVPixelBuffer?
        CVPixelBufferCreate(nil, nits.count * 32, 32, format, [kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferMetalCompatibilityKey: true] as CFDictionary, &made)
        made.map { CVBufferSetAttachment($0, kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_2020, .shouldPropagate) }
        return made
    }

    /// As a film has them, and with what it says about the screen it was made for.
    private static func patches(madeFor most: Double?) -> CVPixelBuffer? {
        guard let buffer = buffer(kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange) else { return nil }
        CVPixelBufferLockBaseAddress(buffer, [])
        defer { CVPixelBufferUnlockBaseAddress(buffer, []) }
        let codes = nits.map { light in
            let y = pow(light / 10000, 0.1593017578125), code = pow((0.8359375 + 18.8515625 * y) / (1 + 18.6875 * y), 78.84375)
            return UInt16((64 + 876 * code).rounded()) << 6
        }
        for plane in 0..<2 {
            guard let start = CVPixelBufferGetBaseAddressOfPlane(buffer, plane) else { return nil }
            for y in 0..<32 / (plane + 1) {
                let row = (start + y * CVPixelBufferGetBytesPerRowOfPlane(buffer, plane)).assumingMemoryBound(to: UInt16.self)
                for x in 0..<nits.count * 32 { row[x] = plane == 0 ? codes[x / 32] : 512 << 6 }
            }
        }
        CVBufferSetAttachment(buffer, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ, .shouldPropagate)
        CVBufferSetAttachment(buffer, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_2020, .shouldPropagate)
        if let most {
            // Green, blue, red and white, the brightest and the darkest, as in a film.
            let places: [UInt16] = [13250, 34500, 7500, 3000, 34000, 16000, 15635, 16450], ends: [UInt32] = [UInt32(most * 10000), 50]
            let screen = places.reduce(into: Data()) { all, place in withUnsafeBytes(of: place.bigEndian) { all.append(contentsOf: $0) } }
            CVBufferSetAttachment(buffer, kCVImageBufferMasteringDisplayColorVolumeKey, ends.reduce(into: screen) { all, end in withUnsafeBytes(of: end.bigEndian) { all.append(contentsOf: $0) } } as CFData, .shouldPropagate)
        }
        return buffer
    }

    /// The same as half floats, where 1 is 100 nits. On the Mac they come back as they are.
    private static func known() -> CVPixelBuffer? {
        guard let buffer = buffer(kCVPixelFormatType_64RGBAHalf) else { return nil }
        CVPixelBufferLockBaseAddress(buffer, [])
        defer { CVPixelBufferUnlockBaseAddress(buffer, []) }
        guard let start = CVPixelBufferGetBaseAddress(buffer) else { return nil }
        for y in 0..<32 {
            let row = (start + y * CVPixelBufferGetBytesPerRow(buffer)).assumingMemoryBound(to: Float16.self)
            for x in 0..<nits.count * 32 { for part in 0..<4 { row[x * 4 + part] = part == 3 ? 1 : Float16(nits[x / 32] / 100) } }
        }
        CVBufferSetAttachment(buffer, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_Linear, .shouldPropagate)
        return buffer
    }

    private static func sample(_ picture: CVPixelBuffer) -> CMSampleBuffer? {
        guard let format = try? CMVideoFormatDescription(imageBuffer: picture),
              let sample = try? CMSampleBuffer(imageBuffer: picture, formatDescription: format, sampleTiming: CMSampleTimingInfo(duration: .invalid, presentationTimeStamp: .zero, decodeTimeStamp: .invalid)) else { return nil }
        let all = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: true) as? [NSMutableDictionary]
        all?.first?[kCMSampleAttachmentKey_DisplayImmediately] = true
        return sample
    }
}
#endif
