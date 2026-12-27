import Foundation
import Network
import Observation

/// The films and episodes that are kept on this device. Main thread only.
///
/// Direct links go on while PPlay is closed. Torrents need its engine, so they go on when it is opened again.
@MainActor @Observable
final class Downloads {
    static let shared: Downloads = {
        let downloads = Downloads(folder: .appSupport.appending(path: "Downloads", directoryHint: .isDirectory))
        // Whoever looks at PPlay sees it there.
        downloads.onDone = { if !Device.isInFront { await Notices.shared.say($0) } }
        return downloads
    }()

    /// Newest first. While something comes in, this changes once a second.
    private(set) var items: [Download] = []
    /// What is left on the device.
    private(set) var free: Int64 = 0

    var onlyWiFi: Bool {
        didSet {
            guard onlyWiFi != oldValue else { return }
            defaults.set(onlyWiFi, forKey: "DownloadsOnlyWiFi")
            // What is on its way began under the old rule.
            for item in items where item.state == .running {
                halt(item.id)
                change(item.id) { $0.state = .waiting }
            }
            pump()
        }
    }

    /// Of a series that is watched from the device, the next episodes come by themselves and the watched ones go.
    var keepsAhead: Bool {
        didSet { if keepsAhead != oldValue { defaults.set(keepsAhead, forKey: "DownloadsAhead") } }
    }

    /// How many episodes come by themselves.
    static let ahead = 2

    /// This much always stays free.
    var spare: Int64 {
        didSet { if spare != oldValue { defaults.set(spare, forKey: "DownloadsSpare") } }
    }

    var used: Int64 { items.reduce(0) { $0 + $1.bytes } }

    /// What those on their way will still take.
    private var promised: Int64 { items.reduce(0) { $0 + ($1.isMoving ? max(0, ($1.size ?? 0) - $1.bytes) : 0) } }

    /// More at once would only share the same connection.
    private static let most = 2

    /// Hears of each that is complete.
    @ObservationIgnored var onDone: @MainActor (Download) async -> Void = { _ in }
    @ObservationIgnored private var telling: Task<Void, Never>?
    @ObservationIgnored let folder: URL
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let torrents: TorrentSource
    @ObservationIgnored private let links: LinkFetcher
    @ObservationIgnored private let room: @Sendable (URL) -> Int64
    @ObservationIgnored private let plain: URLSession

    /// What is known of one while it runs, before the screens hear of it.
    private struct Run {
        let id = UUID()
        var start: Int64
        var bytes: Int64
        var size: Int64?
        var shown: (bytes: Int64, at: ContinuousClock.Instant)?
        var copy: FileCopy?
        var work: Task<Void, Never>?
        var resumed = false
    }

    @ObservationIgnored private var runs: [UUID: Run] = [:]
    /// The end of a run that was stopped. The next one waits for it.
    @ObservationIgnored private var stopping: [UUID: Task<Void, Never>] = [:]
    /// How often one was tried in a row without getting anything.
    @ObservationIgnored private var misses: [UUID: Int] = [:]
    @ObservationIgnored private var clock: Task<Void, Never>?
    @ObservationIgnored private var takingOver: Task<Void, Never>?
    @ObservationIgnored private var connection: NWPathMonitor?
    /// `nil` until the system has said so.
    @ObservationIgnored private var isOnMobileData: Bool?
    @ObservationIgnored private let writer = DispatchQueue(label: "com.pplay.downloads", qos: .utility)

    init(folder: URL, defaults: UserDefaults = .standard, torrents: TorrentSource = TorrentEngine.shared,
         links: ((LinkFetcher.Way) -> URLSessionConfiguration)? = nil, plain: URLSession = .shared,
         room: @escaping @Sendable (URL) -> Int64 = { Downloads.room(at: $0) }) {
        (self.folder, self.defaults, self.torrents, self.plain, self.room) = (folder, defaults, torrents, plain, room)
        self.links = LinkFetcher(settings: links)
        onlyWiFi = defaults.object(forKey: "DownloadsOnlyWiFi") as? Bool ?? true
        keepsAhead = defaults.bool(forKey: "DownloadsAhead")
        spare = (defaults.object(forKey: "DownloadsSpare") as? Int64) ?? 5 << 30
        load()
        self.links.tell = { [weak self] in self?.hear($0, $1) }
    }

