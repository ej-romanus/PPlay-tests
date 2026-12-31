import Foundation

/// A link to a film that people share with each other, known by the fingerprint of its files.
struct Magnet: Codable, Equatable {
    enum Problem: LocalizedError {
        case invalid, tooNew

        var errorDescription: String? {
            switch self {
            case .invalid: tr("This magnet link isn’t valid. Check that all of it was copied.")
            case .tooNew: tr("PPlay can’t open this newer kind of magnet link. Look for one that has “btih” in it.")
            }
        }
    }

    /// 40 hexadecimal digits, in small letters.
    let hash: String
    var title: String?
    var trackers: [String] = []
    /// Which of its files to play, counted from 0.
    var file: Int?

    /// The same for every link to the same files.
    var url: URL { URL(string: "magnet:?xt=urn:btih:\(hash)")! }

    /// For `Saved`.
    static let example = try! Magnet(String(repeating: "0", count: 40))

    static func isLink(_ text: String) -> Bool {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        return text.lowercased().hasPrefix("magnet:") || text.count == 40 && hexadecimal(text) != nil
    }

    /// Takes a magnet link, or only the fingerprint from one.
    init(_ text: String) throws {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard Self.isLink(text) else { throw Problem.invalid }
        if let hash = Self.hexadecimal(text) {
            self.hash = hash
            return
        }
        // Many links are only partly encoded, and URLComponents would encode the rest of those twice.
        let query = text.drop { $0 != "?" }.dropFirst()
        let parts = query.split(separator: "&").map { $0.split(separator: "=", maxSplits: 1) }.filter { $0.count == 2 }
        // Names can be numbered, as in "tr.1".
        func values(_ name: String) -> [String] {
            parts.filter { $0[0].prefix { $0 != "." }.lowercased() == name }.map {
                let value = $0[1].replacingOccurrences(of: "+", with: " ")
                return value.removingPercentEncoding ?? value
            }
        }
        let topics = values("xt")
        let hashes = topics.filter { $0.lowercased().hasPrefix("urn:btih:") }.compactMap { Self.hexadecimal(String($0.dropFirst(9))) }
        guard let hash = hashes.first else {
            let tooNew = topics.contains { $0.lowercased().hasPrefix("urn:btmh:") }
            throw tooNew ? Problem.tooNew : Problem.invalid
        }
        self.hash = hash
        title = values("dn").first
        trackers = values("tr")
        file = values("so").first.flatMap { Int($0.prefix { $0.isNumber }) }
    }

    /// Keeps what an earlier link to the same files knew.
    mutating func add(_ earlier: Magnet) {
        file = file ?? earlier.file
        trackers += earlier.trackers.filter { !trackers.contains($0) }
    }

    /// From 40 hexadecimal digits, or from the 32 letters and digits that older links have.
    private static func hexadecimal(_ text: String) -> String? {
        let text = text.lowercased()
        if text.count == 40 { return text.allSatisfy { "0123456789abcdef".contains($0) } ? text : nil }
        guard text.count == 32 else { return nil }
        let letters = Array("abcdefghijklmnopqrstuvwxyz234567")
        var digits = "", value = 0, bits = 0
        for letter in text {
            guard let place = letters.firstIndex(of: letter) else { return nil }
            value = value << 5 | place
            bits += 5
            while bits >= 4 {
                bits -= 4
                digits += String(value >> bits, radix: 16)
                value &= 1 << bits - 1
            }
        }
        return digits
    }
}
