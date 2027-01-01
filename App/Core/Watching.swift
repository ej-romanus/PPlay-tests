import Foundation

/// A source while it plays: what the player gets, and the core's ear to it.
@MainActor
final class Watching {
    /// The one that is on screen, for when the app is left.
    private(set) static weak var current: Watching?
    private static var isStarting = false

    let item: PlayerItem
    let source: String
    private let core: Core
    private var log: WatchLog
    private var paused = false
    /// The core lets go of a film at its end, because only then does it move on to the next episode.
    private var isOpen = true
    private var closed = false
    /// The torrent's video that belongs to the source. Add-ons sometimes give the wrong number.
    private var file: Int?
    private var isOtherVideo = false
    private var download: UUID?
    /// Under which name `OpenedFile` keeps what is in it.
    private var key: String?
    private var place: TimeInterval = 0
    /// Where its credits begin, if that is known for certain.
    private var credits: TimeInterval?
    /// Where the core had it, a little earlier.
    let kept: TimeInterval
    /// Where the film is, once it has been there, or was to start by hand. Whatever takes its place goes on from here.
    private(set) var reached: TimeInterval?
    private var isSeen = false
    private var hasAskedAhead = false

    /// Tells the core to play the source, and gives back what to hand to the player. `nil` while another one is starting.
    /// - Parameter place: where exactly it starts, instead of a little before where the core says that the viewer had stopped.
    static func start(_ source: Source, at place: TimeInterval? = nil, with core: Core) async throws -> Watching? {
        let watching = try await start(source.id, at: place, with: core) { try await item(from: .play(source: source.id), core) }
        watching?.key = OpenedFile.key(of: source)
        return watching
    }

    /// The same for a source that was found earlier, and is no longer on screen.
    static func start(_ resolved: Resolved, at place: TimeInterval? = nil, with core: Core) async throws -> Watching? {
        let source = resolved.playback.source
        let watching = try await start(source, at: place, with: core) { try await item(from: .playSaved(source: source, saved: resolved.saved), core) }
        watching?.key = OpenedFile.key(file: resolved.file, size: resolved.size, source: source)
        return watching
    }

    private static func item(from command: CoreCommand, _ core: Core) async throws -> PlayerItem {
        try await core.run(command)
        guard let playback = core.playback, let item = PlayerItem(playback) else {
            core.send(.closePlayer)
            throw Core.Refused(errorDescription: tr("This source has no address that PPlay can play."))
        }
        return item
    }

    /// The same for a film that is on this device. It also plays when the core has nothing to say about it.
    static func start(_ download: Download, at place: TimeInterval? = nil, with core: Core) async throws -> Watching? {
        let origin = download.origin
        let watching = try await start(origin.source, at: place, with: core) {
            guard var item = Downloads.shared.item(for: download) else {
                throw Core.Refused(errorDescription: tr("This download is no longer on this device."))
            }
            if core.phase == .ready, (try? await core.run(.playSaved(source: origin.source, saved: origin.saved))) != nil,
               let playback = core.playback, playback.start > 0 {
                item.start = playback.start
            }
            return item
        }
        watching?.download = download.id
        return watching
    }

    private static func start(_ source: String, at place: TimeInterval?, with core: Core, _ open: () async throws -> PlayerItem) async throws -> Watching? {
        guard !isStarting else { return nil }
        isStarting = true
        defer { isStarting = false }
        let last = current.flatMap { $0.closed ? nil : $0 }
        last?.close()
        var item: PlayerItem
        do { item = try await open() } catch {
            last?.closed = false        // on the Mac it still plays, in the small window
            throw error
        }
        let kept = Resume.earlier(item.start, by: PlaybackSettings.goesBack)
        item.start = place ?? kept
        let watching = Watching(source, item, core, kept: kept)
        watching.reached = place
        current = watching
        return watching
    }

    /// - Parameter kept: where the core has the film. On from there it would take everything for watched.
    private init(_ source: String, _ item: PlayerItem, _ core: Core, kept: TimeInterval) {
        self.source = source
        self.item = item
        self.core = core
        self.kept = kept
        log = WatchLog(start: kept)
        place = item.start
    }

