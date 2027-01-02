import Foundation
import Observation

/// Collects matched 128x64 SDR (BT.709) and HDR10 (Display P3 PQ) frame pairs from two local files, web links,
/// or PPlay sources without saving the full films to disk. Output .npz files match PPlay's frames.py format.
@MainActor @Observable
final class HDRFrameCollector {
    struct Saved: Identifiable, Equatable, Sendable {
        var id: String
        var url: URL
        var film: String
        var pairs: Int
        var meanLike: Float
        var drawn: Bool
        var bytes: Int64
        var modified: Date
    }

    enum PickMode: Equatable { case off, hdr, anime }

    struct QueuedTitle: Identifiable, Equatable {
        var id = UUID()
        var title: TitleRef
        var video: String?
        var name: String
        var year: String?
        var drawn: Bool?
        /// The id of the episode or film whose single pictures are wanted. `nil` for HDR pairs.
        var pictures: String?
        /// When > 0, resolves this whole title into up to this many spread-out episodes (or the film itself) when it starts.
        var episodesWanted = 0
    }

    enum Stage: Equatable, Sendable {
        case findingSources, resolving, opening, measuring, indexing, indexingOrdinary, indexingHDR, matching, saving

        init(_ raw: PPHDRFrameStage) {
            switch raw {
            case .opening: self = .opening
            case .measuring: self = .measuring
            case .indexing: self = .indexing
            case .indexingOrdinary: self = .indexingOrdinary
            case .indexingHDR: self = .indexingHDR
            case .matching: self = .matching
            case .saving: self = .saving
            @unknown default: self = .opening
            }
        }

        var words: String {
            switch self {
            case .findingSources: "Finding SDR and HDR10 sources"
            case .resolving: "Opening the sources"
            case .opening: "Reading the two copies"
            case .measuring: "Checking black bars"
            case .indexing: "Scanning both copies"
            case .indexingOrdinary: "Looking at the ordinary copy"
            case .indexingHDR: "Looking at the HDR copy"
            case .matching: "Lining up scenes"
            case .saving: "Saving"
            }
        }

        var hasDeterminateProgress: Bool {
            switch self {
            case .findingSources, .resolving, .opening: false
            case .measuring, .indexing, .indexingOrdinary, .indexingHDR, .matching, .saving: true
            }
        }
    }

    struct Job: Equatable {
        var id = UUID()
        var titleID: String?
        var name: String
        var drawn: Bool
        var sources: String?
        var stage = Stage.resolving
        var progress = 0.0
        var pairs = 0
        var startedAt = Date()
        var stageStartedAt = Date()
        var etaSeconds: TimeInterval?
        var isPictures = false

        private var words: String {
            guard isPictures else { return stage.words }
            return switch stage {
            case .findingSources: "Finding an ordinary 1080p source"
            case .resolving: "Opening the source"
            case .opening: "Reading the film"
            default: "Saving pictures"
            }
        }

        var summary: String {
            let eta: String = etaSeconds.map { " · ~\(Self.formatDuration($0)) left" } ?? ""
            switch stage {
            case .matching:
                let pct = Int((progress * 100).rounded())
                let count = pairs > 0 ? " · \(pairs) pairs" : ""
                return "\(words): \(pct)%\(count)\(eta)"
            case .measuring, .indexing, .indexingOrdinary, .indexingHDR:
                return "\(words): \(Int((progress * 100).rounded()))%\(eta)"
            default:
                return words
            }
        }

        static func formatDuration(_ seconds: TimeInterval) -> String {
            let total = max(1, Int(seconds.rounded()))
            let m = total / 60, s = total % 60
            return m > 0 ? "\(m)m \(s)s" : "\(s)s"
        }
    }

    struct Outcome: Equatable {
        var title: String
        var text: String
        var isError: Bool
    }

    static let shared = HDRFrameCollector()
    static let showsTopBarButtonKey = "hdrFrames.showsTopBarButton"

    let folder: URL
    /// Where the single pictures go, one file for each episode or film.
    let picturesFolder = (Device.isTesting ? URL.temporaryDirectory : .documentsDirectory)
        .appending(path: "PPlay anime pictures", directoryHint: .isDirectory)
    /// The names of those files.
    private(set) var savedPictures: Set<String> = []
    /// Total bytes on disk of saved anime picture files.
    private(set) var savedPicturesBytes: Int64 = 0
    /// True briefly while gathering anime titles from library and catalogues.
    private(set) var isGatheringAnime = false
    /// Where the first versions on the Mac put them.
    @ObservationIgnored private var earlier: URL?
    /// An unfinished file from before this is one that nobody writes any more.
    @ObservationIgnored private let openedAt = Date()
    private(set) var saved: [Saved] = []
    /// Stored separately from `job` so buttons and posters do not re-render on 10 Hz progress ticks.
    private(set) var isBusy = false
    /// True only during the brief window while fetching/resolving a title's sources in `Core`.
    private(set) var isResolvingTitle = false
    /// Active title ID (if collecting from a PPlay title) — separated from `job` to avoid 10 Hz redraws.
    private(set) var activeTitleID: String?
    /// The episode or film whose single pictures are being saved.
    private(set) var activePictures: String?
    /// The parent title ID of the active single-picture capture (for poster badges on series).
    private(set) var activePicturesTitleID: String?
    /// Movies waiting in line to be collected sequentially.
    private(set) var queue: [QueuedTitle] = []
    /// Click-to-collect poster mode for either HDR pairs or anime pictures.
    var pickMode = PickMode.off {
        didSet { if pickMode != .off, oldValue == .off { refresh() } }       // the posters say which films are there already
    }
    /// When enabled, clicking a movie poster anywhere in PPlay queues it for HDR frame collection directly.
    var isPickMode: Bool {
        get { pickMode == .hdr }
        set { pickMode = newValue ? .hdr : .off }
    }
    /// When enabled, clicking any anime/cartoon poster anywhere in PPlay queues it for anime picture collection.
    var isAnimePickMode: Bool {
        get { pickMode == .anime }
        set { pickMode = newValue ? .anime : .off }
    }
    /// This tool is for whoever trains the HDR look, and would only be in everybody else's way. Without this it is nowhere but on its own page.
    /// Whoever has used it before keeps it.
    var isWanted = false {
        didSet {
            if !Device.isTesting { UserDefaults.standard.set(isWanted, forKey: Self.isWantedKey) }
            if !isWanted { pickMode = .off }
        }
    }
    /// Settings leads to its page.
    var isShown: Bool { isWanted || UserDefaults.standard.bool(forKey: Self.doorKey) }
    private(set) var job: Job?
    private(set) var outcome: Outcome?

    @ObservationIgnored private var task: Task<Void, Never>?
    @ObservationIgnored private var runner: PPHDRFrames?
    @ObservationIgnored private var torrentSessions: [UUID] = []
    @ObservationIgnored private weak var queueCore: Core?

