import Foundation
#if canImport(Compression)
import Compression
#endif

/// Takes files out of a ZIP archive that is in memory. Nothing is written anywhere.
enum Zip {
    /// Far more than a table of someone's films has.
    private static let largest = 40 << 20

    /// - Parameter isWanted: by the file's path inside.
    /// - Returns: `nil` for what isn't an archive. A file that can't be read is left out.
    static func files(in archive: Data, where isWanted: (String) -> Bool) -> [String: Data]? {
        let bytes = Archive(bytes: [UInt8](archive))
        // The list of files is at the end, and only a comment can come after what says where.
        guard bytes.count >= 22, let end = stride(from: bytes.count - 22, through: max(0, bytes.count - 22 - 65_535), by: -1).first(where: { bytes.long($0) == 0x0605_4B50 }),
              let count = bytes.short(end + 10), var place = bytes.long(end + 16) else { return nil }
        var files: [String: Data] = [:]
        for _ in 0..<count {
            guard bytes.long(place) == 0x0201_4B50, let way = bytes.short(place + 10), let packed = bytes.long(place + 20), let size = bytes.long(place + 24),
                  let name = bytes.short(place + 28), let extra = bytes.short(place + 30), let comment = bytes.short(place + 32), let start = bytes.long(place + 42),
                  let path = bytes.part(place + 46, name).map({ String(decoding: $0, as: UTF8.self) }) else { break }
            place += 46 + name + extra + comment
            guard !path.hasSuffix("/"), isWanted(path), size <= largest, bytes.long(start) == 0x0403_4B50, let ownName = bytes.short(start + 26),
                  let ownExtra = bytes.short(start + 28), let content = bytes.part(start + 30 + ownName + ownExtra, packed) else { continue }
            if way == 0 { files[path] = Data(content) } else if way == 8, let data = unpacked(content, size) { files[path] = data }
        }
        return files
    }

    /// Never more than the archive says that there is.
    private static func unpacked(_ content: ArraySlice<UInt8>, _ size: Int) -> Data? {
        guard size > 0, !content.isEmpty else { return size == 0 ? Data() : nil }
        #if canImport(Compression)
        var result = [UInt8](repeating: 0, count: size)
        let count = content.withUnsafeBufferPointer { from in
            compression_decode_buffer(&result, size, from.baseAddress!, from.count, nil, COMPRESSION_ZLIB)
        }
        return count == size ? Data(result) : nil
        #else
        return nil
        #endif
    }

    private struct Archive {
        let bytes: [UInt8]
        var count: Int { bytes.count }

        func part(_ start: Int, _ count: Int) -> ArraySlice<UInt8>? { start >= 0 && count >= 0 && start + count <= bytes.count ? bytes[start..<start + count] : nil }
        func short(_ place: Int) -> Int? { part(place, 2).map { Int($0[$0.startIndex]) | Int($0[$0.startIndex + 1]) << 8 } }
        func long(_ place: Int) -> Int? { short(place).flatMap { low in short(place + 2).map { low | $0 << 16 } } }
    }
}
