import CoreText
import Foundation
import UniformTypeIdentifiers

/// Fonts that the viewer added for subtitles. They lie in the folder that both players read.
enum OwnFonts {
    enum Problem: LocalizedError {
        case notFont

        var errorDescription: String? { tr("That file isn’t a font. Fonts end in .ttf, .otf or .ttc.") }
    }

    static let folder = URL(filePath: MPVConfigManager.shared().fontsDirectory, directoryHint: .isDirectory)
    static let types = [UTType.font]

    /// Their families, by name. The system knows them after this, so text can be shown in them.
    static func families() -> [String] { MPVConfigManager.shared().availableCustomFontNames().filter { !SubtitleLook.fonts.contains($0) } }

    /// - Returns: the family it belongs to.
    static func add(from file: URL) throws -> String {
        let allowed = file.startAccessingSecurityScopedResource()
        defer { if allowed { file.stopAccessingSecurityScopedResource() } }
        guard ["ttf", "otf", "ttc"].contains(file.pathExtension.lowercased()), let family = family(of: file) else { throw Problem.notFont }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let copy = folder.appending(path: file.lastPathComponent)
        if copy.standardizedFileURL != file.standardizedFileURL {
            let data = try Data(contentsOf: file)
            // The system reads a font again only when it was forgotten first.
            CTFontManagerUnregisterFontsForURL(copy as CFURL, .process, nil)
            try data.write(to: copy, options: .atomic)
        }
        CTFontManagerRegisterFontsForURL(copy as CFURL, .process, nil)
        return family
    }

    /// All files of that family.
    static func delete(_ family: String) {
        for file in (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? [] where self.family(of: file) == family {
            CTFontManagerUnregisterFontsForURL(file as CFURL, .process, nil)
            try? FileManager.default.removeItem(at: file)
        }
    }

    static func family(of file: URL) -> String? {
        let fonts = CTFontManagerCreateFontDescriptorsFromURL(file as CFURL) as? [CTFontDescriptor]
        return fonts?.lazy.compactMap { CTFontDescriptorCopyAttribute($0, kCTFontFamilyNameAttribute) as? String }.first { !$0.isEmpty }
    }
}
