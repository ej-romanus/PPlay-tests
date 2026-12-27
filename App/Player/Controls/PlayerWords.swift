import Foundation

/// The sentences in the player that depend on what it does.
enum PlayerWords {
    static func speed(_ value: Double) -> String { "\(value.formatted())×" }

    /// "S1:E2 “Night Shift”" from "S1 E2, Night Shift". What isn't an episode stays as it is.
    static func episode(_ detail: String) -> String {
        guard let (number, name) = numbered(detail) else { return detail }
        return number.replacing(" E", with: ":E") + (name.isEmpty ? "" : " “\(name)”")
    }

    /// "Season 1, episode 2: Night Shift"
    static func spelled(_ detail: String) -> String {
        guard let (number, name) = numbered(detail) else { return detail }
        let words = number.replacing("S", with: "Season ", maxReplacements: number.hasPrefix("S") ? 1 : 0)
            .replacing(" E", with: ", episode ").replacing("E", with: "Episode ")
        return words + (name.isEmpty ? "" : ": \(name)")
    }

    /// Its number, such as "S1 E2" or "E2", and its name.
    private static func numbered(_ detail: String) -> (String, String)? {
        guard detail.prefixMatch(of: #/(S\d+ )?E\d+/#) != nil else { return nil }
        guard let comma = detail.range(of: ", ") else { return (detail, "") }
        return (String(detail[..<comma.lowerBound]), String(detail[comma.upperBound...]))
    }

    /// The name of a track, and what else is known of it.
    static func parts(of track: String) -> (name: String, rest: String) {
        guard let comma = track.range(of: ", ") else { return (track, "") }
        return (String(track[..<comma.lowerBound]), String(track[comma.lowerBound...]))
    }

    /// A track in a word or two, for its button.
    static func short(_ track: PlayerTrack) -> String {
        let name = Spoken.name(track.label.language) ?? parts(of: track.name).name
        return switch track.label.kind {
        case .signs: "\(name), signs"
        case .commentary: "Commentary"
        case .described: "\(name), described"
        case .dialogue, .deaf: name
        }
    }

    /// How the picture is shown, for its button.
    static func picture(_ look: PictureLook, usual: PicturePreset = PictureSettings.preset()) -> String {
        let preset = look.preset ?? usual
        if preset != .plain { return preset.name }
        return look.colours.arePlain && (look.lift ?? .off) == .off && look.shape == .own && !look.reducesNoise ? "Original" : "Adjusted"
    }

    /// Which player has the film and why, from what it says about itself. `nil` while it says nothing.
    static func now(player: String?, range: String?, sound: String?, pick: PlayerPick, isLent: Bool = false) -> String? {
        guard let player else { return nil }
        if player == "mpv" {
            let isPlain = range == nil || range == "SDR" || range == "Not started"
            return switch pick {
            case .automatic where isLent: "Playing in mpv, for a shader or a sound option that Apple’s player can’t do."
            case .automatic where isPlain: "Playing in mpv. It plays what Apple’s player can’t, and enlarges small films better."
            case .automatic: "Playing in mpv, because Apple’s player can’t play this film."
            case .apple: "Playing in mpv, because Apple’s player can’t play this film."
            case .mpv: "Playing in mpv, because you chose it."
            }
        }
        if pick == .apple { return "Playing in Apple’s player, because you chose it." }
        var reasons: [String] = []
        if let range {
            if range.hasPrefix("Dolby Vision") { reasons.append("Dolby Vision") } else if range.hasPrefix("H") { reasons.append("HDR") }
        }
        if let sound, ["Dolby Atmos", "DTS:X"].contains(sound) { reasons.append(sound) }
        return reasons.isEmpty ? "Playing in Apple’s player." : "Playing in Apple’s player, for \(reasons.joined(separator: " and "))."
    }

    static func failure(hasShown: Bool, hasMore: Bool) -> String {
        if hasMore { return hasShown ? "This source stopped working" : "This source doesn’t work" }
        return hasShown ? "The film stopped" : "The film didn’t open"
    }

    /// The first seconds of a film aren't kept, so there is no place to speak of yet.
    static func failure(_ reason: String, at time: TimeInterval, hasMore: Bool) -> String {
        let place = time >= 10 ? "Your place at \(Clock.text(time)) is saved." : nil
        let other = !hasMore ? nil : place == nil ? "Another source may work." : "Another source carries on from there."
        return [reason, place, other].compactMap { $0 }.joined(separator: " ")
    }

    static func opening(_ source: String?) -> String { source.map { "Opening \($0)" } ?? "Opening the film" }
}