    func report(_ report: PlayerReport) {
        if case .paused(let paused) = report { self.paused = paused }
        if case .credits(let start) = report { credits = start }
        if case .moved(let place, let length) = report { self.place = WatchLog.isInCredits(place, of: length, credits) ? 0 : place }
        follow(report)
        guard !closed, !isOtherVideo else { return }
        if case .moved(let place, let length) = report, length > 0 { reached = place } else if report == .ended { reached = nil }
        if case .learned(let file) = report {
            if let key { OpenedFile.keep(file, for: key) }
            return
        }
        if !isOpen {
            // Played again after the end, or gone back from the credits.
            guard case .moved(let place, let length) = report, !paused || !WatchLog.isInCredits(place, of: length, credits) else { return }
            send([.play(source: source)])
            log = WatchLog(start: 0, paused: paused)
            _ = log.commands(for: .credits(credits))
            isOpen = true
        }
        send(log.commands(for: report))
        if report == .ended { letGo() }
    }

    /// What a film from the device means for the other episodes there.
    private func follow(_ report: PlayerReport) {
        guard let download, !closed else { return }
        if report == .ended { isSeen = true }
        guard case .moved(let place, let length) = report, length > 0 else { return }
        isSeen = WatchLog.isInCredits(place, of: length, credits)
        // Not for one that was only opened by mistake. By then the core knows the episodes too.
        guard !hasAskedAhead, place - item.start > 60 || isSeen else { return }
        guard let title = Downloads.shared.items.first(where: { $0.id == download })?.title, let video = title.video,
              let open = core.title, open.id == title.id, let details = open.details else { return }
        hasAskedAhead = true
        Downloads.shared.watches(download, before: details.episodes(after: video, Downloads.ahead))
    }

    /// The torrent's video that is about to play. Another one than the source's is something else, so it doesn't count.
    func plays(_ video: TorrentFile) {
        if file == nil { file = video.index }
        isOtherVideo = video.index != file
        if isOtherVideo { letGo() }
    }

    /// The app went off screen, and may never come back. Whoever leaves during the credits has seen the film.
    func left() {
        if paused, log.isInCredits { letGo() }
    }

    func close() {
        letGo()
        if !closed, isSeen, let download { Downloads.shared.watched(download) }
        closed = true
    }

    private func letGo() {
        guard isOpen else { return }
        isOpen = false
        if let download {
            // The core only remembers titles that it knows.
            let isKept = core.playback.map { $0.source == source && $0.start > 0 } ?? false
            Downloads.shared.keep(place: isKept ? 0 : place, for: download)
        }
        send(log.close())
    }

    private func send(_ commands: [CoreCommand]) {
        for command in commands { core.send(command) }
    }
}

extension PlayerItem {
    /// `nil` for a source that PPlay can't play.
    init?(_ playback: Playback) {
        let title = playback.title
        switch playback.kind {
        case .link:
            guard let url = playback.url else { return nil }
            self.init(url: url, title: title ?? LinkParser.title(for: url))
        case .torrent:
            guard let torrent = playback.torrent, var magnet = try? Magnet(torrent.hash) else { return nil }
            magnet.title = title
            magnet.trackers = torrent.trackers
            magnet.file = torrent.file
            self.init(url: magnet.url, title: title ?? "", magnet: magnet)
        case .page, .unsupported:
            return nil
        }
        keepsTitle = title != nil
        headers = Dictionary(playback.headers.filter { $0.count == 2 }.map { ($0[0], $0[1]) }, uniquingKeysWith: { $1 })
        // What add-ons find comes in later, so it is always added in the same way.
        subtitles = playback.subtitles.filter { $0.addon == nil }.compactMap(Subtitle.init)
        start = playback.start
    }
}

extension PlayerItem.Subtitle {
    init?(_ subtitle: Playback.Subtitle) {
        guard let url = subtitle.url else { return nil }
        self.init(url: url, title: subtitle.label ?? "", language: subtitle.language, addon: subtitle.addon)
    }
}

/// The subtitles that add-ons found for what plays.
struct FoundSubtitles: Equatable {
    var subtitles: [PlayerItem.Subtitle] = []
    /// Some add-ons haven't answered yet.
    var isSeeking = false
}

extension FoundSubtitles {
    init(_ playback: Playback) {
        subtitles = playback.subtitles.filter { $0.addon != nil }.compactMap(PlayerItem.Subtitle.init)
        isSeeking = playback.seeksSubtitles
    }
}

extension Playback {
    /// "Name, S1 E2: Title", with what is known of it.
    var title: String? {
        guard let name else { return nil }
        let number = season.flatMap { season in episode.map { "S\(season) E\($0)" } }
        // It is on the lock screen too.
        let parts = [number, PlaybackSettings.hidesSpoilers && number != nil ? nil : episodeName].compactMap { $0 }.joined(separator: ": ")
        return parts.isEmpty ? name : "\(name), \(parts)"
    }
}
