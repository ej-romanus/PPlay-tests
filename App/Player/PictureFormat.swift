import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// What kind of file a saved frame is.
enum PictureFormat: String, CaseIterable, Identifiable {
    case png, jpeg, heic, tiff

    static let key = "FrameFormat"

    /// Those that this device can write.
    static let all = {
        let known = Set(CGImageDestinationCopyTypeIdentifiers() as? [String] ?? [])
        return allCases.filter { known.contains($0.type.identifier) }
    }()

    static var chosen: Self {
        get { UserDefaults.standard.string(forKey: key).flatMap(Self.init(rawValue:)).flatMap { all.contains($0) ? $0 : nil } ?? .png }
        set { UserDefaults.standard.set(newValue.rawValue, forKey: key) }
    }

    init?(file: URL) {
        guard let format = Self.allCases.first(where: { $0.ending == file.pathExtension.lowercased() }) else { return nil }
        self = format
    }

    var id: Self { self }
    var name: String { rawValue.uppercased() }
    var ending: String { self == .jpeg ? "jpg" : rawValue }

    /// What it is good for, for the menu.
    func note(ofHDR: Bool) -> String {
        switch self {
        case .heic where ofHDR: tr("Keeps the film’s HDR")
        case .png: tr("Exactly the frame")
        case .jpeg: tr("Opens everywhere")
        case .heic: tr("The smallest file")
        case .tiff: tr("For editing")
        }
    }

    /// Nobody sees the difference at this one. `nil` where every dot stays as it is.
    var quality: Double? { self == .jpeg || self == .heic ? 0.95 : nil }

    private var type: UTType {
        switch self {
        case .png: .png
        case .jpeg: .jpeg
        case .heic: .heic
        case .tiff: .tiff
        }
    }

    /// The name of the file says which format it gets.
    static func write(_ picture: CGImage, to file: URL) async -> Bool {
        await Task.detached(priority: .userInitiated) {
            guard let format = PictureFormat(file: file), let target = CGImageDestinationCreateWithURL(file as CFURL, format.type.identifier as CFString, 1, nil) else { return false }
            var options: [CFString: Any] = [:]
            if let quality = format.quality { options[kCGImageDestinationLossyCompressionQuality] = quality }
            // TIFF as well keeps every dot as it is, and yet gets smaller (5 is LZW).
            if format == .tiff { options[kCGImagePropertyTIFFDictionary] = [kCGImagePropertyTIFFCompression: 5] }
            CGImageDestinationAddImage(target, picture, options as CFDictionary)
            return CGImageDestinationFinalize(target)
        }.value
    }
}
