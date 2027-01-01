import Foundation
import os

/// Runs the Rust core on a queue of its own. `Core` is what the screens use.
///
/// The core says which views may have changed. They are read and decoded here, away from the main thread, and a view that
/// turns out the same goes no further.
///
/// Everything in it that changes is only touched on that queue, or has a lock. Swift can't see that, so it takes our word for it.
final class CoreLibrary: @unchecked Sendable {
    /// A decoded view, to hand to `Core` on the main thread.
    typealias Change = @MainActor @Sendable (Core) -> Void

    private let network: CoreNetwork
    private let queue = DispatchQueue(label: "com.pplay.core", qos: .userInitiated)
    private let decoder = JSONDecoder()
    private let changed = OSAllocatedUnfairLock(initialState: UInt32(0))
    /// The last JSON of each view.
    private var known: [CoreView: Data] = [:]
    /// Those that couldn't be read, and are in the log.
    private var unread: Set<CoreView> = []
    private var hasAccount = false
    /// Called on the main thread.
    private var deliver: @MainActor @Sendable ([Change]) -> Void = { _ in }

    init(network: CoreNetwork) {
        self.network = network
        decoder.dateDecodingStrategy = .secondsSince1970
    }

    /// Starts with what is in the folder. Gives back why it couldn't, on the main thread.
    /// - Parameter key: What the files are sealed with.
    func start(in folder: URL, key: @escaping @Sendable () throws -> Data?, deliver: @escaping @MainActor @Sendable ([Change]) -> Void,
               done: @escaping @MainActor @Sendable (String?) -> Void) {
        queue.async { [self] in
            self.deliver = deliver
            let problem: String?
            do {
                try Self.prepare(folder)
                problem = try Self.text((key() ?? Data()).lent { pplay_core_start(folder.path(percentEncoded: false), $0, callbacks) })
            } catch { problem = error.localizedDescription }
            if problem == nil {
                changed.withLock { $0 = CoreView.allCases.reduce(0) { $0 | $1.bit } }
                publish()
            }
            DispatchQueue.main.async { MainActor.assumeIsolated { done(problem) } }
        }
    }

