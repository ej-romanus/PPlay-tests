import Foundation

/// Reads what PPlay keeps on the device as JSON, also when another version wrote it. Swift gives up on all of it for one thing
/// that is missing or unknown, and what the viewer kept would be gone. Here only that one thing is.
enum Saved {
    /// - Parameters:
    ///   - example: What has to be there and is missing or unknown is taken from it. It should have a value everywhere, also inside
    ///     what is optional and with one in each list.
    ///   - needed: What can't be made up, such as an id. Names inside others are written as `origin.magnet.hash`.
    /// - Returns: `nil` if nothing can be made of it.
    static func read<Value: Codable>(_ data: Data?, like example: Value, needed: [String] = []) -> Value? {
        guard let data else { return nil }
        if let value = try? JSONDecoder().decode(Value.self, from: data) { return value }
        guard let stored = try? JSONSerialization.jsonObject(with: data), let example = plain(example) else { return nil }
        return mend(stored, like: example, needed: needed)
    }

    /// A list loses only those that nothing can be made of. `lost` says how many, and is `nil` for what isn't a list at all.
    static func list<Value: Codable>(_ data: Data?, like example: Value, needed: [String] = []) -> (values: [Value], lost: Int?) {
        guard let data else { return ([], 0) }
        if let values = try? JSONDecoder().decode([Value].self, from: data) { return (values, 0) }
        guard let stored = (try? JSONSerialization.jsonObject(with: data)) as? [Any], let example = plain(example) else { return ([], nil) }
        let values: [Value] = stored.compactMap { mend($0, like: example, needed: needed) }
        return (values, stored.count - values.count)
    }

    /// Asks Swift what is wrong, puts that right, and asks again.
    private static func mend<Value: Decodable>(_ stored: Any, like example: Any, needed: [String]) -> Value? {
        var stored = stored
        for _ in 0..<200 {
            guard JSONSerialization.isValidJSONObject(stored), let data = try? JSONSerialization.data(withJSONObject: stored) else { return nil }
            do { return try JSONDecoder().decode(Value.self, from: data) } catch {
                var place: [CodingKey], next: Any?
                switch error {
                case DecodingError.keyNotFound(let key, let context):
                    place = context.codingPath + [key]
                    next = stand(in: place, from: example, needed: needed)
                    // Without it, what it belongs to is of no use.
                    if next == nil { place.removeLast() }
                    if next is [Any] { next = [Any]() }
                // If it has to be there, Swift misses it in the next round.
                case DecodingError.typeMismatch(_, let context), DecodingError.valueNotFound(_, let context), DecodingError.dataCorrupted(let context):
                    place = context.codingPath
                default: return nil
                }
                guard !place.isEmpty else { return nil }
                stored = put(next, at: place[...], in: stored)
            }
        }
        return nil
    }

    private static func plain(_ example: some Encodable) -> Any? {
        (try? JSONEncoder().encode(example)).flatMap { try? JSONSerialization.jsonObject(with: $0) }
    }

    /// The example's value for this place, without what can't be made up.
    private static func stand(in place: [CodingKey], from example: Any, needed: [String]) -> Any? {
        let name = place.filter { $0.intValue == nil }.map(\.stringValue).joined(separator: ".")
        guard !needed.contains(name), let value = find(place[...], in: example) else { return nil }
        return needed.filter { $0.hasPrefix(name + ".") }.reduce(value) {
            put(nil, at: $1.dropFirst(name.count + 1).split(separator: ".").map { Name(stringValue: String($0)) }[...], in: $0)
        }
    }

    private struct Name: CodingKey {
        var stringValue: String
        var intValue: Int? { nil }
        init(stringValue: String) { self.stringValue = stringValue }
        init?(intValue: Int) { nil }
    }

    /// In a list of the example, the first one speaks for all.
    private static func find(_ place: ArraySlice<CodingKey>, in tree: Any) -> Any? {
        guard let key = place.first else { return tree }
        let next = (tree as? [String: Any])?[key.stringValue] ?? (tree as? [Any])?.first
        return next.flatMap { find(place.dropFirst(), in: $0) }
    }

    /// Takes away what is there if there is nothing to put.
    private static func put(_ value: Any?, at place: ArraySlice<CodingKey>, in tree: Any) -> Any {
        guard let key = place.first else { return value ?? tree }
        let rest = place.dropFirst()
        if var object = tree as? [String: Any] {
            let name = key.stringValue
            object[name] = rest.isEmpty ? value : object[name].map { put(value, at: rest, in: $0) }
            return object
        }
        if var list = tree as? [Any] {
            // A name means that of each one.
            guard let index = key.intValue else { return list.map { put(value, at: place, in: $0) } }
            guard list.indices.contains(index) else { return list }
            if !rest.isEmpty { list[index] = put(value, at: rest, in: list[index]) }
            else if let value { list[index] = value } else { list.remove(at: index) }
            return list
        }
        return tree
    }
}
