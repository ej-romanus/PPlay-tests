import Observation
import SwiftUI

// Download on a title's page: finding a source for it, how it stands, and what can be done about it.

/// Waits for the best source as Play does, and hands it to the store. One after the other, because the core has one title open.
@MainActor @Observable
final class DownloadGetter {
    struct Problem {
        var title: String
        var text: String
        /// The others that wait would come to the same.
        var goesForAll = false
    }

    private struct Wanted {
        var title: TitleRef
        var about: FilmAbout
        /// Picked by hand. Otherwise the best one is looked for.
        var choice: SourceChoice?
        /// One of a season's, which are asked for together.
        var isOfMany = false
    }

    private var wanted: [Wanted] = []
    /// Those of a season without a source.
    @ObservationIgnored private var missed: [String] = []
    /// Stays until the page has shown it.
    var problem: Problem?
    @ObservationIgnored private var work: Task<Void, Never>?
    @ObservationIgnored private let store: Downloads

    init(store: Downloads = .shared) { self.store = store }

    /// The core has to stay at this title.
    var isBusy: Bool { !wanted.isEmpty }

    /// How many of a season still need a source.
    var left: Int { wanted.count(where: \.isOfMany) }

    /// Even the slowest add-on should have answered by then.
    private static let limit = Duration.seconds(45)

    func isAsking(for title: TitleRef) -> Bool {
        wanted.contains { $0.title.id == title.id && $0.title.video == title.video }
    }

    /// - Parameter title: with the film or episode in `video`.
    func get(_ title: TitleRef, about: FilmAbout, choice: SourceChoice? = nil, with core: Core) {
        guard !isAsking(for: title) else { return }
        wanted.append(Wanted(title: title, about: about, choice: choice))
        begin(with: core)
    }

    /// Several episodes, one after the other. What goes wrong is said once, at the end.
    func get(_ episodes: [(title: TitleRef, about: FilmAbout)], with core: Core) {
        wanted += episodes.filter { !isAsking(for: $0.title) }.map { Wanted(title: $0.title, about: $0.about, isOfMany: true) }
        begin(with: core)
    }

    private func begin(with core: Core) {
        guard work == nil else { return }
        work = Task {
            while let next = wanted.first {
                let problem = await fetch(next, with: core)
                guard !Task.isCancelled else { return }
                wanted.removeFirst()
                if let problem {
                    if !next.isOfMany || problem.goesForAll { self.problem = problem } else { missed.append(Self.number(of: next)) }
                    if problem.goesForAll { wanted.removeAll(where: \.isOfMany) }
                }
                if !missed.isEmpty, left == 0 {
                    if self.problem == nil { self.problem = Self.problem(missed: missed) }
                    missed = []
                }
            }
            work = nil
        }
    }

    static func problem(missed: [String]) -> Problem {
        Problem(title: missed.count == 1 ? "One episode is missing" : "\(missed.count) episodes are missing",
                text: "None of your add-ons has a source that PPlay can download for \(missed.formatted(.list(type: .and).locale(Locale(identifier: "en")))).")
    }

    /// Something else needs the core now, such as a film that starts.
    func stop() {
        work?.cancel()
        (work, wanted, missed) = (nil, [], [])
    }

    private func fetch(_ wanted: Wanted, with core: Core) async -> Problem? {
        let title = wanted.title, start = ContinuousClock.now
        core.send(.openTitle(type: title.type, id: title.id, video: title.video))
        // Until this has run, the core can still have another title open.
        await core.save(within: .zero)
        // It takes up room here, so the light one is the better one.
        var taste = SourceTaste.saved(for: title, aim: .compatibility)
        // It waits for Wi-Fi.
        if store.onlyWiFi { taste.limit = .none }
        var read: Sources?, ranked: [SourceChoice] = [], lost = 0
        // Those that turned out not to be files, and why the last one wasn't.
        var tried: Set<String> = [], why: Error?
        while !Task.isCancelled {
            let time = start.duration(to: .now), isLate = time > Self.limit
            if let sources = core.sources(of: title, video: title.video) {
                lost = 0
                if let choice = wanted.choice {
                    if sources.groups.contains(where: { $0.items.contains { $0.id == choice.id } }) {
                        do { try await add(choice, for: wanted, with: core) } catch { return Self.problem(error) }
                        return nil
                    }
                    if isLate || SourceChooser.hasAnswered(sources) {
                        return Problem(title: "The download didn’t start", text: "This source isn’t there any more. Choose another one.")
                    }
                    try? await Task.sleep(for: .milliseconds(200))
                    continue
                }
                if sources != read { (read, ranked) = (sources, await SourceChooser.rankedAway(sources, taste: taste)) }
                if let best = ranked.first(where: { !tried.contains($0.id) }) {
                    let isReady = SourceChooser.isSettled(sources, with: best, taste: taste)
                        || time > Showing.patience && SourceChooser.isEasy(best)
                    if isReady || isLate {
                        do { try await add(best, for: wanted, with: core) } catch {
                            // The next one will do, but not without end.
                            guard (error as? DownloadProblem)?.isAboutTheLink == true, tried.count < 20, !Task.isCancelled else { return Self.problem(error) }
                            tried.insert(best.id)
                            why = error
                            continue
                        }
                        return nil
                    }
                } else if isLate || SourceChooser.hasAnswered(sources) {
                    if let why, wanted.choice == nil, tried.count == 1 { return Self.problem(why) }
                    return Problem(title: "No source found", text: core.isOffline ? "Connect to the internet, then try again."
                        : "None of your add-ons has a source for \(Self.name(of: wanted)) that PPlay can download.", goesForAll: core.isOffline)
                }
            } else {
                lost += 1
                if lost > 50 {
                    return Problem(title: "The download didn’t start",
                                   text: "PPlay was still looking for a source when something else opened.", goesForAll: true)
                }
            }
            try? await Task.sleep(for: .milliseconds(200))
        }
        return nil
    }

