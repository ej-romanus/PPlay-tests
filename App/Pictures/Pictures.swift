import CryptoKit
import Foundation
import ImageIO
import os
import UniformTypeIdentifiers

/// Fetches artwork, makes what is shown of it, and keeps that in memory and on disk.
///
/// Everything slow happens on a few threads of its own, and what is kept on disk is written behind all of it. Asking for a picture that
/// is in memory answers at once.
final class Pictures: @unchecked Sendable {
    static let shared = Pictures(folder: .appCaches.appending(path: "Pictures", directoryHint: .isDirectory))

    /// Gives back what is at an address.
    typealias Fetch = @Sendable (URL) async throws -> Data

    private struct Wanted: Hashable {
        var address: URL
        var cut: Cut
    }

    /// `NSCache` wants an object. Every picture asks with one each time it is drawn, so this has to be quick, which the names
    /// of the files aren't.
    private final class Key: NSObject {
        let wanted: Wanted
        init(_ wanted: Wanted) { self.wanted = wanted }
        override var hash: Int { wanted.hashValue }
        override func isEqual(_ other: Any?) -> Bool { (other as? Key)?.wanted == wanted }
    }

    /// Counts itself for as long as the memory holds it, however it goes out of there.
    private final class Held {
        let picture: CGImage
        private let all: OSAllocatedUnfairLock<Int>

        init(_ picture: CGImage, in all: OSAllocatedUnfairLock<Int>) {
            (self.picture, self.all) = (picture, all)
            all.withLock { $0 += Self.bytes(of: picture) }
        }

        deinit { all.withLock { $0 -= Self.bytes(of: picture) } }

        static func bytes(of picture: CGImage) -> Int { picture.bytesPerRow * picture.height }
    }

    private let folder: URL
    private let fetch: Fetch
    /// What was made. It gives memory back by itself when the system asks.
    private let memory = NSCache<Key, Held>()
    private let held = OSAllocatedUnfairLock(initialState: 0)
    private let work = OperationQueue()
    /// Storing a picture takes longer than making it, and nobody waits for that.
    private let filing = OperationQueue()
    private let state = OSAllocatedUnfairLock(initialState: State())
    // Several views can want the same picture at once. One that was scrolled away wants it no more, so what is on screen
    // doesn't wait for it.
    private let making = OnceForAll<Wanted, CGImage>()
    private let fetching = OnceForAll<URL, Data>()

    private struct State {
        var tints: [String: String]?
        var savesTints = false
    }

    init(folder: URL, fetch: @escaping Fetch = Pictures.live) {
        self.folder = folder
        self.fetch = fetch
        memory.totalCostLimit = 160 << 20
        work.maxConcurrentOperationCount = ProcessInfo.processInfo.activeProcessorCount >= 6 ? 3 : 2
        work.qualityOfService = .userInitiated
        filing.maxConcurrentOperationCount = 1
        filing.qualityOfService = .utility
        work.addOperation { [folder] in
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        }
    }

    // MARK: Pictures

    /// What is in memory, for the first moment of a view.
    func ready(_ address: URL?, _ cut: Cut) -> CGImage? {
        guard let address else { return nil }
        return memory.object(forKey: Key(Wanted(address: address, cut: cut)))?.picture
    }

    /// Makes the picture unless it is there already. `nil` when there is none to be had, or when nobody waits for it any more.
    /// - Parameter haste: which one is next when several wait.
    func picture(_ address: URL, _ cut: Cut, haste: Operation.QueuePriority = .normal) async -> CGImage? {
        if let ready = ready(address, cut) { return ready }
        let wanted = Wanted(address: address, cut: cut)
        return await making.value(wanted) { [self] in await make(wanted, haste) }
    }

    /// Makes what will soon be looked at, one after the other and behind everything that is on screen.
    func ahead(_ addresses: [URL], _ cut: Cut) async {
        for address in addresses {
            if Task.isCancelled { return }
            _ = await picture(address, cut, haste: .low)
        }
    }

