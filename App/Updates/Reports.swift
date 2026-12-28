import Foundation
import MetricKit
import Observation

/// One time that the app crashed or stood still, as the system noted it.
struct Report: Codable, Identifiable, Equatable {
    enum Kind: String, Codable { case crash, freeze }

    var id = UUID()
    var kind: Kind
    /// The system doesn't say when exactly, only between what times.
    var date: Date
    /// The number of the app's version.
    var version: String
    /// What a programmer wants to know first.
    var reason: String
    /// Everything the system says about it, as JSON.
    var whole: String

    static let example = Report(kind: .crash, date: Date(timeIntervalSince1970: 0), version: "1", reason: "Signal 11", whole: "{}")
}

/// What the system says about a day with PPlay. iOS ends an app that takes too much memory or doesn't answer without a crash report, so
/// only this tells of it.
struct DayOfUse: Equatable {
    var end: Date
    /// In seconds.
    var onScreen = 0.0, processor = 0.0, graphics = 0.0
    /// How often it ended by itself while it was on the screen, by what for.
    var ends: [String: Int] = [:]

    /// `nil` for a day on which there was nothing to tell.
    var words: String? {
        let ends = ends.filter { $0.value > 0 }.sorted { $0.key < $1.key }.map { "\($0.value) times \($0.key)" }
        guard onScreen >= 60 || !ends.isEmpty else { return nil }
        return "The day until \(end.formatted(.iso8601.year().month().day())): \(Int(onScreen / 60)) minutes on the screen, processor \(Int(processor / 60)), "
            + "graphics chip \(Int(graphics / 60))" + (ends.isEmpty ? "" : ". Ended by the system: \(ends.joined(separator: ", "))")
    }
}

/// Keeps what the system notes when PPlay crashes or stands still. It all stays on this device until the viewer shares it.
@MainActor @Observable
final class Reports {
    static let shared = Reports(file: .appSupport.appending(path: "Reports.json"))
    /// The newest first.
    private(set) var all: [Report]
    @ObservationIgnored private let file: URL
    @ObservationIgnored private var listener: Listener?

    static let most = 20

    init(file: URL) {
        self.file = file
        all = Saved.list(try? Data(contentsOf: file), like: Report.example, needed: ["kind"]).values
    }

    /// The system hands over what happened last time soon after this.
    func listen() {
        guard listener == nil else { return }
        let listener = Listener { found in Task { @MainActor in Self.shared.add(found) } }
        self.listener = listener
        MXMetricManager.shared.add(listener)
    }

    func add(_ found: [Report]) {
        guard !found.isEmpty else { return }
        all = Array((found + all).sorted { $1.date < $0.date }.prefix(Self.most))
        save()
    }

    func clear() {
        all = []
        save()
    }

    /// One file with everything, to send to whoever can do something about it.
    func export(to folder: URL = .temporaryDirectory) -> URL? {
        let file = folder.appending(path: "Crash reports.json"), encoder = JSONEncoder()
        (encoder.dateEncodingStrategy, encoder.outputFormatting) = (.iso8601, [.prettyPrinted, .sortedKeys])
        do { try encoder.encode(all).write(to: file, options: .atomic) } catch { return nil }
        return file
    }

    private func save() {
        guard !all.isEmpty else {
            try? FileManager.default.removeItem(at: file)
            return
        }
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? JSONEncoder().encode(all).write(to: file, options: .atomic)
    }

    /// The system calls it from a thread of its own.
    private final class Listener: NSObject, MXMetricManagerSubscriber {
        let found: @Sendable ([Report]) -> Void

        init(found: @escaping @Sendable ([Report]) -> Void) { self.found = found }

        #if os(iOS)
        /// Once a day.
        func didReceive(_ payloads: [MXMetricPayload]) {
            for payload in payloads {
                func seconds(_ time: Measurement<UnitDuration>?) -> Double { time?.converted(to: .seconds).value ?? 0 }
                var day = DayOfUse(end: payload.timeStampEnd, onScreen: seconds(payload.applicationTimeMetrics?.cumulativeForegroundTime),
                                   processor: seconds(payload.cpuMetrics?.cumulativeCPUTime), graphics: seconds(payload.gpuMetrics?.cumulativeGPUTime))
                if let ends = payload.applicationExitMetrics?.foregroundExitData {
                    day.ends = ["for memory": ends.cumulativeMemoryResourceLimitExitCount, "without an answer": ends.cumulativeAppWatchdogExitCount,
                                "after a mistake": ends.cumulativeAbnormalExitCount + ends.cumulativeBadAccessExitCount + ends.cumulativeIllegalInstructionExitCount]
                }
                if let words = day.words { PlayerLog.note(words) }
            }
        }
        #endif

        func didReceive(_ payloads: [MXDiagnosticPayload]) {
            found(payloads.flatMap { payload in
                (payload.crashDiagnostics ?? []).map { crash in
                    let reason = [crash.terminationReason, crash.exceptionType.map { "Exception \($0)" }, crash.signal.map { "Signal \($0)" }]
                    return Self.report(.crash, crash, at: payload.timeStampEnd, reason.compactMap { $0 }.joined(separator: ", "))
                } + (payload.hangDiagnostics ?? []).map { hang in
                    let seconds = hang.hangDuration.converted(to: .seconds).value.formatted(.number.precision(.fractionLength(1)))
                    return Self.report(.freeze, hang, at: payload.timeStampEnd, "\(seconds) seconds")
                }
            })
        }

        private static func report(_ kind: Report.Kind, _ diagnostic: MXDiagnostic, at date: Date, _ reason: String) -> Report {
            Report(kind: kind, date: date, version: diagnostic.metaData.applicationBuildVersion, reason: reason,
                   whole: String(decoding: diagnostic.jsonRepresentation(), as: UTF8.self))
        }
    }
}
