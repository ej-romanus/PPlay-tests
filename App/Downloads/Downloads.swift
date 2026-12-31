import AVFoundation
import Foundation
import Network
import Observation

/// The films and episodes that are kept on this device. Main thread only.
///
/// Direct links go on while PPlay is closed. Torrents need its engine: they go on for as long as `AwayWork` gets time for them, and
/// otherwise when PPlay is opened again.
@MainActor @Observable
final class Downloads {
    static let shared: Downloads = {
        let downloads = Downloads(folder: .appSupport.appending(path: "Downloads", directoryHint: .isDirectory))
        // Whoever looks at PPlay sees it there.
        downloads.onDone = { if !Device.isInFront { await Notices.shared.say($0) } }
        downloads.away = .shared
        downloads.onNew = { title, episodes in
            guard let number = VideoNumber(title: title, video: title.video, episodes: episodes) else { return }
            Task.detached(priority: .utility) { await SkipFinder().learn(number) }
        }
        return downloads
    }()

    /// Newest first. While something comes in, this changes once a second.
    private(set) var items: [Download] = [] { didSet { lookAtSign() } }
    /// How they stand, for outside of their page. It changes rarely.
    private(set) var sign = Sign.none
    /// What is left on the device.
    private(set) var free: Int64 = 0

    var onlyWiFi: Bool {
        didSet {
            guard onlyWiFi != oldValue else { return }
            defaults.set(onlyWiFi, forKey: "DownloadsOnlyWiFi")
            usesMobileOnce = false
            startOver()
        }
    }

    /// Why nothing comes in, although nothing is wrong with the downloads.
    enum Hold { case wifi, connection }

    /// `nil` as well while the system hasn't said anything yet.
    private(set) var hold: Hold?
    /// Until all of this is here, mobile data may be used.
    private(set) var usesMobileOnce = false

    func useMobileOnce() {
        guard isOnlyWiFi else { return }
        usesMobileOnce = true
        startOver()
    }

    private var isOnlyWiFi: Bool { onlyWiFi && !usesMobileOnce }

    /// What is on its way began under another rule.
    private func startOver() {
        for item in items where item.state == .running {
            halt(item.id)
            change(item.id) { $0.state = .waiting }
        }
        lookAtHold()
        pump()
    }

    /// Of a series that is watched from the device, the next episodes come by themselves and the watched ones go.
    var keepsAhead: Bool {
        didSet { if keepsAhead != oldValue { defaults.set(keepsAhead, forKey: "DownloadsAhead") } }
    }

    /// How many episodes come by themselves.
    static let ahead = 2

    /// This much always stays free.
    var spare: Int64 {
        didSet {
            guard spare != oldValue else { return }
            defaults.set(spare, forKey: "DownloadsSpare")
            Task { await measureAndGoOn() }
        }
    }

    /// Films and episodes that get a source by themselves come as smaller files.
    var takesSmaller: Bool {
        didSet { if takesSmaller != oldValue { defaults.set(takesSmaller, forKey: "DownloadsSmaller") } }
    }

    /// The largest file that comes by itself. `nil` for as large as there is room.
    func cap(isEpisode: Bool) -> Int64? { takesSmaller ? (isEpisode ? 4 : 12) << 30 : nil }

    var used: Int64 { items.reduce(0) { $0 + $1.bytes } }

    /// What those on their way will still take.
    private var promised: Int64 { items.reduce(0) { $0 + ($1.isMoving ? $1.missing : 0) } }

    /// More at once would only share the same connection.
    private static let most = 2

    /// As many run as may, so the others wait for their turn.
    var isFull: Bool { items.count { $0.state == .running } >= Self.most }