    /// Shows the way to its page in Settings where it isn't wanted with the films, or not any more.
    static let doorKey = "FramesDoor"
    private static let isUsedKey = "usesHDRFrames"
    private static let isWantedKey = "ShowsHDRFrames"
    private static let sourceTimeout = Duration.seconds(45)
    private static let detailsTimeout = Duration.seconds(15)
    private static let detailsPatience = Duration.seconds(1.5)

    var totalPairs: Int { saved.reduce(0) { $0 + $1.pairs } }
    var totalBytes: Int64 { saved.reduce(0) { $0 + $1.bytes } }

    /// Whether a title is currently being collected.
    func isCollecting(_ titleID: String) -> Bool { activeTitleID == titleID }

    /// Whether a title is waiting in the queue.
    func isQueued(_ titleID: String) -> Bool { queue.contains { $0.pictures == nil && $0.title.id == titleID } }

    func isPicturesQueued(_ id: String) -> Bool { queue.contains { $0.pictures == id } }

    /// Whether any anime picture capture for this title (movie or series) is running right now.
    func isCollectingPictures(titleID: String) -> Bool { activePicturesTitleID == titleID || activePictures == titleID }

    /// Whether this title (or any of its episodes) is waiting in the anime pictures queue.
    func isPicturesTitleQueued(_ titleID: String) -> Bool { queue.contains { $0.pictures != nil && $0.title.id == titleID } }

    /// Its id ends the file's name, so that it is found again whatever else its name was then.
    func hasPictures(_ id: String) -> Bool {
        Self.hasPictures(id, in: savedPictures)
    }

    nonisolated static func hasPictures(_ id: String, in saved: Set<String>) -> Bool {
        let ending = PPHDRFrames.picturesFileName(id)
        return saved.contains { $0 == ending || $0.hasSuffix("-" + ending) }
    }

    /// How many saved anime picture files belong to this title (the film itself, or episodes of the series).
    func savedPicturesCount(forTitleID titleID: String) -> Int {
        Self.savedPicturesCount(forTitleID: titleID, in: savedPictures)
    }

    nonisolated static func savedPicturesCount(forTitleID titleID: String, in saved: Set<String>) -> Int {
        let slug = PPHDRFrames.picturesFileName(titleID)
        guard !slug.isEmpty, slug != "film" else { return 0 }
        let suffix = "-" + slug
        let mid = "-" + slug + "-"
        let start = slug + "-"
        return saved.reduce(0) { total, name in
            let matches = name == slug || name.hasSuffix(suffix) || name.contains(mid) || name.hasPrefix(start)
            return total + (matches ? 1 : 0)
        }
    }

    func hasTitlePictures(_ titleID: String) -> Bool {
        savedPicturesCount(forTitleID: titleID) > 0
    }

    /// "Dust Choir S1 E2"
    nonisolated static func picturesName(_ series: String, _ episode: Episode) -> String {
        guard let season = episode.season, let number = episode.episode else { return "\(series) \(episode.title)" }
        return "\(series) S\(season) E\(number)"
    }

    /// Returns a saved `.npz` entry matching the given film name (and optional release year).
    func savedItem(for name: String, year: String? = nil) -> Saved? {
        Self.matchSaved(saved, name: name, year: year)
    }

    nonisolated static func matchSaved(_ items: [Saved], name: String, year: String? = nil) -> Saved? {
        let base = PPHDRFrames.sanitizeName(name)
        guard !base.isEmpty, base != "film" else { return nil }
        if let year, !year.isEmpty {
            let withYear = PPHDRFrames.sanitizeName("\(name) \(year)")
            if let exact = items.first(where: { $0.film == withYear }) { return exact }
        }
        if let exact = items.first(where: { $0.film == base }) { return exact }
        let prefix = base + "-"
        return items.first { item in
            guard item.film.hasPrefix(prefix) else { return false }
            let suffix = item.film.dropFirst(prefix.count)
            guard suffix.count == 4, let yr = Int(suffix), (1900...2099).contains(yr) else { return false }
            if let year, !year.isEmpty { return abs(yr - (Int(year) ?? yr)) <= 1 }
            return true
        }
    }

    init(folder: URL? = nil) {
        if let folder {
            self.folder = folder
        } else {
            #if os(macOS)
            if Device.isTesting {
                self.folder = URL.appSupport.appending(path: "HDR Frames", directoryHint: .isDirectory)
            } else {
                // Where the training looks for them, beside what frames.py makes.
                self.folder = URL.documentsDirectory.appending(path: "PPlay HDR frames/Frames", directoryHint: .isDirectory)
                earlier = URL.appSupport.appending(path: "HDR Frames", directoryHint: .isDirectory)
            }
            #else
            self.folder = URL.documentsDirectory.appending(path: "HDR Frames", directoryHint: .isDirectory)
            #endif
        }
        // On a Mac looking there makes macOS ask for the Documents folder, so only for someone who has used the frames before.
        guard folder == nil, !Device.isTesting else { return }
        #if os(macOS)
        let hasUsed = UserDefaults.standard.bool(forKey: Self.isUsedKey)
        #else
        let hasUsed = UserDefaults.standard.bool(forKey: Self.isUsedKey) || FileManager.default.fileExists(atPath: self.folder.path)
        #endif
        // Said once and for all, because a look at its page also counts as having used it.
        isWanted = UserDefaults.standard.object(forKey: Self.isWantedKey) as? Bool ?? hasUsed
        UserDefaults.standard.set(isWanted, forKey: Self.isWantedKey)
        if hasUsed { refresh() }
    }