    /// Something else changed the settings.
    func readAgain() {
        onlyWiFi = defaults.object(forKey: "DownloadsOnlyWiFi") as? Bool ?? true
        keepsAhead = defaults.bool(forKey: "DownloadsAhead")
        spare = (defaults.object(forKey: "DownloadsSpare") as? Int64) ?? 5 << 30
    }

    /// Nothing is saved before the list was read. iOS can start the app while the device is still locked, and then it can't be.
    @ObservationIgnored private var hasLoaded = false

    private func load() {
        guard !hasLoaded else { return }
        let data: Data
        do { data = try Data(contentsOf: list) } catch {
            hasLoaded = (error as? CocoaError)?.code == .fileReadNoSuchFile
            return
        }
        hasLoaded = true
        let found = Saved.list(data, like: Download.example, needed: Download.needed)
        // The next save writes over the list. The films are still there, so whoever looks into it needs to know which is which.
        if found.lost != 0 { try? data.write(to: folder.appending(path: "List-unread.json"), options: .atomic) }
        var stored = found.values
        for index in stored.indices {
            stored[index].speed = nil
            stored[index].isRenewing = nil
            // The engine stopped with the app. What the system does with the links comes out in `wake`.
            if stored[index].state == .running { stored[index].state = .waiting }
        }
        items += stored
    }

    // MARK: What the screens ask for

    /// Starts to keep a source of the title that is open in the core. An earlier download of the same film makes way.
    /// - Parameters:
    ///   - addon: the name of the one that has it.
    ///   - isPicked: by hand, so no other source may take its place when this one fails.
    func add(_ source: Source, title: TitleRef, about: FilmAbout, addon: String? = nil, isPicked: Bool = true, with core: Core) async throws {
        let found = try await core.resolve(source)
        guard let film = PlayerItem(found.playback) else { throw DownloadProblem.noAddress }
        var origin = Download.Origin(source: source.id, saved: found.saved, headers: film.headers, magnet: film.magnet, file: found.file,
                                     asksSubtitles: found.moreSubtitles, isPicked: isPicked, addon: addon, subtitlesFrom: found.moreSubtitles)
        if film.magnet == nil {
            guard ["http", "https"].contains(film.url.scheme?.lowercased()) else { throw DownloadProblem.noAddress }
            guard !["m3u8", "mpd"].contains(film.url.pathExtension.lowercased()) else { throw DownloadProblem.notAFile }
            origin.url = film.url
        }
        origin.offered = film.subtitles.map { Download.Offered(url: $0.url, title: $0.title, language: $0.language) }

        await measure()
        let size = (found.size ?? source.size).flatMap { $0 > 0 ? $0 : nil }
        let earlier = find(title: title.id, video: title.video)
        if let earlier, earlier.origin.source == source.id, earlier.state == .done || earlier.isMoving { return }
        // The one that makes way needs no more room.
        let others = promised - (earlier.map { $0.isMoving ? max(0, ($0.size ?? 0) - $0.bytes) : 0 } ?? 0)
        guard (size ?? 0) + others + spare < free else { throw DownloadProblem.noRoom }
        if let earlier { remove(earlier.id) }
        try prepare()
        let item = Download(id: UUID(), title: title, about: about, size: size, origin: origin)
        items.insert(item, at: 0)
        save()
        pump()
        fetchSubtitles(item.id)
    }

    func pause(_ id: UUID) {
        guard find(id)?.isMoving == true else { return }
        halt(id)
        change(id) { $0.state = .paused }
        pump()
    }

    /// Also tries a failed one again.
    func resume(_ id: UUID) {
        guard let state = find(id)?.state, state != .done, state != .running else { return }
        halt(id)
        (misses[id], rests[id], renewals[id], tried[id]) = (nil, nil, nil, nil)
        change(id) {
            $0.state = .waiting
            $0.again = nil
        }
        pump()
    }