    /// Hears of each that is complete.
    /// It was asked for just now. The episodes are those of its series, as far as they are known.
    @ObservationIgnored var onNew: @MainActor (TitleRef, [Episode]) -> Void = { _, _ in }
    @ObservationIgnored var onDone: @MainActor (Download) async -> Void = { _ in }
    /// `nil` in tests.
    @ObservationIgnored var away: AwayWork?
    @ObservationIgnored private var telling: Task<Void, Never>?
    @ObservationIgnored let folder: DownloadFolder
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
        var pace = DownloadPace()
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
    @ObservationIgnored private var net: (isThere: Bool, isDear: Bool)?
    /// Tests say themselves how the device is connected.
    @ObservationIgnored var asksTheSystem = true

    init(folder: URL, defaults: UserDefaults = .standard, torrents: TorrentSource = TorrentEngine.shared,
         links: ((LinkFetcher.Way) -> URLSessionConfiguration)? = nil, plain: URLSession = .unkept,
         room: @escaping @Sendable (URL) -> Int64 = { DownloadFolder.room(at: $0) }, seal: @escaping @Sendable () throws -> Seal = Seal.current) {
        (self.folder, self.defaults, self.torrents, self.plain, self.room) = (DownloadFolder(folder, seal: seal), defaults, torrents, plain, room)
        self.links = LinkFetcher(settings: links)
        onlyWiFi = defaults.object(forKey: "DownloadsOnlyWiFi") as? Bool ?? true
        keepsAhead = defaults.bool(forKey: "DownloadsAhead")
        spare = (defaults.object(forKey: "DownloadsSpare") as? Int64) ?? 5 << 30
        takesSmaller = defaults.bool(forKey: "DownloadsSmaller")
        load()
        self.links.tell = { [weak self] in self?.hear($0, $1) }
    }

    /// Something else changed the settings.
    func readAgain() {
        onlyWiFi = defaults.object(forKey: "DownloadsOnlyWiFi") as? Bool ?? true
        keepsAhead = defaults.bool(forKey: "DownloadsAhead")
        spare = (defaults.object(forKey: "DownloadsSpare") as? Int64) ?? 5 << 30
        takesSmaller = defaults.bool(forKey: "DownloadsSmaller")
    }

    // MARK: Outside of their page

    private static let seenKey = "DownloadsFailedSeen"

    private func lookAtSign() {
        let now = Sign(items, seen: Set(defaults.stringArray(forKey: Self.seenKey) ?? []))
        if now != sign { sign = now }
    }

    /// The viewer has the list in front of them. What failed until now needs no mark any more.
    func seeFailed() {
        defaults.set(items.filter(\.state.isFailed).map(\.id.uuidString), forKey: Self.seenKey)
        lookAtSign()
    }

    /// Nothing is saved before the list was read. iOS can start the app while the device is still locked, and then it can't be.
    @ObservationIgnored private var hasLoaded = false

    private func load() {
        guard !hasLoaded, var stored = folder.read() else { return }
        hasLoaded = true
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
        let size = (found.size ?? source.size).flatMap { $0 > 0 ? $0 : nil }
        var origin = Download.Origin(source: source.id, saved: found.saved, headers: film.headers, magnet: film.magnet, file: found.file,
                                     asksSubtitles: found.moreSubtitles, isPicked: isPicked, addon: addon, subtitlesFrom: found.moreSubtitles,
                                     promised: size)
        if film.magnet == nil {
            guard ["http", "https"].contains(film.url.scheme?.lowercased()) else { throw DownloadProblem.noAddress }
            guard !["m3u8", "mpd"].contains(film.url.pathExtension.lowercased()) else { throw DownloadProblem.notAFile }
            origin.url = film.url
        }
        origin.offered = film.subtitles.map { Download.Offered(url: $0.url, title: $0.title, language: $0.language) }

        await measure()
        let earlier = find(title: title.id, video: title.video)
        if let earlier, earlier.origin.source == source.id, earlier.state == .done || earlier.isMoving { return }
        // The one that makes way needs no more room.
        let others = promised - (earlier.map { $0.isMoving ? $0.missing : 0 } ?? 0)
        guard (size ?? 0) + others + spare < free else { throw DownloadProblem.noRoom }
        if let earlier { remove(earlier.id) }
        try folder.prepare()
        let details = core.isAt(title) ? core.title?.details : nil
        let item = Download(id: UUID(), title: title, about: about, size: size, origin: origin, countries: details?.countries, genres: details?.genres)
        items.insert(item, at: 0)
        save()
        pump()
        fetchSubtitles(item.id)
        onNew(title, details?.videos ?? [])
    }

