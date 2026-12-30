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

    static let reason = tr("This is only a clip that says the film isn’t ready at your service yet.")
}