    func remove(_ id: UUID) {
        guard let index = items.firstIndex(where: { $0.id == id }) else { return }
        items.remove(at: index)
        save()
        halt(id)
        (misses[id], rests[id], renewals[id], tried[id]) = (nil, nil, nil, nil)
        let ended = stopping.removeValue(forKey: id), folder = self.folder
        Task {
            await ended?.value
            await Task.detached(priority: .utility) {
                let files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
                for file in files where file.lastPathComponent.hasPrefix(id.uuidString) { try? FileManager.default.removeItem(at: file) }
            }.value
            await measure()
        }
        pump()
    }

    func removeAll() { items.map(\.id).forEach(remove) }

    func find(title: String, video: String?) -> Download? {
        items.first { $0.title.id == title && ($0.title.video == video || !$0.title.isSeries) }
    }

    /// What to hand to a player. `nil` for one that isn't complete, or whose file is gone.
    func item(for download: Download) -> PlayerItem? {
        guard download.state == .done, let name = download.file else { return nil }
        let file = folder.appending(path: name)
        guard FileManager.default.fileExists(atPath: file.path) else { return nil }
        let about = download.about
        var item = PlayerItem(url: file, title: [about.title, about.detail].compactMap { $0 }.joined(separator: ", "), keepsTitle: true)
        item.subtitles = download.subtitles.map {
            PlayerItem.Subtitle(url: folder.appending(path: $0.file), title: $0.title, language: $0.language)
        }
        item.start = download.place
        return item
    }

    /// The viewer watches this one from the device.
    /// - Parameter episodes: what comes after it.
    func watches(_ id: UUID, before episodes: [Episode]) {
        guard keepsAhead, let one = find(id) else { return }
        let next = episodes.prefix(Self.ahead).filter { find(title: one.title.id, video: $0.id) == nil }.compactMap(one.next)
        for item in next {
            // They are about as large as this one. Nobody asked for them, so nobody is told when there is no room.
            guard one.bytes + promised + spare < free else { break }
            items.insert(item, at: 0)
        }
        guard !next.isEmpty else { return }
        save()
        pump()
        for item in next { fetchSubtitles(item.id) }
    }

    /// The viewer has seen this one to the end, and has closed it.
    func watched(_ id: UUID) {
        if keepsAhead, find(id)?.isEpisode == true { remove(id) }
    }

    /// Where the viewer stopped, for when the account has no place for it.
    func keep(place: TimeInterval, for id: UUID) { change(id) { $0.place = place } }

    // MARK: The app's life

    /// The app is on screen. Goes on with what isn't complete, and does nothing if there is none.
    func wake() {
        load()
        Task { await measure() }
        for item in items where item.again != nil { tryLater(item.id) }
        guard items.contains(where: \.isMoving) else { return }
        if takingOver == nil {
            takingOver = Task {
                let running = await links.takeOver()
                for id in running {
                    // Paused or deleted at the last moment, or a torrent now.
                    guard find(id)?.state == .waiting, runs[id] == nil else {
                        if runs[id] == nil { links.drop(id) }
                        continue
                    }
                    let bytes = find(id)?.bytes ?? 0
                    runs[id] = Run(start: bytes, bytes: bytes)
                    change(id) { $0.state = .running }
                }
                hasTakenOver = true
                pump()
                for item in items where !item.origin.asksSubtitles.isEmpty || !item.origin.offered.isEmpty { fetchSubtitles(item.id) }
            }
        } else {
            pump()
        }
    }

    /// The system started PPlay because links are complete.
    func catchUp(_ way: LinkFetcher.Way) async {
        wake()
        await links.catchUp(way)
        await takingOver?.value
        // iOS gives only seconds for this. What doesn't make it goes on when PPlay is opened.
        let end = ContinuousClock.now + .seconds(15)
        while items.contains(where: { $0.isRenewing == true }), .now < end { try? await Task.sleep(for: .milliseconds(100)) }
        await telling?.value
        flush()
    }

    /// Until it is known what the system went on with, no link starts, or it could come in twice.
    @ObservationIgnored private var hasTakenOver = false

    // MARK: Taking turns