    func pause(_ id: UUID) {
        guard find(id)?.isMoving == true else { return }
        halt(id)
        change(id) { $0.state = .paused }
        pump()
    }

    func pauseAll() { items.filter(\.isMoving).map(\.id).forEach(pause) }

    func resumeAll() { items.filter { $0.state == .paused }.reversed().map(\.id).forEach(resume) }

    func retryAll() { items.filter(\.state.isFailed).reversed().map(\.id).forEach(resume) }

    /// It waits, and others start before it.
    func waitsBehind(_ id: UUID) -> Bool {
        guard find(id)?.state == .waiting else { return false }
        return items.last { $0.state == .waiting }?.id != id
    }

    /// This one starts before the others that wait. What runs goes on.
    func putFirst(_ id: UUID) {
        guard let place = items.firstIndex(where: { $0.id == id }), items[place].state == .waiting,
              let last = items.lastIndex(where: { $0.state == .waiting }), last != place else { return }
        items.insert(items.remove(at: place), at: last)
        save()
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
            $0.lacksRoom = nil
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
                let files = (try? FileManager.default.contentsOfDirectory(at: folder.url, includingPropertiesForKeys: nil)) ?? []
                for file in files where file.lastPathComponent.hasPrefix(id.uuidString) { try? FileManager.default.removeItem(at: file) }
            }.value
            await measureAndGoOn()
        }
        pump()
    }

    /// The time that torrents got after PPlay was left is over.
    /// - Parameter paused: they wait for the viewer, instead of until PPlay is open again.
    func leaveTorrents(paused: Bool) {
        for item in items where item.origin.magnet != nil && (item.state == .running || paused && item.state == .waiting) {
            halt(item.id)
            change(item.id) { $0.state = paused ? .paused : .waiting }
        }
        flush()
    }

    /// Those that were stopped have closed their files.
    func settled() async { for ended in stopping.values { await ended.value } }

    func removeAll() { items.map(\.id).forEach(remove) }

    func find(title: String, video: String?) -> Download? {
        items.first { $0.title.id == title && ($0.title.video == video || !$0.title.isSeries) }
    }

    /// What to hand to a player. `nil` for one that isn't complete, or whose file is gone.
    func item(for download: Download) -> PlayerItem? {
        guard download.state == .done, let name = download.file else { return nil }
        let file = folder.file(name)
        guard FileManager.default.fileExists(atPath: file.path) else { return nil }
        let about = download.about
        var item = PlayerItem(url: file, title: [about.title, about.detail].compactMap { $0 }.joined(separator: ", "), keepsTitle: true)
        item.subtitles = download.subtitles.map {
            PlayerItem.Subtitle(url: folder.file($0.file), title: $0.title, language: $0.language)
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
        if keepsAhead, find(id)?.isEpisode == true { remove(id) } else { change(id) { $0.isSeen = true } }
    }

    /// Where the viewer stopped, for when the account has no place for it.
    func keep(place: TimeInterval, for id: UUID) { change(id) { $0.place = place } }

    /// The core has the page of a title that may have been kept before PPlay kept this with it.
    func learn(countries: [String], genres: [String], of title: TitleRef) {
        guard let one = items.finished(title), one.countries == nil else { return }
        change(one.id) { ($0.countries, $0.genres) = (countries, genres) }
    }

    // MARK: The app's life

    /// The app is on screen. Goes on with what isn't complete, and does nothing if there is none.
    func wake() {
        load()
        Task { await measureAndGoOn() }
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
        followConnection()
        if !hasTakenOver, takingOver == nil, items.contains(where: { $0.state == .waiting }) { return wake() }
        guard hasTakenOver else { return }
        for id in items.reversed().map(\.id) {
            guard runs.count < Self.most else { break }
            // Starting one that fails at once starts others, so each is looked up again.
            guard let item = find(id), item.state == .waiting, retrying[id] == nil else { continue }
            if !fits(item) { change(id) { ($0.state, $0.lacksRoom) = (Self.full, true) } }
            else if item.origin.magnet == nil { startLink(item) } else if mayUseTorrents { startTorrent(item) }
        }
        tick()
        away?.follow(self)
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
            let data = folder.takeResume(id)
            runs[id]?.resumed = data != nil
            if data == nil { runs[id]?.start = 0; runs[id]?.bytes = 0 }
            links.start(id, request, resume: data, way: isOnlyWiFi ? .wifi : .any)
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
                let part = folder.file("\(id.uuidString).part")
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
            if !isTorrent, let data = await links.pause(id) { folder.keep(resume: data, for: id) }
        }
    }

    // MARK: How it goes

    private func hear(_ id: UUID, _ event: LinkFetcher.Event) {
        guard let item = find(id), item.state != .done else { return links.drop(id) }
        switch event {
        case .got(let bytes, let size):
            if let size, runs[id]?.size == nil, StandInClip.isTooSmall(size, for: item.origin.promised) { return isNoFilm(id) }
            runs[id]?.bytes = bytes
            if let size { runs[id]?.size = size }
        case .finished(let file, let answer):
            let names = [item.origin.file, answer?.suggestedFilename, item.origin.url?.lastPathComponent]
            let size = ((try? FileManager.default.attributesOfItem(atPath: file.path))?[.size] as? NSNumber)?.int64Value ?? 0
            if StandInClip.isTooSmall(size, for: item.origin.promised) { return isNoFilm(id) }
            let ending = Download.ending(names, type: answer?.mimeType)
            if item.origin.promised == nil, size < StandInClip.most, VideoNumber(title: item.title.id, video: item.title.video) != nil {
                listen(to: file, of: item, name: names.compactMap { $0 }.first ?? "", ending: ending)
            } else {
                complete(id, file, ending: ending)
            }
        case .stopped(let error, let resume):
            if let resume { folder.keep(resume: resume, for: id) }
            if item.state == .running { stopped(id, error) }
        case .refused(let problem):
            fail(id, problem)
        }
    }

    /// The service will have the film itself later.
    private func isNoFilm(_ id: UUID) {
        links.drop(id)
        folder.dropResume(id)
        runs[id]?.bytes = 0
        fail(id, DownloadProblem.notReady)
    }

    /// The add-on didn't say how large the film is, and this is very small. Its length tells whether it is one.
    private func listen(to file: URL, of item: Download, name: String, ending: String) {
        let id = item.id, part = folder.file("\(id.uuidString).part")
        do {
            // It is gone once this returns.
            try? FileManager.default.removeItem(at: part)
            try FileManager.default.moveItem(at: file, to: part)
        } catch { return fail(id, error) }
        var run = runs[id] ?? Run(start: item.bytes, bytes: item.bytes)
        let number = run.id
        run.work = Task {
            // Players' files are read by their ending.
            let film = folder.file("\(id.uuidString).clip.\(ending)")
            try? FileManager.default.removeItem(at: film)
            try? FileManager.default.linkItem(at: part, to: film)
            let length = (try? await AVURLAsset(url: film).load(.duration).seconds) ?? 0
            try? FileManager.default.removeItem(at: film)
            guard !Task.isCancelled, runs[id]?.id == number else { return }
            if length.isFinite, StandInClip.isOne(name, length: length, isKnown: true) {
                try? FileManager.default.removeItem(at: part)
                isNoFilm(id)
            } else {
                complete(id, part, ending: ending)
            }
        }
        runs[id] = run
        change(id) { $0.state = .running }
    }

    private func complete(_ id: UUID, _ file: URL, ending: String) {
        let name = "\(id.uuidString).\(ending)", size: Int64?
        do { size = try folder.take(file, as: name) } catch { return fail(id, error) }
        runs[id] = nil
        (misses[id], rests[id], renewals[id], tried[id]) = (nil, nil, nil, nil)
        change(id) {
            $0.state = .done
            $0.file = name
            $0.bytes = size ?? $0.bytes
            $0.size = $0.bytes
            $0.speed = nil
            $0.lacksRoom = nil
        }
        if let done = find(id) {
            telling = Task { [telling] in
                await telling?.value
                await onDone(done)
            }
        }
        Task { await measureAndGoOn() }
        pump()
    }

    @ObservationIgnored private var retrying: [UUID: Task<Void, Never>] = [:]

    /// Tries again as long as that gets it further, and a few times when it doesn't.
    private func stopped(_ id: UUID, _ error: Error, isCertain: Bool = false) {
        guard let run = runs[id] else { return }
        let gained = max(run.bytes, run.copy?.written ?? 0) > run.start
        misses[id] = gained ? 0 : misses[id, default: 0] + 1
        // What it went on from was no good, so the next try starts over.
        if run.resumed, !gained { folder.dropResume(id) }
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
        let passes = Self.passes(error) && rests[id, default: 0] < Self.mostRests, isNoFilm = error as? DownloadProblem == .notReady
        change(id) {
            $0.state = .failed(error.localizedDescription)
            $0.speed = nil
            $0.isRenewing = nil
            $0.again = passes ? Date() + Self.rest[min(rests[id, default: 0], Self.rest.count - 1)] : nil
            $0.lacksRoom = error as? DownloadProblem == .noRoom ? true : nil
            // The clip's size says nothing about the film.
            if isNoFilm { ($0.bytes, $0.size) = (0, $0.origin.promised) }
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
    private static let rest: [TimeInterval] = [60, 5 * 60, 15 * 60, 60 * 60, 60 * 60, 60 * 60, 6 * 3600]
    private static let mostRests = 30

    /// No connection, or a server or other people who aren't there at the moment.
    private static func passes(_ error: Error) -> Bool {
        switch error {
        case DownloadProblem.refused(let status): !DownloadProblem.refused(status).isAboutTheLink
        case DownloadProblem.cutShort, DownloadProblem.notReady, TorrentProblem.nobody: true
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
                if let source = FreshSource(saved: item.origin.saved), let answer = await plain.words(at: source.address) {
                    hasAnswer = true
                    let screen = await Task.detached { Screen.current }.value
                    found = source.choose(from: answer, without: tried[id] ?? [], mayChange: item.origin.isPicked == false, of: item.title,
                                          cap: cap(isEpisode: item.isEpisode), on: screen)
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
            folder.dropResume(id)
            change(id) {
                $0.isRenewing = nil
                $0.bytes = 0
                guard let found else { return }
                ($0.origin.url, $0.origin.headers) = (found.url, found.headers)
                $0.origin.file = found.file ?? $0.origin.file
                $0.origin.promised = found.size ?? $0.origin.promised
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
            items[index].speed = run.pace.speed(at: run.bytes, now)
            items[index].minutesLeft = (run.size ?? items[index].size).flatMap { run.pace.minutes(for: max(0, $0 - run.bytes)) }
            runs[id] = run
            items[index].bytes = run.bytes
            if let size = run.size { items[index].size = size }
        }
        if items != self.items { self.items = items }
    }

    private static var full: Download.State { .failed(DownloadProblem.noRoom.localizedDescription) }

    private func stopForRoom() {
        // Those that wait would only fill the rest.
        for item in items where item.isMoving {
            halt(item.id)
            change(item.id) { ($0.state, $0.lacksRoom) = (Self.full, true) }
        }
    }

    /// Whether there is room for this one beside those that run. One whose size nobody knows gets its chance.
    private func fits(_ item: Download) -> Bool {
        guard free > 0, let size = item.size else { return true }
        let others = items.reduce(0) { $0 + ($1.state == .running && $1.id != item.id ? $1.missing : 0) }
        return size - item.bytes + others + spare < free
    }

    /// Those that stopped for lack of room go on when there is enough again, the first one first.
    func measureAndGoOn() async {
        await measure()
        // A little more than it takes, or one would start and stop in turns.
        var left = free - spare - promised - 1 << 30
        for item in items.reversed() where item.lacksRoom == true && item.state.isFailed {
            let need = item.size == nil ? 2 << 30 : item.missing
            guard need < left else { continue }
            left -= need
            resume(item.id)
        }
    }

    // MARK: Subtitles

    @ObservationIgnored private var asking: Set<UUID> = []

    private func fetchSubtitles(_ id: UUID) {
        guard let origin = find(id)?.origin, !origin.asksSubtitles.isEmpty || !origin.offered.isEmpty,
              asking.insert(id).inserted else { return }
        Task {
            defer { asking.remove(id) }
            let source = DownloadSubtitles(folder: folder, session: plain)
            guard let found = await source.fetch(for: id, origin, isWanted: { find(id) != nil }) else { return }
            change(id) {
                $0.subtitles += found.kept
                $0.origin.offered = found.missed
                $0.origin.asksSubtitles = found.unanswered
            }
        }
    }

    // MARK: The connection

    /// Nothing is said before the system has answered.
    private var mayUseTorrents: Bool { isOnlyWiFi ? net?.isDear == false : true }

    /// Only while something is on its way.
    private func followConnection() {
        guard items.contains(where: \.isMoving) else {
            connection?.cancel()
            if connection != nil { (connection, net) = (nil, nil) }
            usesMobileOnce = false
            return lookAtHold()
        }
        guard connection == nil, asksTheSystem else { return }
        let connection = NWPathMonitor()
        self.connection = connection
        connection.pathUpdateHandler = { [weak self] path in
            // Another device's mobile data counts as well.
            let isThere = path.status != .unsatisfied, isDear = path.usesInterfaceType(.cellular) || path.isExpensive
            MainActor.assumeIsolated { self?.connect(isThere: isThere, isDear: isDear) }
        }
        connection.start(queue: .main)
    }

    func connect(isThere: Bool, isDear: Bool) {
        if let net, net == (isThere, isDear) { return }
        net = (isThere, isDear)
        lookAtHold()
        // The system does this itself for links.
        if isDear, isOnlyWiFi {
            for item in items where item.state == .running && item.origin.magnet != nil {
                halt(item.id)
                change(item.id) { $0.state = .waiting }
            }
        }
        pump()
    }

    private func lookAtHold() {
        let now: Hold? = net?.isThere == false ? .connection : net?.isDear == true && isOnlyWiFi ? .wifi : nil
        if now != hold { hold = now }
    }

    // MARK: Storage

    private func find(_ id: UUID) -> Download? { items.first { $0.id == id } }

    private func change(_ id: UUID, _ edit: (inout Download) -> Void) {
        guard let index = items.firstIndex(where: { $0.id == id }) else { return }
        var item = items[index]
        edit(&item)
        guard item != items[index] else { return }
        items[index] = item
        save()
    }

    private func save() { if hasLoaded { folder.save(items) } }

    /// Waits until the list is saved.
    func flush() { folder.flush() }

    private func measure() async {
        let folder = self.folder.url, room = self.room
        let free = await Task.detached(priority: .utility) { room(folder) }.value
        if free != self.free { self.free = free }
    }

    #if DEBUG
    /// For looking at the pages. None of these is on the device.
    func pretend(_ items: [Download]) { self.items = items }
    #endif
}
