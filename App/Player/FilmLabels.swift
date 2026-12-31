import Foundation

/// The few words over the film that say what it is, such as "4K", "Dolby Vision" and "Atmos". They come from what the player
/// says about itself, so they are about what plays and not about what an add-on promised.
enum FilmLabels {
    /// - Parameter track: the sound track that is on, which can know more than its player says.
    static func all(_ rows: [PlaybackInfo.Row], track: TrackSound? = nil) -> [FormatBadge] {
        func value(_ name: String) -> String { rows.first { $0.name == name }?.value ?? "" }
        let picture = [size(value(tr("Video"))), light(value(tr("Range")))].compactMap { $0 }.map { FormatBadge($0) }
        return (picture + [sound(value(tr("Sound")), track)].compactMap { $0 }).map(\.withoutLine)
    }

    /// From "HEVC 3840×1600". Films are cut to all kinds of heights, so the width counts too.
    static func size(_ video: String) -> String? {
        let numbers = video.split(separator: " ").last?.split(separator: "×").compactMap { Int($0) } ?? []
        guard numbers.count == 2, numbers[0] > 0, numbers[1] > 0 else { return nil }
        // One that stands upright is as good as the same one on its side.
        let width = max(numbers[0], numbers[1]), height = min(numbers[0], numbers[1])
        return switch true {
        case width >= 7000 || height >= 4000: "8K"
        case width >= 3200 || height >= 1800: "4K"
        case width >= 2400 || height >= 1300: "1440p"
        case width >= 1700 || height >= 960: "1080p"
        case width >= 1100 || height >= 680: "720p"
        default: "SD"
        }
    }

    private static func light(_ range: String) -> String? {
        if range.hasPrefix("Dolby Vision") { return "Dolby Vision" }
        if range.hasPrefix("HDR10+") { return "HDR10+" }
        return range.hasPrefix("H") ? "HDR" : nil
    }

    /// From "Dolby Atmos", "DTS:X" and "TRUEHD 7.1". Stereo isn't worth a word.
    private static func sound(_ sound: String, _ track: TrackSound?) -> FormatBadge? {
        let words = sound.split(separator: " ").map(String.init)
        guard let first = words.first, sound != tr("None") else { return nil }
        if sound.contains("Atmos") { return FormatBadge(short: SoundFormat(height: .atmos)) }
        if sound == "DTS:X" { return FormatBadge(short: SoundFormat(height: .dtsX)) }
        var format = track.flatMap { $0.codec.isEmpty ? nil : $0.format } ?? TrackSound(codec: first).format
        // It would have said so.
        format.height = nil
        if format.speakers == 0 { format.speakers = ["5.1": 6, "6.1": 7, "7.1": 8][words.last ?? ""] ?? 0 }
        return (6...8).contains(format.speakers) ? FormatBadge(short: format) : nil
    }
}