    private func pump() {
        if !hasTakenOver, takingOver == nil, items.contains(where: { $0.state == .waiting }) { return wake() }
        guard hasTakenOver else { return }
        for id in items.reversed().map(\.id) {
            guard runs.count < Self.most else { break }
            // Starting one that fails at once starts others, so each is looked up again.
            guard let item = find(id), item.state == .waiting, retrying[id] == nil else { continue }
            if item.origin.magnet == nil { startLink(item) } else if mayUseTorrents { startTorrent(item) }
        }
        tick()
    }

    private func startLink(_ item: Download) {
        guard let url = item.origin.url else { return fail(item.id, DownloadProblem.noAddress) }
        var request = URLRequest(url: url)
        for (name, value) in item.origin.headers { request.setValue(value, forHTTPHeaderField: name) }
        var run = Run(start: item.bytes, bytes: item.bytes)
        let before = stopping.removeValue(forKey: item.id), number = run.id, id = item.id
        change(id) { $0.state = .running }
        run.work = Task {
            await before?.value
            guard runs[id]?.id == number else { return }
            let kept = resumeFile(id)
            let data = try? Data(contentsOf: kept)
            // Good for one try only.
            try? FileManager.default.removeItem(at: kept)
            runs[id]?.resumed = data != nil
            if data == nil { runs[id]?.start = 0; runs[id]?.bytes = 0 }
            links.start(id, request, resume: data, way: onlyWiFi ? .wifi : .any)
        }
        runs[id] = run
    }

    private func startTorrent(_ item: Download) {
        guard let magnet = item.origin.magnet else { return }
        var run = Run(start: item.bytes, bytes: item.bytes)
        let before = stopping.removeValue(forKey: item.id), number = run.id, id = item.id
        change(id) { $0.state = .running }
        run.work = Task {
            await before?.value
            do {
                try Task.checkCancellation()
                let torrent = try await torrents.open(magnet, for: number)
                try Task.checkCancellation()
                guard let film = torrent.chosen ?? torrent.videos.max(by: { $0.length < $1.length }) else { throw TorrentProblem.noVideo }
                let part = folder.appending(path: "\(id.uuidString).part")
                let copy = FileCopy(to: part)
                runs[id]?.copy = copy
                runs[id]?.size = film.length
                await measure()
                guard film.length - item.bytes + spare < free else { throw DownloadProblem.noRoom }
                try await copy.run(from: torrent.link(to: film), length: film.length)
                try Task.checkCancellation()
                complete(id, part, ending: Download.ending([film.name], type: nil))
            } catch {
                if !Task.isCancelled, runs[id]?.id == number {
                    let isAlive = await torrents.answers()
                    if !Task.isCancelled { stopped(id, error, isCertain: isAlive && !(error is URLError)) }
                }
            }
            await torrents.close(number)
        }
        runs[id] = run
    }

    /// Ends a run without saying what comes next.
    private func halt(_ id: UUID) {
        retrying.removeValue(forKey: id)?.cancel()
        change(id) { $0.isRenewing = nil }
        guard let run = runs.removeValue(forKey: id) else { return }
        note(id, run)
        change(id) { $0.speed = nil }
        run.work?.cancel()
        let isTorrent = find(id)?.origin.magnet != nil
        stopping[id] = Task {
            await run.work?.value
            if !isTorrent, let data = await links.pause(id) { try? data.write(to: resumeFile(id), options: .atomic) }
        }
    }

    private func resumeFile(_ id: UUID) -> URL { folder.appending(path: "\(id.uuidString).resume") }

    // MARK: How it goes

    private func hear(_ id: UUID, _ event: LinkFetcher.Event) {
        guard let item = find(id), item.state != .done else { return links.drop(id) }
        switch event {
        case .got(let bytes, let size):
            runs[id]?.bytes = bytes
            if let size { runs[id]?.size = size }
        case .finished(let file, let answer):
            let names = [item.origin.file, answer?.suggestedFilename, item.origin.url?.lastPathComponent]
            complete(id, file, ending: Download.ending(names, type: answer?.mimeType))
        case .stopped(let error, let resume):
            if let resume { try? resume.write(to: resumeFile(id), options: .atomic) }
            if item.state == .running { stopped(id, error) }
        case .refused(let problem):
            fail(id, problem)
        }
    }

