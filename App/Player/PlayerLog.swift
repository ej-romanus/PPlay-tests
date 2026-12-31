import Foundation

/// Which player took a film and why the other one didn't, for whoever has to find that out afterwards. It says what a film is made
/// of, and never what it is called or where it comes from.
enum PlayerLog {
    /// Not that of the app itself while a debug build or the tests run on a Mac.
    static let file = URL.appSupport.appending(path: "players.txt")
    private static let queue = DispatchQueue(label: "app.pplay.players", qos: .utility)
    private static let most = 90

    static func note(_ words: String, in file: URL = file) {
        let line = "\(Date.now.formatted(.iso8601)) \(words.replacing("\n", with: " "))"
        queue.async {
            let before = (try? String(contentsOf: file, encoding: .utf8))?.split(separator: "\n").suffix(most - 1).map(String.init) ?? []
            try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? Data(((before + [line]).joined(separator: "\n") + "\n").utf8).write(to: file, options: .atomic)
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
