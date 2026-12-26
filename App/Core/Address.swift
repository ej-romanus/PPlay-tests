import Foundation

extension URL {
    /// An address as add-ons and browsers write it. A few characters are fine there that Foundation refuses, such as the |
    /// between the options of an add-on. `URL(string:)` then encodes the whole path, every % in it included, and the
    /// "tt1%3A2%3A5" of an episode would go out as "tt1%253A2%253A5". This encodes only what has to be.
    init?(address: String) { self.init(string: Self.encodingOnlyInvalid(address)) }

    static func encodingOnlyInvalid(_ address: String) -> String {
        let bytes = Array(address.utf8)
        guard !bytes.allSatisfy(isPlain) else { return address }
        // The host has rules of its own, such as the brackets of an IPv6 address.
        var start = 0
        if let scheme = address.range(of: "://") {
            let host = address[scheme.upperBound...]
            start = address[..<(host.firstIndex { "/?#".contains($0) } ?? address.endIndex)].utf8.count
        }
        var encoded = Array(bytes[..<start])
        for (place, byte) in bytes.enumerated().dropFirst(start) {
            let isEncoded = byte == UInt8(ascii: "%") && place + 2 < bytes.count && isHex(bytes[place + 1]) && isHex(bytes[place + 2])
            if isPlain(byte) || isEncoded { encoded.append(byte) }
            else { encoded += Array(String(format: "%%%02X", byte).utf8) }
        }
        return String(decoding: encoded, as: UTF8.self)
    }

    private static let plain = Set("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~!$&'()*+,;=:@/?#".utf8)
    private static func isPlain(_ byte: UInt8) -> Bool { plain.contains(byte) }

    private static func isHex(_ byte: UInt8) -> Bool {
        switch byte {
        case UInt8(ascii: "0")...UInt8(ascii: "9"), UInt8(ascii: "A")...UInt8(ascii: "F"), UInt8(ascii: "a")...UInt8(ascii: "f"): true
        default: false
        }
    }
}
