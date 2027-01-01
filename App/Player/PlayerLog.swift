import Foundation

/// Which player took a film and why the other one didn't, for whoever has to find that out afterwards. It says what a film is made
/// of, and never what it is called or where it comes from.
enum PlayerLog {
    /// Not that of the app itself while a debug build or the tests run on a Mac.
    static let file = URL.appSupport.appending(path: "players.txt")
    private static let queue = DispatchQueue(label: "app.pplay.players", qos: .utility)
    /// Bytes, for some weeks of films. Half an evening alone can be a hundred lines, and what went wrong is often asked days later.
    static let most = 500_000
    /// Only touched on the queue.
    nonisolated(unsafe) private static var hasBegun = false

    static func note(_ words: String, in file: URL = file, most: Int = most) {
        let line = "\(Date.now.formatted(.iso8601)) \(words.replacing("\n", with: " "))\n"
        queue.async {
            var new = line
            if file == Self.file, !hasBegun {
                hasBegun = true
                new = "\(line.prefix { $0 != " " }) PPlay \(Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "?") begins\n" + line
            }
            if let old = try? FileHandle(forWritingTo: file) {
                defer { try? old.close() }
                let size = (try? old.seekToEnd()) ?? 0
                if size + UInt64(new.utf8.count) <= UInt64(most) {
                    try? old.write(contentsOf: Data(new.utf8))
                    return
                }
            }
            // The newer half stays, from the beginning of a line.
            let before = ((try? Data(contentsOf: file)) ?? Data()).suffix(most / 2)
            let kept = before.count < most / 2 ? before : before.drop { $0 != 10 }.dropFirst()
            try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? (kept + Data(new.utf8)).write(to: file, options: .atomic)
        }
    }

    /// Everything that was noted before this is in the file.
    static func finish() { queue.sync {} }

    static func words(_ film: Film) -> String {
        "\(film.codec) \(film.bits) bits \(film.width)x\(film.height) \(film.light)\(film.isRedrawn ? ", stored again" : "")"
    }

    /// Without the text, which can have an address in it.
    static func words(_ error: Error) -> String {
        var parts: [String] = [], next: NSError? = error as NSError
        while let one = next, parts.count < 4 {
            parts.append("\(one.domain) \(one.code)")
            next = one.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return parts.joined(separator: " < ")
    }
}
