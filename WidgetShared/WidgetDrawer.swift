import Foundation
import Security

/// Where the app leaves things for its widgets: a few words and small pictures by name.
///
/// Apps and their widgets usually share a folder, which Apple only gives to whoever signs with an app group, and hardly anyone who
/// sideloads PPlay can. Everybody has the keychain, and the two parts of an app that are signed alike can share what is in there.
/// The Mac's keychain would ask for a password after each update, so there it is a folder, which the widgets may only read.
struct WidgetDrawer: Sendable {
    static let stock = "stock"

    /// The keychain's, on an iPhone or iPad.
    var service = "com.pplay.widgets"
    /// The Mac's.
    var folder = Self.usualFolder

    func readStock() -> WidgetStock? { read(Self.stock).flatMap { try? JSONDecoder().decode(WidgetStock.self, from: $0) } }

    /// The pictures come first, so that nobody finds a stock whose pictures are missing. What is no longer needed goes last.
    /// - Returns: whether all of it was kept.
    @discardableResult
    func write(_ stock: WidgetStock, pictures: [String: Data]) -> Bool {
        let there = names()
        for (name, picture) in pictures where !there.contains(name) { guard write(name, picture) else { return false } }
        guard let words = try? JSONEncoder().encode(stock), write(Self.stock, words) else { return false }
        for name in there.subtracting(stock.pictures).subtracting([Self.stock]) { remove(name) }
        return true
    }

    func empty() { names().forEach(remove) }

    #if os(macOS)
    /// The widgets run in a sandbox, whose home is another one.
    private static var usualFolder: URL {
        let home = getpwuid(getuid()).flatMap { $0.pointee.pw_dir }.map { URL(filePath: String(cString: $0), directoryHint: .isDirectory) }
        let isDebug = Bundle.main.bundleIdentifier?.contains(".debug") == true
        return (home ?? .homeDirectory).appending(path: "Library/Application Support/\(isDebug ? "PPlay Debug" : "PPlay")/Widgets", directoryHint: .isDirectory)
    }

    func names() -> Set<String> { Set((try? FileManager.default.contentsOfDirectory(atPath: folder.path(percentEncoded: false))) ?? []) }

    func read(_ name: String) -> Data? { try? Data(contentsOf: folder.appending(path: name)) }

    private func write(_ name: String, _ data: Data) -> Bool {
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try data.write(to: folder.appending(path: name), options: .atomic)
            return true
        } catch { return false }
    }

    private func remove(_ name: String) { try? FileManager.default.removeItem(at: folder.appending(path: name)) }
    #else
    private static var usualFolder: URL { .temporaryDirectory }

    private func item(_ name: String? = nil) -> [CFString: Any] {
        var item: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: service]
        item[kSecAttrAccount] = name
        return item
    }

    func names() -> Set<String> {
        var item = item(), found: CFTypeRef?
        (item[kSecMatchLimit], item[kSecReturnAttributes]) = (kSecMatchLimitAll, true)
        guard SecItemCopyMatching(item as CFDictionary, &found) == errSecSuccess, let all = found as? [[CFString: Any]] else { return [] }
        return Set(all.compactMap { $0[kSecAttrAccount] as? String })
    }

    func read(_ name: String) -> Data? {
        var item = item(name), found: CFTypeRef?
        item[kSecReturnData] = true
        return SecItemCopyMatching(item as CFDictionary, &found) == errSecSuccess ? found as? Data : nil
    }

    private func write(_ name: String, _ data: Data) -> Bool {
        // Widgets are drawn while the device is locked too.
        let values: [CFString: Any] = [kSecValueData: data, kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]
        let changed = SecItemUpdate(item(name) as CFDictionary, values as CFDictionary)
        if changed != errSecItemNotFound { return changed == errSecSuccess }
        return SecItemAdd(item(name).merging(values) { $1 } as CFDictionary, nil) == errSecSuccess
    }

    private func remove(_ name: String) { SecItemDelete(item(name) as CFDictionary) }
    #endif
}