    private func add(_ choice: SourceChoice, for wanted: Wanted, with core: Core) async throws {
        guard !Task.isCancelled else { return }
        var about = wanted.about
        about.source = choice.summary
        try await store.add(choice.source, title: wanted.title, about: about, addon: choice.addon, isPicked: wanted.choice != nil, with: core)
    }

    private static func problem(_ error: Error) -> Problem {
        Problem(title: "The download didn’t start", text: error.localizedDescription, goesForAll: error as? DownloadProblem == .noRoom)
    }

    /// "S1 E4", or the whole name of what has no number.
    private static func number(of wanted: Wanted) -> String {
        EpisodeName(wanted.about.detail).map { "S\($0.season) E\($0.episode)" } ?? wanted.about.detail ?? wanted.title.name
    }

    private static func name(of wanted: Wanted) -> String {
        EpisodeName(wanted.about.detail) == nil ? wanted.title.name : "\(wanted.title.name), \(number(of: wanted))"
    }
}

/// The download of one film or episode, for its button or its line in a menu.
struct TitleDownload {
    /// With the film or episode in `video`.
    var title: TitleRef
    var about: FilmAbout
    var getter: DownloadGetter
    var core: Core
    /// Asks what to do with one that is there.
    var ask: (Download) -> Void

    @MainActor func act() {
        if let download { ask(download) } else { getter.get(title, about: about, with: core) }
    }

    @MainActor var download: Download? { Downloads.shared.find(title: title.id, video: title.video) }
}

/// Only this follows the store, which changes several times a second while something loads.
struct TitleDownloadReader<Content: View>: View {
    let source: TitleDownload
    /// Gets the words, the icon and whether there is a download.
    @ViewBuilder let content: (TitleAction) -> Content

    var body: some View {
        let download = source.download, isAsking = source.getter.isAsking(for: source.title)
        content(TitleAction(name: DownloadWords.action(download, isAsking: isAsking), icon: icon(download),
                            isOn: download != nil, hint: download == nil ? "" : "Asks what to do with it") { source.act() })
    }

    private func icon(_ download: Download?) -> Icon {
        switch download?.state {
        case .done: .check
        case .paused: .hold
        case .failed: .info
        case nil, .waiting, .running: .drop
        }
    }
}

extension View {
    /// What can be done with a download that is there, once one was asked about.
    func asksAbout(_ download: Binding<Download?>) -> some View { modifier(DownloadQuestion(asked: download)) }

    /// Says why a download didn't start.
    func says(_ getter: DownloadGetter, isOnScreen: Bool) -> some View {
        let shows = Binding { isOnScreen && getter.problem != nil } set: { if !$0 { getter.problem = nil } }
        return alert(getter.problem?.title ?? "", isPresented: shows, presenting: getter.problem) { _ in
            Button("OK", role: .cancel) {}
        } message: { Text($0.text) }
    }
}

private struct DownloadQuestion: ViewModifier {
    @Binding var asked: Download?

    func body(content: Content) -> some View {
        content.confirmationDialog(asked.map(title) ?? "", isPresented: Binding { asked != nil } set: { if !$0 { asked = nil } },
                                   titleVisibility: .visible, presenting: asked) { download in
            switch download.state {
            case .waiting, .running: Button("Pause") { Downloads.shared.pause(download.id) }
            case .paused: Button("Carry on") { Downloads.shared.resume(download.id) }
            case .failed: Button("Try again") { Downloads.shared.resume(download.id) }
            case .done: EmptyView()
            }
            Button(download.state == .done ? "Remove download" : "Stop and remove", role: .destructive) {
                Downloads.shared.remove(download.id)
            }
            Button("Cancel", role: .cancel) {}
        } message: { Text(message($0)) }
    }

    private func title(_ download: Download) -> String {
        switch download.state {
        case .waiting, .running: "This is still downloading"
        case .paused: "This download is paused"
        case .failed: "This download failed"
        case .done: "Remove this download?"
        }
    }

    private func message(_ download: Download) -> String {
        if case .failed = download.state { return DownloadWords.state(download) }
        guard download.state == .done else { return download.fullName }
        return "\(download.fullName) takes up \(DownloadWords.size(download.bytes))."
    }
}
