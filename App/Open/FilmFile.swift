import Foundation
import UniformTypeIdentifiers

/// A film that is a file of the viewer's: opened from the Files app or the Finder, dropped onto the window, or picked in PPlay.
enum FilmFile {
    static let endings = Array(TorrentFile.videos).sorted()
    static let subtitles: Set = ["srt", "ass", "ssa", "vtt", "sub", "sup"]
    static var types: [UTType] { [.movie, .video] + endings.compactMap { UTType(filenameExtension: $0) } }

    static func isSubtitles(_ file: URL) -> Bool { subtitles.contains(file.pathExtension.lowercased()) }

    /// With the subtitles that lie beside it under the same name, such as "Film.srt" and "Film.de.srt". Only the Mac lets an app see those.
    static func item(_ file: URL, start: TimeInterval = 0) -> PlayerItem {
        var item = PlayerItem(url: file, title: LinkParser.title(for: file), start: start)
        let name = file.deletingPathExtension().lastPathComponent
        let there = (try? FileManager.default.contentsOfDirectory(at: file.deletingLastPathComponent(), includingPropertiesForKeys: nil)) ?? []
        item.subtitles = there.filter(isSubtitles).sorted { $0.lastPathComponent < $1.lastPathComponent }.compactMap { each in
            let own = each.deletingPathExtension().lastPathComponent
            guard own == name || own.hasPrefix("\(name).") else { return nil }
            // "de" of "Film.de", and nothing of "Film.forced".
            let language = own.dropFirst(name.count + 1).split(separator: ".").first.map(String.init) ?? ""
            return PlayerItem.Subtitle(url: each, title: each.lastPathComponent, language: 2...3 ~= language.count ? language.lowercased() : "")
        }
        return item
    }

    /// The Files app lets PPlay read a file for as long as it says that it does.
    @MainActor private static var held: URL?

    @MainActor static func hold(_ file: URL) {
        held?.stopAccessingSecurityScopedResource()
        held = file.startAccessingSecurityScopedResource() ? file : nil
    }
}

extension Stage {
    /// Plays the viewer's own file.
    func play(file: URL, _ recents: RecentLinks) {
        close()
        FilmFile.hold(file)
        #if os(macOS)
        let item = FilmFile.item(file, start: recents.open(file).start)
        play(item, from: recents)
        #else
        // Where it is can't be kept: the next time PPlay may not look there.
        play(FilmFile.item(file), onVideo: { _ in }, onProgress: { _, _ in })
        #endif
    }
}