    /// Scans the output folder for .npz files (created here or by frames.py).
    func refresh() {
        if !Device.isTesting { UserDefaults.standard.set(true, forKey: Self.isUsedKey) }
        let dir = folder, earlier = earlier, pictures = picturesFolder, openedAt = openedAt
        Task.detached(priority: .utility) {
            if let earlier { Self.move(from: earlier, to: dir) }
            let items = Self.scan(dir)
            let files = (try? FileManager.default.contentsOfDirectory(at: pictures, includingPropertiesForKeys: [.contentModificationDateKey, .fileSizeKey])) ?? []
            // What is left when PPlay was ended while it saved. The one being written now is newer.
            for file in files where file.lastPathComponent.hasSuffix(".npz.tmp") {
                guard let date = try? file.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate, date < openedAt else { continue }
                try? FileManager.default.removeItem(at: file)
            }
            let npzFiles = files.filter { $0.pathExtension == "npz" }
            let names = Set(npzFiles.map { $0.deletingPathExtension().lastPathComponent })
            let bytes = npzFiles.reduce(Int64(0)) { sum, url in
                sum + Int64((try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0)
            }
            await MainActor.run {
                self.saved = items
                self.savedPictures = names
                self.savedPicturesBytes = bytes
            }
        }
    }

    func dismissOutcome() { outcome = nil }

    /// Extracts matched pairs from two local files or direct HTTP/HTTPS web links.
    func collect(ordinary: URL, hdr: URL, ordinaryHeaders: [String: String] = [:], hdrHeaders: [String: String] = [:],
                 name: String, drawn: Bool) {
        guard !isBusy else { return }
        let label = Self.displayName(name, fallback: ordinary)
        cancellingAll = false
        outcome = nil
        isBusy = true
        job = Job(name: label, drawn: drawn, stage: .opening)
        Device.stayAwake(true, for: .frames)
        task = Task {
            await self.runResolved(
                ordinary: ResolvedSource(url: ordinary, headers: ordinaryHeaders, trustsServer: false, securityScoped: ordinary.isFileURL),
                hdr: ResolvedSource(url: hdr, headers: hdrHeaders, trustsServer: false, securityScoped: hdr.isFileURL),
                name: label,
                drawn: drawn
            )
        }
    }

    /// Extracts matched pairs directly from two manually chosen PPlay sources (no fallback switching).
    func collect(ordinary: SourceChoice, hdr: SourceChoice, name: String, drawn: Bool, titleID: String? = nil, with core: Core) {
        guard !isBusy else { return }
        let label = Self.displayName(name, fallback: nil)
        queueCore = core
        cancellingAll = false
        outcome = nil
        isBusy = true
        isResolvingTitle = true
        activeTitleID = titleID
        job = Job(titleID: titleID, name: label, drawn: drawn, sources: Self.sourceSummary(ordinary: ordinary, hdr: hdr))
        Device.stayAwake(true, for: .frames)
        task = Task {
            await self.resolveAndRunSingle(ordinary: ordinary, hdr: hdr, name: label, drawn: drawn, with: core)
        }
    }

    /// Extracts matched pairs automatically from an already-loaded `SourceList`, retrying alternate files if a source fails.
    func collect(from listed: SourceList, title: TitleRef, video: String?, name: String, drawn: Bool, with core: Core) {
        guard !isBusy else { return }
        let label = Self.displayName(name, fallback: nil)
        queueCore = core
        cancellingAll = false
        outcome = nil
        isBusy = true
        isResolvingTitle = true
        activeTitleID = title.id
        job = Job(titleID: title.id, name: label, drawn: drawn, stage: .resolving)
        Device.stayAwake(true, for: .frames)
        task = Task {
            await self.runWithFallback(listed: listed, title: title, video: video, name: label, drawn: drawn, with: core)
        }
    }

    /// Automatically finds the best SDR + HDR10 source pair for a title and collects its frames.
    /// If another collection is already running, appends the title to the queue to run next.
    func collect(title: TitleRef, video: String? = nil, name: String? = nil, year: String? = nil, drawn: Bool? = nil, with core: Core) {
        guard !isCollecting(title.id), !isQueued(title.id) else { return }
        let item = QueuedTitle(
            title: title,
            video: video ?? title.video,
            name: Self.displayName(name ?? title.name, fallback: nil),
            year: year,
            drawn: drawn
        )
        queueCore = core
        queue.append(item)
        if !isBusy {
            cancellingAll = false
            outcome = nil
            startNextQueued(with: core)
        }
    }

    /// Saves single pictures of an episode or a film, from an ordinary 1080p source. It waits in the same queue.
    /// - Parameter id: the episode's, or the film's own.
    func collectPictures(title: TitleRef, id: String, name: String, with core: Core) {
        guard activePictures != id, !isPicturesQueued(id) else { return }
        queueCore = core
        queue.append(QueuedTitle(title: title, video: title.video, name: Self.displayName(name, fallback: nil), drawn: true, pictures: id))
        if !isBusy {
            cancellingAll = false
            outcome = nil
            startNextQueued(with: core)
        }
    }

    /// Queues a whole title (film or series) for anime pictures. For a series, up to `episodes` evenly spread episodes are sampled once opened.
    func collectAnimePictures(title: TitleRef, episodes: Int = 3, with core: Core) {
        guard !isCollectingPictures(titleID: title.id), !isPicturesTitleQueued(title.id) else { return }
        queueCore = core
        let wanted = max(1, episodes)
        queue.append(QueuedTitle(title: title, video: nil, name: Self.displayName(title.name, fallback: nil),
                                 drawn: true, pictures: title.id, episodesWanted: wanted))
        if !isBusy {
            cancellingAll = false
            outcome = nil
            startNextQueued(with: core)
        }
    }

    func removeQueued(pictures id: String) {
        queue.removeAll { $0.pictures == id }
    }

    func removeQueuedPictures(titleID: String) {
        queue.removeAll { $0.pictures != nil && $0.title.id == titleID }
    }

    /// Toggles a movie in the queue (for click-to-collect pick mode). Never aborts an active collection on accidental double-click.
    func toggleQueued(title: TitleRef, video: String? = nil, name: String? = nil, year: String? = nil, drawn: Bool? = nil, with core: Core) {
        if isQueued(title.id) {
            removeQueued(titleID: title.id)
        } else if !isCollecting(title.id) {
            collect(title: title, video: video, name: name, year: year, drawn: drawn, with: core)
        }
    }

    /// Toggles any anime/cartoon title in the anime pictures queue (for Anime pick mode).
    func toggleAnimePicturesQueued(title: TitleRef, episodes: Int = 3, with core: Core) {
        if isPicturesTitleQueued(title.id) {
            removeQueuedPictures(titleID: title.id)
        } else if !isCollectingPictures(titleID: title.id) {
            collectAnimePictures(title: title, episodes: episodes, with: core)
        }
    }

    /// Automatically gathers anime and cartoon titles from the viewer's library, Home catalogues and Discover,
    /// skipping titles that already have saved pictures, and queues up to `limit` titles.
    func collectAnimeBatch(limit: Int = 25, episodesPerSeries: Int = 3, with core: Core) {
        guard !isGatheringAnime else { return }
        isGatheringAnime = true
        queueCore = core
        Task {
            defer { self.isGatheringAnime = false }
            // Wake any anime/animation rows on Home that haven't been scrolled into view yet.
            let waitingAnime = core.board.enumerated().compactMap { index, row -> Int? in
                row.state == .waiting && Self.isAnimeRowName(row.name, type: row.type) ? index : nil
            }
            for index in waitingAnime { core.send(.showRows(from: index, to: index)) }
            if !waitingAnime.isEmpty {
                let start = ContinuousClock.now
                while start.duration(to: .now) < .seconds(3) {
                    let stillLoading = waitingAnime.contains { index in
                        index < core.board.count && (core.board[index].state == .waiting || core.board[index].state == .loading)
                    }
                    if !stillLoading { break }
                    try? await Task.sleep(for: .milliseconds(150))
                }
            }

            let aboutGenres = Dictionary(core.about.map { ($0.id, $0.genres) }, uniquingKeysWith: { first, _ in first })
            let known = (await core.known()) ?? core.library.items
            var knownAnimeIDs: Set<String> = []
            for item in known {
                if Self.isAnimeCandidate(id: item.id, type: item.type, genres: aboutGenres[item.id] ?? []) {
                    knownAnimeIDs.insert(item.id)
                } else if let entries = await AnimeIndex.shared.entries(for: item.id, genres: []), !entries.isEmpty {
                    knownAnimeIDs.insert(item.id)
                }
            }

            var raw: [AnimeCandidate] = []
            for item in known where knownAnimeIDs.contains(item.id) {
                raw.append(AnimeCandidate(title: TitleRef(item), genres: aboutGenres[item.id] ?? [], rowName: nil, knownAnime: true))
            }
            if let discover = core.discover {
                let selectedCatalog = discover.catalogues.first(where: \.selected)?.name
                let selectedType = discover.types.first(where: \.selected)?.name ?? ""
                let selectedGenre = discover.filters.flatMap(\.options).first { $0.selected && Self.isAnimeRowName($0.name, type: "") }?.name
                let rowHint = [selectedCatalog, selectedType, selectedGenre].compactMap { $0 }.joined(separator: " ")
                for poster in discover.items {
                    raw.append(AnimeCandidate(title: TitleRef(poster), genres: poster.genres, rowName: rowHint, knownAnime: false))
                }
            }
            for row in core.board {
                let hint = "\(row.name) \(row.type)"
                for poster in row.items {
                    raw.append(AnimeCandidate(title: TitleRef(poster), genres: poster.genres, rowName: hint, knownAnime: false))
                }
            }

            var busyIDs = Set(queue.compactMap { $0.pictures != nil ? $0.title.id : nil })
            if let active = activePicturesTitleID { busyIDs.insert(active) }
            if let active = activePictures { busyIDs.insert(active) }

            let picked = Self.animeBatchCandidates(
                from: raw,
                saved: savedPictures,
                busyTitleIDs: busyIDs,
                limit: limit,
                episodesPerSeries: episodesPerSeries
            )
            guard !picked.isEmpty else {
                outcome = Outcome(
                    title: "No new anime titles found",
                    text: "Open an anime catalogue in Discover or add anime to your library, then try again.",
                    isError: true
                )
                return
            }
            for title in picked {
                collectAnimePictures(title: title, episodes: episodesPerSeries, with: core)
            }
        }
    }

    struct AnimeCandidate {
        var title: TitleRef
        var genres: [String]
        var rowName: String?
        var knownAnime = false
    }

    nonisolated static func isAnimeRowName(_ name: String, type: String) -> Bool {
        let lower = "\(name) \(type)".lowercased()
        return lower.contains("anime") || lower.contains("animation") || lower.contains("cartoon")
    }

    nonisolated static func isAnimeCandidate(id: String, type: String, genres: [String], rowName: String? = nil) -> Bool {
        if AnimeNumber(id)?.site.isForAnime == true { return true }
        if type.lowercased() == "anime" { return true }
        if AnimeIndex.isDrawn(genres) { return true }
        if let rowName, isAnimeRowName(rowName, type: type) { return true }
        return false
    }

    /// Deduplicates candidates, filters to anime/drawn titles, and skips titles that already have enough saved pictures.
    nonisolated static func animeBatchCandidates(from candidates: [AnimeCandidate], saved: Set<String>,
                                                 busyTitleIDs: Set<String>, limit: Int, episodesPerSeries: Int) -> [TitleRef] {
        guard limit > 0 else { return [] }
        let wantedPerSeries = max(1, episodesPerSeries)
        var seen: Set<String> = []
        var picked: [TitleRef] = []
        for candidate in candidates {
            let title = candidate.title
            guard !title.id.isEmpty, seen.insert(title.id).inserted else { continue }
            guard !busyTitleIDs.contains(title.id) else { continue }
            guard candidate.knownAnime || isAnimeCandidate(id: title.id, type: title.type, genres: candidate.genres, rowName: candidate.rowName) else { continue }
            let needed = title.type == "movie" ? 1 : wantedPerSeries
            if savedPicturesCount(forTitleID: title.id, in: saved) >= needed { continue }
            picked.append(title)
            if picked.count >= limit { break }
        }
        return picked
    }

    /// Picks up to `count` non-upcoming episodes spread evenly across the series, preferring regular seasons over specials
    /// and skipping episodes already saved or queued.
    nonisolated static func sampleEpisodes(from videos: [Episode], count: Int,
                                           skipping saved: Set<String>, queued: Set<String> = []) -> [Episode] {
        guard count > 0 else { return [] }
        let aired = videos.filter { !$0.upcoming && !$0.id.isEmpty }
        let regular = aired.filter { ($0.season ?? 1) > 0 }
        let pool = (regular.isEmpty ? aired : regular).filter { !hasPictures($0.id, in: saved) && !queued.contains($0.id) }
        guard !pool.isEmpty else { return [] }
        if pool.count <= count { return pool }
        if count == 1 { return [pool[0]] }
        var chosen: [Episode] = []
        var usedIndices: Set<Int> = []
        for step in 0..<count {
            let idx = (step * (pool.count - 1)) / (count - 1)
            if usedIndices.insert(idx).inserted { chosen.append(pool[idx]) }
        }
        return chosen
    }

    func removeFromQueue(_ id: UUID) {
        queue.removeAll { $0.id == id }
    }

    func removeQueued(titleID: String) {
        queue.removeAll { $0.pictures == nil && $0.title.id == titleID }
    }

    func clearQueue() {
        queue.removeAll()
    }

    /// Cancels only the current film and advances to the next queued film, if any.
    func skipCurrent() {
        cancellingAll = false
        runner?.cancel()
        task?.cancel()
    }

    /// Stops the current film and clears any waiting queue.
    func cancel() {
        cancellingAll = true
        queue.removeAll()
        runner?.cancel()
        task?.cancel()
    }

    func remove(_ item: Saved) {
        try? FileManager.default.removeItem(at: item.url)
        saved.removeAll { $0.id == item.id }
    }

    func removeAll() {
        for item in saved { try? FileManager.default.removeItem(at: item.url) }
        saved = []
    }

    // MARK: Internals

    @ObservationIgnored private var cancellingAll = false

    private struct ResolvedSource: Sendable {
        var url: URL
        var headers: [String: String]
        var trustsServer: Bool
        var securityScoped: Bool
    }

    private func startNextQueued(with core: Core) {
        guard !queue.isEmpty else {
            isBusy = false
            Device.stayAwake(false, for: .frames)
            return
        }
        let next = queue.removeFirst()
        let initialName = Self.labelWithYear(next.name, year: next.year)
        isBusy = true
        isResolvingTitle = true
        activeTitleID = next.pictures == nil ? next.title.id : nil
        activePictures = next.pictures
        activePicturesTitleID = next.pictures != nil ? next.title.id : nil
        job = Job(titleID: next.title.id, name: initialName, drawn: next.drawn ?? false, stage: .findingSources, isPictures: next.pictures != nil)
        Device.stayAwake(true, for: .frames)
        task = Task {
            await self.runQueued(next, with: core)
        }
    }

    private static let maxSourceAttempts = 8

    private func runQueued(_ item: QueuedTitle, with core: Core) async {
        if item.episodesWanted > 0 { return await runPicturesTitle(item, with: core) }
        if let id = item.pictures { return await runPictures(item, id: id, with: core) }
        do {
            let found = try await findSources(for: item, with: core)
            try Task.checkCancellation()
            await runWithFallback(listed: found.listed, title: item.title, video: item.video,
                                  name: found.name, drawn: found.drawn, with: core)
        } catch is CancellationError {
            await finish(outcome: nil)
        } catch {
            await finish(outcome: Outcome(title: "Skipped \(item.name)", text: error.localizedDescription, isError: true))
        }
    }

    /// Opens a queued anime title to discover its episodes (if a series) or collect the film itself.
    private func runPicturesTitle(_ item: QueuedTitle, with core: Core) async {
        let title = item.title
        let start = ContinuousClock.now
        if !core.isAt(title) || core.title?.details == nil {
            core.send(.openTitle(type: title.type, id: title.id, video: nil))
            await core.save(within: .zero)
        }
        var details: Title.Details?
        while !Task.isCancelled {
            if core.isAt(title), let current = core.title {
                if let ready = current.details {
                    details = ready
                    break
                }
                if current.state == .failed || current.state == .empty { break }
            }
            if start.duration(to: .now) > Self.detailsTimeout { break }
            try? await Task.sleep(for: .milliseconds(200))
        }
        if Task.isCancelled { return await finish(outcome: nil) }
        guard let details else {
            return await finish(outcome: Outcome(title: "Skipped \(item.name)", text: "Couldn’t load details for this title.", isError: true))
        }

        let display = details.name.isEmpty ? item.name : details.name
        let isFilm = details.videos.isEmpty || (title.type == "movie" && details.videos.count <= 1)
        if isFilm {
            if hasPictures(title.id) { return await finish(outcome: nil) }
            let video = details.defaultVideo ?? details.videos.first?.id
            var filmTitle = title
            filmTitle.video = video
            let filmItem = QueuedTitle(title: filmTitle, video: video, name: display, drawn: true, pictures: title.id)
            return await runPictures(filmItem, id: title.id, with: core)
        }

        let alreadySaved = savedPicturesCount(forTitleID: title.id)
        let remaining = max(0, item.episodesWanted - alreadySaved)
        let queuedIDs = Set(queue.compactMap(\.pictures))
        let sampled = Self.sampleEpisodes(from: details.videos, count: remaining, skipping: savedPictures, queued: queuedIDs)
        guard !sampled.isEmpty else { return await finish(outcome: nil) }

        let episodeItems = sampled.map { episode in
            var epTitle = title
            epTitle.video = episode.id
            return QueuedTitle(title: epTitle, video: episode.id, name: Self.picturesName(display, episode), drawn: true, pictures: episode.id)
        }
        queue.insert(contentsOf: episodeItems, at: 0)
        await finish(outcome: nil)
    }

    private func findSources(for item: QueuedTitle, excludingIDs: Set<String> = [], excludingFiles: Set<String> = [],
                             excludingPairs: Set<String> = [], with core: Core) async throws -> (listed: SourceList, name: String, drawn: Bool) {
        let title = item.title
        let start = ContinuousClock.now
        if !core.isAt(title) || core.sources(of: title, video: item.video) == nil {
            core.send(.openTitle(type: title.type, id: title.id, video: item.video))
            await core.save(within: .zero)
        }
        let taste = SourceTaste.saved(for: title, video: item.video)
        var read: Sources?
        var listed = SourceList()
        var lost = 0
        var resolvedName = item.name
        var resolvedYear = item.year
        var resolvedDrawn = item.drawn

        while !Task.isCancelled {
            let elapsed = start.duration(to: .now)
            let isLate = elapsed > Self.sourceTimeout

            // Pictures keep the name with the episode's number in it.
            if item.pictures == nil, core.isAt(title), let details = core.title?.details {
                if !details.name.isEmpty { resolvedName = details.name }
                if resolvedYear == nil { resolvedYear = details.release.flatMap(HomeWords.year) }
                if resolvedDrawn == nil { resolvedDrawn = AnimeIndex.isDrawn(details.genres) }
                let updatedLabel = Self.labelWithYear(resolvedName, year: resolvedYear)
                if var current = job, current.name != updatedLabel {
                    current.name = updatedLabel
                    current.drawn = resolvedDrawn ?? current.drawn
                    job = current
                }
            }

            if let sources = core.sources(of: title, video: item.video) {
                lost = 0
                if sources != read {
                    read = sources
                    listed = await SourceChooser.listedAway(sources, taste: taste)
                    try Task.checkCancellation()
                }
                let finalLabel = Self.labelWithYear(resolvedName, year: resolvedYear)
                let finalDrawn = resolvedDrawn ?? false
                let answered = SourceChooser.hasAnswered(sources)
                let detailsReady = resolvedDrawn != nil || elapsed > Self.detailsPatience

                // `nil` while nothing fits.
                let isIdeal: Bool? = if item.pictures != nil {
                    listed.pictureCopy(excludingIDs: excludingIDs, excludingFiles: excludingFiles).map { copy in
                        !copy.facts.isTorrent && (copy.facts.making == .remux || copy.facts.making == .encode)
                    }
                } else {
                    listed.framePair(excludingIDs: excludingIDs, excludingFiles: excludingFiles, excludingPairs: excludingPairs).map { pair in
                        !pair.ordinary.facts.isTorrent && !pair.hdr.facts.isTorrent
                            && pair.ordinary.facts.frameRange == .ordinary
                            && pair.hdr.facts.frameRange == .hdr10
                    }
                }
                if let ideal = isIdeal {
                    if (ideal && detailsReady) || answered || elapsed > Showing.patience || isLate {
                        return (listed, finalLabel, finalDrawn)
                    }
                } else if answered || isLate {
                    let message = core.isOffline
                        ? "Connect to the internet, then try again."
                        : item.pictures != nil ? "No ordinary 1080p source was found."
                        : "No matching SDR and HDR10 sources were found. Open this movie’s Sources to pick manually."
                    throw Core.Refused(errorDescription: message)
                }
            } else {
                lost += 1
                if lost > 50 {
                    throw Core.Refused(errorDescription: "PPlay was still looking for sources when something else opened.")
                }
            }
            try await Task.sleep(for: .milliseconds(200))
        }
        throw CancellationError()
    }

    /// Tries candidate SDR + HDR10 pairs from `listed`, automatically blacklisting any file that fails to resolve,
    /// fetch, decode, or match format/aspect ratio and moving to the next best pair.
    private func runWithFallback(listed initialListed: SourceList, title: TitleRef, video: String?,
                                 name: String, drawn: Bool, with core: Core) async {
        var currentListed = initialListed
        var failedIDs: Set<String> = []
        var failedFiles: Set<String> = []
        var failedPairs: Set<String> = []
        var resolvedCache: [String: PlayerItem] = [:]
        var lastError = "No working SDR and HDR10 sources were found."

        func blacklist(_ choice: SourceChoice) {
            failedIDs.insert(choice.id)
            failedFiles.insert(OpenedFile.key(of: choice.source))
            resolvedCache.removeValue(forKey: choice.id)
        }

        func sourcePresent(_ choice: SourceChoice, in sources: Sources?) -> Bool {
            sources?.groups.contains { $0.items.contains { $0.id == choice.id } } == true
        }

        let started = job?.startedAt ?? Date()

        for attempt in 1...Self.maxSourceAttempts {
            if Task.isCancelled {
                await finish(outcome: nil)
                return
            }

            // Pick up any additional sources that arrived from slower add-ons while a previous attempt ran.
            if let latest = core.sources(of: title, video: video) {
                let refreshed = await SourceChooser.listedAway(latest, taste: .saved(for: title, video: video))
                if !refreshed.all.isEmpty { currentListed = refreshed }
            }

            guard var pair = currentListed.framePair(excludingIDs: failedIDs, excludingFiles: failedFiles, excludingPairs: failedPairs) else {
                break
            }

            let tryTag = attempt > 1 ? "Try \(attempt) · " : ""
            if var current = job {
                current.name = name
                current.drawn = drawn
                current.sources = tryTag + Self.sourceSummary(ordinary: pair.ordinary, hdr: pair.hdr)
                current.stage = .resolving
                current.progress = 0
                current.pairs = 0
                current.stageStartedAt = Date()
                current.etaSeconds = nil
                job = current
            }

            // Step 1: Resolve both sources via Core (re-opening the title if the user navigated elsewhere in the meantime).
            let needOrdResolve = resolvedCache[pair.ordinary.id] == nil
            let needHDRResolve = resolvedCache[pair.hdr.id] == nil
            if needOrdResolve || needHDRResolve {
                isResolvingTitle = true
                let live = core.sources(of: title, video: video)
                let missingInCore = (needOrdResolve && !sourcePresent(pair.ordinary, in: live))
                    || (needHDRResolve && !sourcePresent(pair.hdr, in: live))
                if missingInCore {
                    let tempItem = QueuedTitle(title: title, video: video, name: name, year: nil, drawn: drawn)
                    do {
                        let reloaded = try await findSources(for: tempItem, excludingIDs: failedIDs,
                                                             excludingFiles: failedFiles, excludingPairs: failedPairs, with: core)
                        currentListed = reloaded.listed
                        guard let freshPair = currentListed.framePair(excludingIDs: failedIDs, excludingFiles: failedFiles, excludingPairs: failedPairs) else {
                            isResolvingTitle = false
                            break
                        }
                        pair = freshPair
                        if var current = job {
                            current.sources = tryTag + Self.sourceSummary(ordinary: pair.ordinary, hdr: pair.hdr)
                            job = current
                        }
                    } catch is CancellationError {
                        await finish(outcome: nil)
                        return
                    } catch {
                        isResolvingTitle = false
                        lastError = error.localizedDescription
                        break
                    }
                }
            }

            let itemA: PlayerItem
            if let cached = resolvedCache[pair.ordinary.id] {
                itemA = cached
            } else {
                do {
                    itemA = try await resolveItem(pair.ordinary, with: core)
                    resolvedCache[pair.ordinary.id] = itemA
                } catch is CancellationError {
                    await finish(outcome: nil)
                    return
                } catch {
                    isResolvingTitle = false
                    blacklist(pair.ordinary)
                    lastError = error.localizedDescription
                    continue
                }
            }

            let itemB: PlayerItem
            if let cached = resolvedCache[pair.hdr.id] {
                itemB = cached
            } else {
                do {
                    itemB = try await resolveItem(pair.hdr, with: core)
                    resolvedCache[pair.hdr.id] = itemB
                } catch is CancellationError {
                    await finish(outcome: nil)
                    return
                } catch {
                    isResolvingTitle = false
                    blacklist(pair.hdr)
                    lastError = error.localizedDescription
                    continue
                }
            }
            isResolvingTitle = false

            if Task.isCancelled {
                await finish(outcome: nil)
                return
            }

            // Step 2: Open torrent sessions (if either side is a magnet) with per-side failure attribution.
            let sidA = itemA.magnet != nil ? UUID() : nil
            let sidB = itemB.magnet != nil ? UUID() : nil
            if let sidA { torrentSessions.append(sidA) }
            if let sidB { torrentSessions.append(sidB) }

            async let resA: Result<ResolvedSource, Error> = {
                do { return .success(try await Self.prepare(itemA, sessionID: sidA)) }
                catch { return .failure(error) }
            }()
            async let resB: Result<ResolvedSource, Error> = {
                do { return .success(try await Self.prepare(itemB, sessionID: sidB)) }
                catch { return .failure(error) }
            }()
            let (prepA, prepB) = await (resA, resB)

            if Task.isCancelled {
                await finish(outcome: nil)
                return
            }

            let srcA: ResolvedSource
            let srcB: ResolvedSource
            switch (prepA, prepB) {
            case (.success(let a), .success(let b)):
                (srcA, srcB) = (a, b)
            case (.failure(let errA), .failure):
                await closeTorrentSessions()
                blacklist(pair.ordinary)
                blacklist(pair.hdr)
                lastError = errA.localizedDescription
                continue
            case (.failure(let errA), .success):
                await closeTorrentSessions()
                blacklist(pair.ordinary)
                lastError = errA.localizedDescription
                continue
            case (.success, .failure(let errB)):
                await closeTorrentSessions()
                blacklist(pair.hdr)
                lastError = errB.localizedDescription
                continue
            }

            // Step 3: Stream keyframes and extract matched pairs.
            let result = await executeFrames(ordinary: srcA, hdr: srcB, name: name, drawn: drawn)
            switch result {
            case .success(let summary):
                let size = DownloadWords.size(summary.bytes)
                let matchPct = Int((summary.meanLike * 100).rounded())
                let took = Job.formatDuration(Date().timeIntervalSince(started))
                let note = attempt > 1 ? " (attempt \(attempt))" : ""
                await finish(outcome: Outcome(
                    title: "Saved \(summary.film).npz",
                    text: "\(summary.pairs) matched pairs (\(matchPct)% match, \(size)) in \(took)\(note).",
                    isError: false
                ))
                return
            case .failure(let error):
                await closeTorrentSessions()
                let nsError = error as NSError
                if nsError.code == 2 || Task.isCancelled {
                    await finish(outcome: nil)
                    return
                }
                if nsError.code == 9 {
                    // Local disk write error — retrying another remote source won't help.
                    await finish(outcome: Outcome(title: "Couldn’t save \(name)", text: error.localizedDescription, isError: true))
                    return
                }
                let side = nsError.userInfo[PPHDRFramesFailedSideKey] as? String
                switch side {
                case "ordinary":
                    blacklist(pair.ordinary)
                case "hdr":
                    blacklist(pair.hdr)
                case "both":
                    blacklist(pair.ordinary)
                    blacklist(pair.hdr)
                case "pair":
                    failedPairs.insert(SourceList.framePairKey(pair.ordinary, pair.hdr))
                default:
                    failedPairs.insert(SourceList.framePairKey(pair.ordinary, pair.hdr))
                    blacklist(pair.ordinary)
                    blacklist(pair.hdr)
                }
                lastError = error.localizedDescription
            }
        }

        await finish(outcome: Outcome(title: "Skipped \(name)", text: lastError, isError: true))
    }

    /// The same for single pictures, which need only one source: one that fails is left out, and the next one is tried.
    private func runPictures(_ item: QueuedTitle, id: String, with core: Core) async {
        var failedIDs: Set<String> = []
        var failedFiles: Set<String> = []
        var lastError: String?
        let started = job?.startedAt ?? Date()

        for attempt in 1...Self.maxSourceAttempts {
            if Task.isCancelled { return await finish(outcome: nil) }
            isResolvingTitle = true
            let copy: SourceChoice
            do {
                // Answers at once while the title is still open, and opens it again when the viewer went elsewhere.
                let found = try await findSources(for: item, excludingIDs: failedIDs, excludingFiles: failedFiles, with: core)
                guard let best = found.listed.pictureCopy(excludingIDs: failedIDs, excludingFiles: failedFiles) else { break }
                copy = best
            } catch {
                if error is CancellationError || Task.isCancelled { return await finish(outcome: nil) }
                // What went wrong with a source says more than that there is no other.
                lastError = lastError ?? error.localizedDescription
                break
            }
            if var current = job {
                current.sources = (attempt > 1 ? "Try \(attempt) · " : "") + Self.copySummary(copy)
                current.stage = .resolving
                current.progress = 0
                current.pairs = 0
                current.stageStartedAt = Date()
                current.etaSeconds = nil
                job = current
            }

            do {
                let playable = try await resolveItem(copy, with: core)
                isResolvingTitle = false
                let session = playable.magnet != nil ? UUID() : nil
                if let session { torrentSessions.append(session) }
                let source = try await Self.prepare(playable, sessionID: session, isEpisode: item.title.isSeries || id != item.title.id)
                let frames = PPHDRFrames(), folder = picturesFolder, name = "\(item.name) \(id)"
                let summary = try await execute([source], with: frames) { sources, progress in
                    try frames.collectPictures(sources[0], name: name, outputDir: folder, progress: progress)
                }.get()
                savedPictures.insert(summary.film)
                let took = Job.formatDuration(Date().timeIntervalSince(started))
                return await finish(outcome: Outcome(title: "Pictures saved: \(item.name)",
                                                     text: "\(summary.pairs) pictures (\(DownloadWords.size(summary.bytes))) in \(took).", isError: false))
            } catch {
                isResolvingTitle = false
                await closeTorrentSessions()
                if error is CancellationError || Task.isCancelled { return await finish(outcome: nil) }
                lastError = error.localizedDescription
                // A full disk stays full with another source.
                if (error as NSError).code == 9, (error as NSError).userInfo[PPHDRFramesFailedSideKey] != nil { break }
                failedIDs.insert(copy.id)
                failedFiles.insert(OpenedFile.key(of: copy.source))
            }
        }
        await finish(outcome: Outcome(title: "Skipped \(item.name)", text: lastError ?? "No working 1080p source was found.", isError: true))
    }

    private func resolveAndRunSingle(ordinary: SourceChoice, hdr: SourceChoice, name: String, drawn: Bool, with core: Core) async {
        do {
            let itemA = try await resolveItem(ordinary, with: core)
            try Task.checkCancellation()
            let itemB = try await resolveItem(hdr, with: core)
            try Task.checkCancellation()
            isResolvingTitle = false
            let sidA = itemA.magnet != nil ? UUID() : nil
            let sidB = itemB.magnet != nil ? UUID() : nil
            if let sidA { torrentSessions.append(sidA) }
            if let sidB { torrentSessions.append(sidB) }
            async let first = Self.prepare(itemA, sessionID: sidA)
            async let second = Self.prepare(itemB, sessionID: sidB)
            let (srcA, srcB) = try await (first, second)
            try Task.checkCancellation()
            await runResolved(ordinary: srcA, hdr: srcB, name: name, drawn: drawn)
        } catch is CancellationError {
            await finish(outcome: nil)
        } catch {
            await finish(outcome: Outcome(title: "Couldn’t collect frames", text: error.localizedDescription, isError: true))
        }
    }

    private func closeTorrentSessions() async {
        let sessions = torrentSessions
        torrentSessions = []
        for id in sessions { await TorrentEngine.shared.close(id) }
    }

    private static func sourceSummary(ordinary: SourceChoice, hdr: SourceChoice) -> String {
        "SDR \(copySummary(ordinary))   +   HDR \(copySummary(hdr))"
    }

    private static func copySummary(_ choice: SourceChoice) -> String {
        [choice.facts.qualityName, choice.sizeName].compactMap { $0 }.joined(separator: ", ")
    }

    private static func labelWithYear(_ name: String, year: String?) -> String {
        guard let year, !year.isEmpty, !name.contains(year) else { return name }
        return "\(name) \(year)"
    }

    private func resolveItem(_ choice: SourceChoice, with core: Core) async throws -> PlayerItem {
        let resolved = try await core.resolve(choice.source)
        guard let item = PlayerItem(resolved.playback) else {
            throw Core.Refused(errorDescription: "One of the chosen sources has no address that PPlay can read.")
        }
        return item
    }

    /// - Parameter isEpisode: then a torrent of many episodes that doesn't say which one is wanted is no use.
    private nonisolated static func prepare(_ item: PlayerItem, sessionID: UUID?, isEpisode: Bool = false) async throws -> ResolvedSource {
        if let magnet = item.magnet, let sessionID {
            let torrent = try await TorrentEngine.shared.open(magnet, for: sessionID)
            guard let file = torrent.chosen ?? (isEpisode ? nil : torrent.videos.first) else { throw TorrentProblem.noVideo }
            return ResolvedSource(url: torrent.link(to: file), headers: [:], trustsServer: false, securityScoped: false)
        }
        return ResolvedSource(url: item.url, headers: item.headers, trustsServer: false, securityScoped: item.url.isFileURL)
    }

    private func applyProgress(jobID: UUID, stage: Stage, frac: Double, pairs: Int) {
        guard var current = job, current.id == jobID else { return }
        let now = Date()
        if current.stage != stage {
            current.stage = stage
            current.stageStartedAt = now
            current.etaSeconds = nil
        }
        current.progress = frac
        current.pairs = pairs
        let elapsed = now.timeIntervalSince(current.stageStartedAt)
        if stage.hasDeterminateProgress && stage != .saving && frac >= 0.05 && frac < 0.99 && elapsed >= 2.0 {
            let rawETA = elapsed * (1.0 - frac) / frac
            current.etaSeconds = current.etaSeconds.map { $0 * 0.7 + rawETA * 0.3 } ?? rawETA
        } else if frac >= 0.99 {
            current.etaSeconds = nil
        }
        job = current
    }

    private func executeFrames(ordinary: ResolvedSource, hdr: ResolvedSource, name: String, drawn: Bool) async -> Result<PPHDRFrameSummary, Error> {
        let started = job?.startedAt ?? Date()
        let frames = PPHDRFrames()
        // Asking the add-ons for the links has taken some of the half minute already.
        frames.timeLimit = max(12, frames.timeLimit - Date().timeIntervalSince(started))
        let outDir = folder
        return await execute([ordinary, hdr], with: frames) { sources, progress in
            try frames.collectOrdinary(sources[0], hdr: sources[1], name: name, outputDir: outDir, drawn: drawn, progress: progress)
        }
    }

    private typealias OnProgress = @Sendable (PPHDRFrameStage, Double, Int) -> Void

    /// Runs `collect` beside the screen's work, says how far it is, and stops it with the task.
    private func execute(_ sources: [ResolvedSource], with frames: PPHDRFrames,
                         _ collect: @escaping @Sendable ([PPHDRFrameSource], @escaping OnProgress) throws -> PPHDRFrameSummary) async -> Result<PPHDRFrameSummary, Error> {
        guard !Task.isCancelled, let activeJobID = job?.id else {
            return .failure(CancellationError())
        }
        runner = frames
        defer { runner = nil }
        let onProgress: OnProgress = { [weak self] stage, frac, pairs in
            let mapped = Stage(stage)
            // Strict FIFO main-queue dispatch avoids Task reordering and overhead.
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    self?.applyProgress(jobID: activeJobID, stage: mapped, frac: frac, pairs: pairs)
                }
            }
        }
        return await withTaskCancellationHandler {
            await Task.detached(priority: .userInitiated) {
                let opened = sources.filter { $0.securityScoped && $0.url.startAccessingSecurityScopedResource() }
                defer {
                    for source in opened { source.url.stopAccessingSecurityScopedResource() }
                }
                do {
                    let summary = try collect(sources.map { PPHDRFrameSource(url: $0.url, headers: $0.headers, trustsServer: $0.trustsServer) }, onProgress)
                    return .success(summary)
                } catch {
                    return .failure(error)
                }
            }.value
        } onCancel: {
            frames.cancel()
        }
    }

    private func runResolved(ordinary: ResolvedSource, hdr: ResolvedSource, name: String, drawn: Bool) async {
        let started = job?.startedAt ?? Date()
        let result = await executeFrames(ordinary: ordinary, hdr: hdr, name: name, drawn: drawn)
        switch result {
        case .success(let summary):
            let size = DownloadWords.size(summary.bytes)
            let matchPct = Int((summary.meanLike * 100).rounded())
            let took = Job.formatDuration(Date().timeIntervalSince(started))
            await finish(outcome: Outcome(
                title: "Saved \(summary.film).npz",
                text: "\(summary.pairs) matched pairs (\(matchPct)% match, \(size)) in \(took).",
                isError: false
            ))
        case .failure(let error):
            let cancelled = (error as NSError).code == 2 || error is CancellationError || Task.isCancelled
            await finish(outcome: cancelled ? nil : Outcome(title: "Couldn’t collect frames", text: error.localizedDescription, isError: true))
        }
    }

    private func finish(outcome: Outcome?) async {
        await closeTorrentSessions()
        runner = nil
        task = nil
        job = nil
        activeTitleID = nil
        activePictures = nil
        activePicturesTitleID = nil
        isResolvingTitle = false
        if let outcome {
            self.outcome = outcome
        } else if cancellingAll || queue.isEmpty {
            self.outcome = nil
        }
        refresh()
        if !cancellingAll, !queue.isEmpty, let core = queueCore {
            startNextQueued(with: core)
            return
        }
        cancellingAll = false
        isBusy = false
        Device.stayAwake(false, for: .frames)
    }

    private static func displayName(_ raw: String, fallback: URL?) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty { return trimmed }
        if let fallback {
            let base = fallback.deletingPathExtension().lastPathComponent
            if !base.isEmpty { return base }
        }
        return "Film"
    }

    /// What is there already stays as it is.
    nonisolated static func move(from old: URL, to new: URL) {
        let files = FileManager.default
        let found = ((try? files.contentsOfDirectory(at: old, includingPropertiesForKeys: nil)) ?? []).filter { $0.pathExtension == "npz" }
        guard !found.isEmpty else { return }
        try? files.createDirectory(at: new, withIntermediateDirectories: true)
        for file in found { try? files.moveItem(at: file, to: new.appending(path: file.lastPathComponent)) }
    }

    nonisolated private static func scan(_ dir: URL) -> [Saved] {
        guard let urls = try? FileManager.default.contentsOfDirectory(
            at: dir,
            includingPropertiesForKeys: [.fileSizeKey, .contentModificationDateKey],
            options: [.skipsHiddenFiles]
        ) else { return [] }

        var list: [Saved] = []
        for url in urls where url.pathExtension.lowercased() == "npz" {
            guard let summary = PPHDRFrames.inspectFile(url) else { continue }
            let vals = try? url.resourceValues(forKeys: [.contentModificationDateKey])
            list.append(Saved(
                id: url.lastPathComponent,
                url: url,
                film: summary.film,
                pairs: summary.pairs,
                meanLike: summary.meanLike,
                drawn: summary.drawn,
                bytes: summary.bytes,
                modified: vals?.contentModificationDate ?? .distantPast
            ))
        }
        return list.sorted { $0.modified > $1.modified }
    }
}
