import Foundation

/// Counts the pictures of the film that didn't come in time, apart for each of the player's panels and for the time without one. A film that stutters
/// on somebody's iPad then says in PlayerLog when it does. It says nothing about a stretch in which none was late.
struct LatePictures {
    private var stretch: (name: String, since: Date, skipped: Int, late: Int, changes: Int)?

    /// What to note about the stretch that ends now. `nil` for the name when nothing follows it.
    mutating func begins(_ name: String?, _ load: PictureLoad?, at now: Date = .now) -> String? {
        defer { stretch = name.map { ($0, now, load?.skipped ?? 0, load?.late ?? 0, load?.changes ?? 0) } }
        guard let stretch, let load else { return nil }
        // It counts from nothing again when other shaders were chosen meanwhile.
        let skipped = load.skipped - (load.skipped < stretch.skipped ? 0 : stretch.skipped), late = load.late - (load.late < stretch.late ? 0 : stretch.late)
        guard skipped + late > 0 else { return nil }
        // What was made ahead is gone then, so some are late for that alone.
        let changes = load.changes - (load.changes < stretch.changes ? 0 : stretch.changes)
        let changed = changes > 0 ? ", shaders changed \(changes) times" : ""
        let share = load.usesNeuralEngine ? ", neural engine \(Int((load.engineShare * 100).rounded()))%" : ""
        return "Late pictures, \(stretch.name), \(Int(now.timeIntervalSince(stretch.since))) s: \(skipped) skipped and \(late) late, "
            + "shaders \(Int(load.milliseconds.rounded())) of \(Int(load.limit)) ms\(share)\(changed)"
    }
}