    /// The folder is out of the Files app's sight, closed to other people on a Mac, and stays out of backups, because the
    /// account's login is in it. After moving to a new device, signing in brings everything back.
    private static func prepare(_ folder: URL) throws {
        var folder = folder
        let onlyForMe: [FileAttributeKey: Any] = [.posixPermissions: 0o700]
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: onlyForMe)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
    }

    /// Runs a command. By the time it is done, on the main thread, the views it changed at once are there too. It gives back
    /// why the command made no sense, such as a source that is no longer on screen.
    func send(_ command: CoreCommand, done: (@Sendable (String?) -> Void)? = nil) {
        queue.async { [self] in
            let json = (try? JSONEncoder().encode(command)) ?? Data()
            let problem = Self.text(json.lent { pplay_core_send($0) })
            publish()
            if let done { DispatchQueue.main.async { done(problem) } }
        }
    }

    /// Waits until everything is saved and sent, on another thread than the queue so commands still run.
    func settle(for limit: Duration) async -> Bool {
        let milliseconds = UInt32(limit / .milliseconds(1))
        return await withCheckedContinuation { answer in
            // After the commands that were sent before this.
            queue.async {
                DispatchQueue.global(qos: .userInitiated).async { answer.resume(returning: pplay_core_settle(milliseconds)) }
            }
        }
    }

    /// For tests: once every change so far has been handed over.
    func afterChanges(_ done: @escaping @Sendable () -> Void) {
        queue.async { [self] in
            publish()
            DispatchQueue.main.async(execute: done)
        }
    }

    /// For tests. Nothing calls this object once it returns.
    func stop() async {
        await withCheckedContinuation { answer in
            queue.async {
                pplay_core_stop()
                answer.resume()
            }
        }
    }

    /// One of the views that the core never says have changed. `nil` from a core that has stopped.
    func read<Value: Decodable & Sendable>(_ type: Value.Type = Value.self, view: UInt32) async -> Value? {
        await withCheckedContinuation { answer in
            queue.async { [self] in answer.resume(returning: try? decoder.decode(type, from: Self.data(pplay_core_view(view)))) }
        }
    }

    // MARK: From the core

    /// The core holds on to this object without counting it, so it has to outlive the core. The app's own never goes away.
    private var callbacks: pplay_core_callbacks {
        pplay_core_callbacks(
            context: Unmanaged.passUnretained(self).toOpaque(),
            changed: { CoreLibrary.from($0).noteChanges($1) },
            notice: { CoreLibrary.from($0).note(Data(lent: $1)) },
            fetch: { CoreLibrary.from($0).fetch($1, $2.pointee) }
        )
    }

    private static func from(_ context: UnsafeMutableRawPointer?) -> CoreLibrary {
        Unmanaged<CoreLibrary>.fromOpaque(context!).takeUnretainedValue()
    }

    /// Changes often come in bursts, and are then read once.
    private func noteChanges(_ views: UInt32) {
        let first = changed.withLock { waiting in
            defer { waiting |= views }
            return waiting == 0
        }
        if first { queue.async { self.publish() } }
    }

    private func note(_ json: Data) {
        queue.async { [self] in
            guard let notice = try? decoder.decode(CoreNotice.self, from: json) else { return }
            // After the views that belong to it.
            publish()
            hand([{ $0.receive(notice) }])
        }
    }

    private func fetch(_ number: UInt64, _ asked: pplay_core_request) {
        @Sendable func answer(_ status: UInt16, _ body: Data, _ problem: String) {
            body.lent { body in Data(problem.utf8).lent { pplay_core_fetched(number, status, body, $0) } }
        }
        guard let url = URL(address: String(decoding: Data(lent: asked.url), as: UTF8.self)) else {
            return answer(0, Data(), URLError(.badURL).localizedDescription)
        }
        var request = URLRequest(url: url)
        request.httpMethod = String(decoding: Data(lent: asked.method), as: UTF8.self)
        for header in UnsafeBufferPointer(start: asked.headers, count: asked.header_count) {
            request.setValue(String(decoding: Data(lent: header.value), as: UTF8.self),
                             forHTTPHeaderField: String(decoding: Data(lent: header.name), as: UTF8.self))
        }
        if asked.body.length > 0 {
            request.httpBody = Data(lent: asked.body)
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        network.send(request) {
            switch $0 {
            case .success(let found): answer(UInt16(clamping: found.status), found.body, "")
            case .failure(let error): answer(0, Data(), error.localizedDescription)
            }
        }
    }

    // MARK: Views

    /// On the queue only.
    private func publish() {
        let views = changed.withLock { waiting in
            defer { waiting = 0 }
            return waiting
        }
        guard views != 0 else { return }
        hand(CoreView.allCases.filter { views & $0.bit != 0 }.compactMap(read))
    }

    private func hand(_ changes: [Change]) {
        guard !changes.isEmpty else { return }
        DispatchQueue.main.async { [deliver] in MainActor.assumeIsolated { deliver(changes) } }
    }

    private func read(_ view: CoreView) -> Change? {
        let json = Self.data(pplay_core_view(view.rawValue))
        // Nothing at all comes from a core that has stopped.
        guard !json.isEmpty, json != known[view] else { return nil }
        known[view] = json
        do {
            switch view {
            case .account:
                try forget(after: json)
                return try change(json) { $0.account = $1 }
            case .signInCode: return try change(json) { $0.signInCode = $1 }
            case .continueWatching: return try change(json) { $0.continueWatching = $1 }
            case .board: return try change(json) { $0.board = $1 }
            case .library: return try change(json) { $0.library = $1 }
            case .title: return try change(json) { $0.receive(title: $1) }
            case .sources: return try change(json) { $0.sources = $1 }
            case .addons: return try change(json) { $0.addons = $1 }
            case .addonFound: return try change(json) { $0.addonFound = $1 }
            case .playback: return try change(json) { $0.playback = $1 }
            case .about: return try change(json) { $0.about = $1 }
            case .search: return try change(json) { $0.search = $1 }
            case .discover: return try change(json) { $0.discover = $1 }
            case .calendar: return try change(json) { $0.calendar = $1 }
            case .resolved: return try change(json) { $0.resolved = $1 }
            case .seen: return try change(json) { $0.seen = $1 }
            case .following: return try change(json) { $0.following = $1 }
            case .renewed: return try change(json) { $0.renewed = $1 }
            case .shop: return try change(json) { $0.shop = $1 }
            case .saved: return try change(json) { $0.saved = $1 }
            case .watched: return try change(json) { $0.watched = $1 }
            case .toWatch: return try change(json) { $0.toWatch = $1 }
            }
        } catch {
            // Only when this file and the Rust side disagree, which the tests look for. The page stays as it is, so the log has to say it.
            known[view] = nil
            if unread.insert(view).inserted { PlayerLog.note("Core: \(view) can't be read, \(Self.place(of: error))") }
            assertionFailure("\(view): \(error)")
            return nil
        }
    }

    /// Without what stands there, which is the viewer's own.
    static func place(of error: Error) -> String {
        guard let error = error as? DecodingError else { return "\(type(of: error))" }
        let (what, path): (String, [any CodingKey]) = switch error {
        case .typeMismatch(let type, let context): ("no \(type)", context.codingPath)
        case .valueNotFound(let type, let context): ("nothing for \(type)", context.codingPath)
        case .keyNotFound(let key, let context): ("no \(key.stringValue)", context.codingPath)
        case .dataCorrupted(let context): ("damaged", context.codingPath)
        @unknown default: ("unknown", [])
        }
        return "\(what) at \(path.map { $0.intValue.map(String.init) ?? $0.stringValue }.joined(separator: "."))"
    }

    private func change<Value: Decodable & Sendable>(_ json: Data, _ set: @escaping @MainActor @Sendable (Core, Value) -> Void) throws -> Change {
        let value = try decoder.decode(Value.self, from: json)
        return { set($0, value) }
    }

    /// Also when it was the account service that ended the session.
    private func forget(after json: Data) throws {
        switch try decoder.decode(Account.self, from: json).state {
        case .signedIn: hasAccount = true
        case .signingIn: break
        case .guest:
            if hasAccount { network.forget() }
            hasAccount = false
        }
    }

    // MARK: Bytes

    private static func data(_ bytes: pplay_core_bytes) -> Data {
        guard let start = bytes.data else { return Data() }
        return Data(bytesNoCopy: start, count: bytes.length, deallocator: .custom { _, _ in pplay_core_free(bytes) })
    }

    private static func text(_ bytes: pplay_core_bytes) -> String? {
        let data = data(bytes)
        return data.isEmpty ? nil : String(decoding: data, as: UTF8.self)
    }
}

extension CoreView {
    fileprivate var bit: UInt32 { 1 << rawValue }
}

extension Data {
    /// A copy of what the core lent.
    fileprivate init(lent text: pplay_core_text) {
        self = text.data.map { Data(bytes: $0, count: text.length) } ?? Data()
    }

    fileprivate func lent<Result>(_ use: (pplay_core_text) -> Result) -> Result {
        withUnsafeBytes { use(pplay_core_text(data: $0.bindMemory(to: UInt8.self).baseAddress, length: $0.count)) }
    }
}