    private func complete(_ id: UUID, _ file: URL, ending: String) {
        let name = "\(id.uuidString).\(ending)", place = folder.appending(path: name)
        do {
            try prepare()
            try? FileManager.default.removeItem(at: place)
            try FileManager.default.moveItem(at: file, to: place)
        } catch { return fail(id, error) }
        let size = (try? place.resourceValues(forKeys: [.fileSizeKey]))?.fileSize.map(Int64.init)
        runs[id] = nil
        (misses[id], rests[id], renewals[id], tried[id]) = (nil, nil, nil, nil)
        change(id) {
            $0.state = .done
            $0.file = name
            $0.bytes = size ?? $0.bytes
            $0.size = $0.bytes
            $0.speed = nil
        }
        if let done = find(id) {
            telling = Task { [telling] in
                await telling?.value
                await onDone(done)
            }
        }
        Task { await measure() }
        pump()
    }

    @ObservationIgnored private var retrying: [UUID: Task<Void, Never>] = [:]

    /// Tries again as long as that gets it further, and a few times when it doesn't.
    private func stopped(_ id: UUID, _ error: Error, isCertain: Bool = false) {
        guard let run = runs[id] else { return }
        let gained = max(run.bytes, run.copy?.written ?? 0) > run.start
        misses[id] = gained ? 0 : misses[id, default: 0] + 1
        // What it went on from was no good, so the next try starts over.
        if run.resumed, !gained { try? FileManager.default.removeItem(at: resumeFile(id)) }
        guard !isCertain || gained, misses[id, default: 0] < 3 else { return fail(id, error) }
        note(id, run)
        runs[id] = nil
        change(id) {
            $0.state = .waiting
            $0.speed = nil
        }
        retrying[id] = Task {
            try? await Task.sleep(for: .seconds(3))
            guard !Task.isCancelled else { return }
            retrying[id] = nil
            pump()
        }
        pump()
    }

    private func fail(_ id: UUID, _ error: Error) {
        let run = runs.removeValue(forKey: id)
        if let run { note(id, run) }
        guard let item = find(id) else { return }
        if (error as? DownloadProblem)?.isAboutTheLink == true, item.origin.magnet == nil, renewals[id, default: 0] < Self.mostRenewals {
            return renew(item, wentOn: run?.resumed == true, error)
        }
        let passes = Self.passes(error) && rests[id, default: 0] < Self.rest.count
        change(id) {
            $0.state = .failed(error.localizedDescription)
            $0.speed = nil
            $0.isRenewing = nil
            $0.again = passes ? Date() + Self.rest[rests[id, default: 0]] : nil
        }
        if passes {
            rests[id, default: 0] += 1
            tryLater(id)
        }
        pump()
    }

    // MARK: Recovering

    /// How often each was given a new link since it was last started by hand, and the links that were no good.
    @ObservationIgnored private var renewals: [UUID: Int] = [:]
    @ObservationIgnored private var tried: [UUID: Set<URL>] = [:]
    private static let mostRenewals = 4
    /// How often each waited for better times, and how long it does so each time.
    @ObservationIgnored private var rests: [UUID: Int] = [:]
    private static let rest: [TimeInterval] = [60, 5 * 60, 15 * 60, 60 * 60, 60 * 60, 60 * 60]

    /// No connection, or a server or other people who aren't there at the moment.
    private static func passes(_ error: Error) -> Bool {
        switch error {
        case DownloadProblem.refused(let status): !DownloadProblem.refused(status).isAboutTheLink
        case DownloadProblem.cutShort, TorrentProblem.nobody: true
        case let error as URLError: ![.badURL, .unsupportedURL, .cannotWriteToFile, .cannotCreateFile].contains(error.code)
        default: false
        }
    }

