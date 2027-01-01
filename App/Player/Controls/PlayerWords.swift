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
        // "S1 E2", or "E2" and "E2 (14)".
        let parts = number.split(separator: " ", maxSplits: 1).map(String.init), hasSeason = number.hasPrefix("S") && parts.count > 1
        let words = hasSeason ? tr("Season \(String(parts[0].dropFirst())), episode \(String(parts[1].dropFirst()))") : tr("Episode \(String(number.dropFirst()))")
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
        let name = Spoken.name(track.label.language, variant: track.label.variant) ?? parts(of: track.name).name
        return switch track.label.kind {
        case .signs: tr("\(name), signs")
        case .commentary: TrackLabel.isExtra(track.label.title) ? track.label.title : tr("Commentary")
        case .described: tr("\(name), described")
        case .dialogue, .deaf: name
        }
    }

    /// How the picture is shown, for its button.
    static func picture(_ look: PictureLook, usual: PicturePreset = PictureSettings.preset()) -> String {
        let preset = look.preset ?? usual
        if preset != .plain { return preset.name }
        return look.colours.arePlain && (look.lift ?? .off) == .off && look.shape == .own && !look.reducesNoise ? tr("Original") : tr("Adjusted")
    }

    /// Which player has the film and why, from what it says about itself. `nil` while it says nothing.
    static func now(player: String?, range: String?, sound: String?, pick: PlayerPick, isLent: Bool = false) -> String? {
        guard let player else { return nil }
        if player == "mpv" {
            return switch pick {
            case .automatic where isLent: tr("Playing in mpv, for a shader or a sound option that Apple’s player can’t do.")
            case .automatic, .apple: tr("Playing in mpv, because Apple’s player can’t play this one.")
            case .mpv: tr("Playing in mpv, because you chose it.")
            }
        }
        if pick == .apple { return tr("Playing in Apple’s player, because you chose it.") }
        var reasons: [String] = []
        if let range {
            if range.hasPrefix("Dolby Vision") { reasons.append("Dolby Vision") } else if range.hasPrefix("H") { reasons.append("HDR") }
        }
        if let sound, ["Dolby Atmos", "DTS:X"].contains(sound) { reasons.append(sound) }
        return reasons.isEmpty ? tr("Playing in Apple’s player.") : tr("Playing in Apple’s player, for \(Words.list(reasons)).")
    }

    static func failure(hasShown: Bool, hasMore: Bool) -> String {
        if hasMore { return hasShown ? tr("This source stopped working") : tr("This source doesn’t work") }
        return hasShown ? tr("Playback stopped") : tr("It didn’t open")
    }

    /// The first seconds of a film aren't kept, so there is no place to speak of yet.
    static func failure(_ reason: String, at time: TimeInterval, hasMore: Bool) -> String {
        let place = time >= 10 ? tr("Your place at \(Clock.text(time)) is saved.") : nil
        let other = !hasMore ? nil : place == nil ? tr("Another source may work.") : tr("Another source can continue from there.")
        return [reason, place, other].compactMap { $0 }.joined(separator: " ")
    }

    static func opening(_ source: String?) -> String { source.map { tr("Opening \($0)") } ?? tr("Opening", "loading") }
}