    private func make(_ wanted: Wanted, _ haste: Operation.QueuePriority) async -> CGImage? {
        let file = folder.appending(path: Self.name(wanted.address, wanted.cut))
        if let stored = await run(haste, { Self.read(file) }) {
            hold(stored, wanted)
            return stored
        }
        guard !Task.isCancelled, let data = await data(at: wanted.address), !Task.isCancelled else { return nil }
        let made = await run(haste) { () -> CGImage? in
            guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
            return wanted.cut.make(from: source)
        }
        guard let made else { return nil }
        hold(made, wanted)
        // Whoever waits for the picture waits for neither of these. Only upright ones are asked for their colour: posters and people.
        filing.addOperation { Self.write(made, to: file) }
        if !wanted.cut.isLogo, !wanted.cut.keepsShape, wanted.cut.size.height > wanted.cut.size.width, !isTinted(wanted.address) {
            add(.low) { [self] in keepTint(of: wanted.address, from: data) }
        }
        return made
    }

    private func hold(_ picture: CGImage, _ wanted: Wanted) {
        memory.setObject(Held(picture, in: held), forKey: Key(wanted), cost: Held.bytes(of: picture))
    }

    var bytesInMemory: Int { held.withLock { $0 } }

    #if DEBUG
    /// What the system does when it wants its memory back.
    func forget() { memory.removeAllObjects() }
    #endif

    private func data(at address: URL) async -> Data? {
        await fetching.value(address) { [fetch] in try? await fetch(address) }
    }

    /// `nil` without doing anything if nobody waits for it any more when its turn comes.
    private func run<Result: Sendable>(_ haste: Operation.QueuePriority = .normal, _ job: @escaping @Sendable () -> Result?) async -> Result? {
        let isOff = OSAllocatedUnfairLock(initialState: false)
        return await withTaskCancellationHandler {
            await withCheckedContinuation { done in
                add(haste) { done.resume(returning: isOff.withLock { $0 } ? nil : job()) }
            }
        } onCancel: { isOff.withLock { $0 = true } }
    }

    /// The tests can keep it busy with this.
    func add(_ haste: Operation.QueuePriority, _ job: @escaping @Sendable () -> Void) {
        let operation = BlockOperation(block: job)
        operation.queuePriority = haste
        work.addOperation(operation)
    }

    // MARK: Tints

    /// The colour a title gives its page, if its poster has been seen before.
    func knownTint(of poster: URL?) -> Tone? {
        guard let poster else { return nil }
        return state.withLock { state in
            if state.tints == nil { state.tints = Self.savedTints(folder) }
            return state.tints?[Self.name(poster)].flatMap(Tone.init(read:))
        }
    }

    /// The same, fetching the poster if it has to. `nil` for a poster without colour.
    func tint(of poster: URL) async -> Tone? {
        if isTinted(poster) { return knownTint(of: poster) }
        guard let data = await data(at: poster) else { return nil }
        _ = await run { [self] () -> Bool? in
            keepTint(of: poster, from: data)
            return true
        }
        return knownTint(of: poster)
    }

    /// Its colour is known, or that it has none.
    func isTinted(_ poster: URL?) -> Bool {
        guard let poster else { return false }
        _ = knownTint(of: poster)
        return state.withLock { $0.tints?[Self.name(poster)] != nil }
    }