    /// Links run out, often within a day. The add-on gives a new one for the same file, or has another that will do.
    /// - Parameter wentOn: it had begun earlier, and only the address it was redirected to then can be what ran out.
    private func renew(_ item: Download, wentOn: Bool, _ why: Error) {
        let id = item.id
        renewals[id, default: 0] += 1
        change(id) {
            $0.state = .waiting
            $0.speed = nil
            $0.isRenewing = true
        }
        retrying[id]?.cancel()
        retrying[id] = Task {
            var found: FreshSource.Found?, hasAnswer = false
            if !wentOn {
                if let url = item.origin.url { tried[id, default: []].insert(url) }
                if let source = FreshSource(saved: item.origin.saved), let answer = await fetch(source.address) {
                    hasAnswer = true
                    found = source.choose(from: answer, without: tried[id] ?? [], mayChange: item.origin.isPicked == false, on: .current)
                }
            }
            guard !Task.isCancelled else { return }
            retrying[id] = nil
            if found == nil, item.origin.cameByItself == true, item.origin.url == nil {
                // The add-on doesn't have it. The viewer never asked for it, so it goes without a word.
                if hasAnswer { return remove(id) }
                renewals[id] = nil
                return fail(id, URLError(.notConnectedToInternet))
            }
            guard wentOn || found != nil else {
                renewals[id] = Self.mostRenewals
                return fail(id, why)
            }
            // Nothing of what is there fits to another link.
            try? FileManager.default.removeItem(at: resumeFile(id))
            change(id) {
                $0.isRenewing = nil
                $0.bytes = 0
                guard let found else { return }
                ($0.origin.url, $0.origin.headers) = (found.url, found.headers)
                $0.origin.file = found.file ?? $0.origin.file
                guard let saved = found.saved else { return }
                ($0.origin.saved, $0.origin.source, $0.size) = (saved, "", found.size)
                $0.about.source = [found.summary, item.origin.addon].compactMap { $0 }.joined(separator: " from ")
            }
            pump()
        }
        pump()
    }

    /// For what failed and can pass: once its time has come, and at the latest when PPlay is opened after that.
    private func tryLater(_ id: UUID) {
        guard let again = find(id)?.again, retrying[id] == nil else { return }
        retrying[id] = Task {
            try? await Task.sleep(for: .seconds(max(0, again.timeIntervalSinceNow)))
            guard !Task.isCancelled else { return }
            retrying[id] = nil
            misses[id] = nil
            change(id) {
                $0.state = .waiting
                $0.again = nil
            }
            pump()
        }
    }

    private func note(_ id: UUID, _ run: Run) {
        change(id) {
            $0.bytes = max(run.bytes, run.copy?.written ?? 0)
            if let size = run.size { $0.size = size }
        }
    }

    /// Tells the screens how far it is, once a second, for as long as anything runs.
    private func tick() {
        guard clock == nil, !runs.isEmpty else { return }
        clock = Task {
            var beats = 0
            while !runs.isEmpty {
                try? await Task.sleep(for: .seconds(1))
                beats += 1
                show()
                if beats % 10 == 0 {
                    save()
                    await measure()
                    if free < spare { stopForRoom() }
                }
            }
            clock = nil
        }
    }

    private func show() {
        let now = ContinuousClock.now
        var items = self.items
        for index in items.indices {
            let id = items[index].id
            guard var run = runs[id] else { continue }
            if let copy = run.copy { run.bytes = copy.written }
            if let shown = run.shown {
                let speed = max(0, Double(run.bytes - shown.bytes) / ((now - shown.at) / .seconds(1)))
                items[index].speed = items[index].speed.map { $0 * 0.7 + speed * 0.3 } ?? speed
            }
            run.shown = (run.bytes, now)
            runs[id] = run
            items[index].bytes = run.bytes
            if let size = run.size { items[index].size = size }
        }
        if items != self.items { self.items = items }
    }

    private func stopForRoom() {
        for id in runs.keys {
            halt(id)
            change(id) { $0.state = .failed(DownloadProblem.noRoom.localizedDescription) }
        }
    }

    // MARK: Subtitles

    @ObservationIgnored private var asking: Set<UUID> = []

