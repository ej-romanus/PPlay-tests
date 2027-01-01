import Foundation

/// Services that fetch a film first answer with a short clip that says so. It isn't the film, so nobody has watched anything.
enum StandInClip {
    /// - Parameters:
    ///   - name: the file's, as far as its address says.
    ///   - isKnown: a film or episode with a number in the lists, and none of those is as short as a clip.
    static func isOne(_ name: String, length: TimeInterval, isKnown: Bool) -> Bool {
        guard length > 0, length <= 60 else { return false }
        if isKnown, length <= 30 { return true }
        let words = #"^(?:torrent[ ._-]*)?(?:downloading|being[ ._-]*downloaded|not[ ._-]*cached|uncached|download[ ._-]*to[ ._-]*debrid|debrid[ ._-]*error)$"#
        let stem = (name as NSString).lastPathComponent as NSString
        return stem.deletingPathExtension.range(of: words, options: [.regularExpression, .caseInsensitive]) != nil
    }

    /// A trailer or a hoax under the film's name. Catalogues are a few minutes off, and never by this much.
    static func isTooShort(_ length: TimeInterval, for expected: TimeInterval) -> Bool { length > 0 && expected >= 40 * 60 && length < expected * 0.15 }

    /// A film or an episode is larger than this, and such a clip is smaller.
    static let most: Int64 = 60_000_000

    /// Hardly anything came, where the add-on promised a film.
    static func isTooSmall(_ size: Int64, for promised: Int64?) -> Bool { size < most && (promised ?? 0) > 600_000_000 }

    static let reason = tr("This is only a clip that says the film isn’t ready at your service yet.")
    static let shortReason = tr("This file is far too short to be the film.")
}
