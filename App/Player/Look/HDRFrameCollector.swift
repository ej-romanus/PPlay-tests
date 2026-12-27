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

    enum Stage: Equatable, Sendable {
        case resolving, opening, measuring, indexing, indexingOrdinary, indexingHDR, matching, saving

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
            case .resolving, .opening: false
            case .measuring, .indexing, .indexingOrdinary, .indexingHDR, .matching, .saving: true
            }
        }
    }

    struct Job: Equatable {
        var id = UUID()
        var name: String
        var drawn: Bool
        var sources: String?
        var stage = Stage.resolving
        var progress = 0.0
        var pairs = 0
        var startedAt = Date()
        var stageStartedAt = Date()
        var etaSeconds: TimeInterval?

        var summary: String {
            let eta: String = etaSeconds.map { " · ~\(Self.formatDuration($0)) left" } ?? ""
            switch stage {
            case .matching:
                let pct = Int((progress * 100).rounded())
                let count = pairs > 0 ? " · \(pairs) pairs" : ""
                return "\(stage.words): \(pct)%\(count)\(eta)"
            case .measuring, .indexing, .indexingOrdinary, .indexingHDR:
                return "\(stage.words): \(Int((progress * 100).rounded()))%\(eta)"
            default:
                return stage.words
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

    let folder: URL
    /// Where the first versions on the Mac put them.
    @ObservationIgnored private var earlier: URL?
    private(set) var saved: [Saved] = []
    /// Stored separately from `job` so buttons reading `isBusy` do not re-render on 10 Hz progress ticks.
    private(set) var isBusy = false
    private(set) var job: Job?
    private(set) var outcome: Outcome?

    @ObservationIgnored private var task: Task<Void, Never>?
    @ObservationIgnored private var runner: PPHDRFrames?
    @ObservationIgnored private var torrentSessions: [UUID] = []

    var totalPairs: Int { saved.reduce(0) { $0 + $1.pairs } }
    var totalBytes: Int64 { saved.reduce(0) { $0 + $1.bytes } }

    init(folder: URL? = nil) {
        if let folder {
            self.folder = folder
        } else {
            #if os(macOS)
            // Where the training looks for them, beside what frames.py makes.
            self.folder = URL.documentsDirectory.appending(path: "PPlay HDR frames/Frames", directoryHint: .isDirectory)
            earlier = URL.appSupport.appending(path: "HDR Frames", directoryHint: .isDirectory)
            #else
            self.folder = URL.documentsDirectory.appending(path: "HDR Frames", directoryHint: .isDirectory)
            #endif
        }
        // Not looked at yet: on a Mac that makes macOS ask for the Documents folder, which only makes sense on the page of the frames.
    }

    /// Scans the output folder for .npz files (created here or by frames.py).
    func refresh() {
        let dir = folder, earlier = earlier
        Task.detached(priority: .utility) {
            if let earlier { Self.move(from: earlier, to: dir) }
            let items = Self.scan(dir)
            await MainActor.run { self.saved = items }
        }
    }

    func dismissOutcome() { outcome = nil }

    /// Extracts matched pairs from two local files or direct HTTP/HTTPS web links.
    func collect(ordinary: URL, hdr: URL, ordinaryHeaders: [String: String] = [:], hdrHeaders: [String: String] = [:],
                 name: String, drawn: Bool) {
        guard !isBusy else { return }
        let label = Self.displayName(name, fallback: ordinary)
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

    /// Extracts matched pairs directly from two PPlay sources (streaming keyframes without saving either film to disk).
    func collect(ordinary: SourceChoice, hdr: SourceChoice, name: String, drawn: Bool, with core: Core) {
        guard !isBusy else { return }
        let label = Self.displayName(name, fallback: nil)
        func copy(_ choice: SourceChoice) -> String {
            [choice.facts.qualityName, choice.sizeName].compactMap { $0 }.joined(separator: ", ")
        }
        outcome = nil
        isBusy = true
        job = Job(name: label, drawn: drawn, sources: "SDR \(copy(ordinary))   +   HDR \(copy(hdr))")
        Device.stayAwake(true, for: .frames)
        task = Task {
            do {
                // Core.resolve writes into a single shared `core.resolved`, so resolve items sequentially,
                // then open any torrent sessions in parallel.
                let itemA = try await self.resolveItem(ordinary, with: core)
                try Task.checkCancellation()
                let itemB = try await self.resolveItem(hdr, with: core)
                try Task.checkCancellation()
                let sidA = itemA.magnet != nil ? UUID() : nil
                let sidB = itemB.magnet != nil ? UUID() : nil
                if let sidA { self.torrentSessions.append(sidA) }
                if let sidB { self.torrentSessions.append(sidB) }
                async let first = Self.prepare(itemA, sessionID: sidA)
                async let second = Self.prepare(itemB, sessionID: sidB)
                let (srcA, srcB) = try await (first, second)
                try Task.checkCancellation()
                await self.runResolved(ordinary: srcA, hdr: srcB, name: label, drawn: drawn)
            } catch is CancellationError {
                await self.finish(outcome: nil)
            } catch {
                await self.finish(outcome: Outcome(title: "Couldn’t collect frames", text: error.localizedDescription, isError: true))
            }
        }
    }

    func cancel() {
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

    private struct ResolvedSource: Sendable {
        var url: URL
        var headers: [String: String]
        var trustsServer: Bool
        var securityScoped: Bool
    }

    private func resolveItem(_ choice: SourceChoice, with core: Core) async throws -> PlayerItem {
        let resolved = try await core.resolve(choice.source)
        guard let item = PlayerItem(resolved.playback) else {
            throw Core.Refused(errorDescription: "One of the chosen sources has no address that PPlay can read.")
        }
        return item
    }

    private nonisolated static func prepare(_ item: PlayerItem, sessionID: UUID?) async throws -> ResolvedSource {
        if let magnet = item.magnet, let sessionID {
            let torrent = try await TorrentEngine.shared.open(magnet, for: sessionID)
            guard let file = torrent.chosen ?? torrent.videos.first else { throw TorrentProblem.noVideo }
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

    private func runResolved(ordinary: ResolvedSource, hdr: ResolvedSource, name: String, drawn: Bool) async {
        guard !Task.isCancelled, let activeJobID = job?.id else {
            await finish(outcome: nil)
            return
        }
        let started = job?.startedAt ?? Date()
        let frames = PPHDRFrames()
        // Asking the add-ons for the links has taken some of the half minute already.
        frames.timeLimit = max(12, frames.timeLimit - Date().timeIntervalSince(started))
        runner = frames
        let outDir = folder
        let result: Result<PPHDRFrameSummary, Error> = await withTaskCancellationHandler {
            await Task.detached(priority: .userInitiated) {
                let gotA = ordinary.securityScoped ? ordinary.url.startAccessingSecurityScopedResource() : false
                let gotB = hdr.securityScoped ? hdr.url.startAccessingSecurityScopedResource() : false
                defer {
                    if gotA { ordinary.url.stopAccessingSecurityScopedResource() }
                    if gotB { hdr.url.stopAccessingSecurityScopedResource() }
                }
                let srcA = PPHDRFrameSource(url: ordinary.url, headers: ordinary.headers, trustsServer: ordinary.trustsServer)
                let srcB = PPHDRFrameSource(url: hdr.url, headers: hdr.headers, trustsServer: hdr.trustsServer)
                do {
                    let summary = try frames.collectOrdinary(srcA, hdr: srcB, name: name, outputDir: outDir, drawn: drawn, progress: { stage, frac, pairs in
                        let mapped = Stage(stage)
                        // Strict FIFO main-queue dispatch avoids Task reordering and overhead.
                        DispatchQueue.main.async { [weak self] in
                            MainActor.assumeIsolated {
                                self?.applyProgress(jobID: activeJobID, stage: mapped, frac: frac, pairs: pairs)
                            }
                        }
                    })
                    return .success(summary)
                } catch {
                    return .failure(error)
                }
            }.value
        } onCancel: {
            frames.cancel()
        }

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
            let cancelled = (error as NSError).code == 2 || Task.isCancelled
            await finish(outcome: cancelled ? nil : Outcome(title: "Couldn’t collect frames", text: error.localizedDescription, isError: true))
        }
    }

    private func finish(outcome: Outcome?) async {
        let sessions = torrentSessions
        torrentSessions = []
        for id in sessions { await TorrentEngine.shared.close(id) }
        runner = nil
        task = nil
        job = nil
        isBusy = false
        self.outcome = outcome
        Device.stayAwake(false, for: .frames)
        refresh()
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