    private func fetchSubtitles(_ id: UUID) {
        guard let origin = find(id)?.origin, !origin.asksSubtitles.isEmpty || !origin.offered.isEmpty,
              asking.insert(id).inserted else { return }
        Task {
            defer { asking.remove(id) }
            var more: [Download.Offered] = [], unanswered: [URL] = []
            for address in origin.asksSubtitles {
                guard let data = await fetch(address), let answer = try? JSONDecoder().decode(SubtitleAnswer.self, from: data) else {
                    unanswered.append(address)
                    continue
                }
                more += answer.offered
            }
            var kept: [Download.Subtitles] = [], missed: [Download.Offered] = []
            for offer in Download.wanted(origin.offered, more) {
                guard let data = await fetch(offer.url), !data.isEmpty else {
                    missed.append(offer)
                    continue
                }
                let ending = offer.url.pathExtension.lowercased()
                let name = "\(id.uuidString)-\(UUID().uuidString.prefix(8)).\(["srt", "vtt", "ass", "ssa"].contains(ending) ? ending : "srt")"
                // It may have been deleted in the meantime.
                guard find(id) != nil, (try? data.write(to: folder.appending(path: name))) != nil else { return }
                kept.append(Download.Subtitles(file: name, title: offer.title, language: offer.language))
            }
            // What didn't come in is asked for again at the next start.
            change(id) {
                $0.subtitles += kept
                $0.origin.offered = missed
                $0.origin.asksSubtitles = unanswered
            }
        }
    }

    private func fetch(_ url: URL) async -> Data? {
        guard let (data, answer) = try? await plain.data(from: url), (answer as? HTTPURLResponse)?.statusCode ?? 200 == 200,
              data.count < 10_000_000 else { return nil }
        return data
    }

    // MARK: The connection

    private var mayUseTorrents: Bool {
        guard onlyWiFi else { return true }
        if connection == nil {
            let connection = NWPathMonitor()
            self.connection = connection
            connection.pathUpdateHandler = { [weak self] path in
                MainActor.assumeIsolated { self?.connect(isOnMobileData: path.usesInterfaceType(.cellular)) }
            }
            connection.start(queue: .main)
        }
        return isOnMobileData == false
    }

    private func connect(isOnMobileData: Bool) {
        guard isOnMobileData != self.isOnMobileData else { return }
        self.isOnMobileData = isOnMobileData
        // The system does this itself for links.
        if isOnMobileData, onlyWiFi {
            for item in items where item.state == .running && item.origin.magnet != nil {
                halt(item.id)
                change(item.id) { $0.state = .waiting }
            }
        }
        pump()
    }

    // MARK: Storage

    private var list: URL { folder.appending(path: "List.json") }

    private func find(_ id: UUID) -> Download? { items.first { $0.id == id } }

    private func change(_ id: UUID, _ edit: (inout Download) -> Void) {
        guard let index = items.firstIndex(where: { $0.id == id }) else { return }
        var item = items[index]
        edit(&item)
        guard item != items[index] else { return }
        items[index] = item
        save()
    }

    /// Films can be fetched again, so they stay out of backups.
    private func prepare() throws {
        var folder = self.folder
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
    }

    private func save() {
        guard hasLoaded, let data = try? JSONEncoder().encode(items) else { return }
        writer.async { [list] in try? data.write(to: list, options: .atomic) }
    }

    /// Waits until the list is saved.
    func flush() { writer.sync {} }

    private func measure() async {
        let folder = self.folder, room = self.room
        let free = await Task.detached(priority: .utility) { room(folder) }.value
        if free != self.free { self.free = free }
    }

    nonisolated static func room(at folder: URL) -> Int64 {
        // The folder itself is only there after the first download.
        let values = try? URL.applicationSupportDirectory.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        return values?.volumeAvailableCapacityForImportantUsage ?? 0
    }
}

/// What an add-on answers when it is asked for subtitles.
struct SubtitleAnswer: Decodable {
    struct Entry: Decodable {
        var url: String
        var lang: String
        var label: String?
    }

    var subtitles: [Entry]

    var offered: [Download.Offered] {
        subtitles.compactMap { entry in
            URL(address: entry.url).map { Download.Offered(url: $0, title: entry.label ?? "", language: entry.lang) }
        }
    }
}