    /// A poster without colour is remembered too, as an empty text.
    private func keepTint(of address: URL, from picture: Data) {
        guard !isTinted(address), let source = CGImageSourceCreateWithData(picture as CFData, nil) else { return }
        let tint = Tint.of(source)
        let saves = state.withLock { state in
            state.tints?[Self.name(address)] = tint?.hex ?? ""
            defer { state.savesTints = true }
            return !state.savesTints
        }
        guard saves else { return }
        // Tints come in bursts.
        DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + 2) { [self] in saveTints() }
    }

    private func saveTints() {
        let tints = state.withLock { state in
            state.savesTints = false
            return state.tints ?? [:]
        }
        try? JSONEncoder().encode(tints).write(to: folder.appending(path: "tints.json"), options: .atomic)
    }

    private static func savedTints(_ folder: URL) -> [String: String] {
        (try? Data(contentsOf: folder.appending(path: "tints.json"))).flatMap { try? JSONDecoder().decode([String: String].self, from: $0) } ?? [:]
    }

    // MARK: Disk

    /// Throws away what wasn't looked at for longest, until the rest is small enough. Call it when nothing else is going on.
    func tidy(to limit: Int = 300 << 20) {
        DispatchQueue.global(qos: .background).async { [folder] in
            let keys: Set<URLResourceKey> = [.contentModificationDateKey, .fileSizeKey]
            let files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: Array(keys))) ?? []
            var pictures = files.filter { $0.pathExtension == "heic" }.compactMap { file in
                (try? file.resourceValues(forKeys: keys)).map { (file, $0.contentModificationDate ?? .distantPast, $0.fileSize ?? 0) }
            }
            var size = pictures.reduce(0) { $0 + $1.2 }
            guard size > limit else { return }
            pictures.sort { $0.1 < $1.1 }
            for (file, _, bytes) in pictures where size > limit * 3 / 4 {
                try? FileManager.default.removeItem(at: file)
                size -= bytes
            }
        }
    }

    private static func read(_ file: URL) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(file as CFURL, nil) else { return nil }
        // Devices don't note by themselves when a file was last looked at, and `tidy` goes by that. Once a day is enough.
        if let date = try? file.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate, Date().timeIntervalSince(date) > 24 * 60 * 60 {
            try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: file.path)
        }
        return CGImageSourceCreateImageAtIndex(source, 0, [kCGImageSourceShouldCacheImmediately: true] as CFDictionary)
    }

    private static func write(_ picture: CGImage, to file: URL) {
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let data = NSMutableData()
        guard let target = CGImageDestinationCreateWithData(data, UTType.heic.identifier as CFString, 1, nil) else { return }
        CGImageDestinationAddImage(target, picture, [kCGImageDestinationLossyCompressionQuality: 0.85] as CFDictionary)
        if CGImageDestinationFinalize(target) { try? (data as Data).write(to: file, options: .atomic) }
    }

    /// Addresses can be long and hold anything.
    private static func name(_ address: URL) -> String {
        SHA256.hash(data: Data(address.absoluteString.utf8)).prefix(16).map { String(format: "%02x", $0) }.joined()
    }

    private static func name(_ address: URL, _ cut: Cut) -> String { "\(name(address))-\(cut.key).heic" }

    // MARK: Network

    /// Keeps the originals for a while, because another theme cuts them in another way.
    private static let session: URLSession = {
        let settings = URLSessionConfiguration.default
        settings.urlCache = URLCache(memoryCapacity: 4 << 20, diskCapacity: 200 << 20,
                                     directory: .appCaches.appending(path: "Originals", directoryHint: .isDirectory))
        settings.requestCachePolicy = .returnCacheDataElseLoad
        settings.httpCookieStorage = nil
        settings.timeoutIntervalForRequest = 20
        settings.httpMaximumConnectionsPerHost = 6
        return URLSession(configuration: settings)
    }()

    static let live: Fetch = { address in
        var address = address
        #if DEBUG
        if let base = CoreNetwork.demoServer, let moved = CoreNetwork.moved(address, to: base) { address = moved }
        #endif
        var request = URLRequest(url: address)
        // A picture can come later. What is kept is never too old here, so that nothing was there would be believed for good.
        // It is kept after the answer has come, too late to take it away then. Where a picture is elsewhere, the way there is kept.
        if let kept = session.configuration.urlCache?.cachedResponse(for: request)?.response as? HTTPURLResponse, kept.statusCode >= 400 {
            request.cachePolicy = .reloadIgnoringLocalCacheData
        }
        let (data, response) = try await session.data(for: request)
        guard (response as? HTTPURLResponse).map({ 200..<300 ~= $0.statusCode }) ?? true else { throw URLError(.fileDoesNotExist) }
        return data
    }
}
