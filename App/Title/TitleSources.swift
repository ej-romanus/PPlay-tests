import Observation
import SwiftUI

/// What a title's page knows about the sources of what it plays next. Only the button and the line under it read this, so the
/// rest of the page stays as it is while add-ons answer.
@MainActor @Observable
final class TitleSources {
    enum Step: Equatable {
        /// So many add-ons are being asked. 0 while that isn't known.
        case asking(Int)
        case found(SourceChoice)
        /// There are only pages for the browser.
        case elsewhere(Int)
        case nothing(Int)
        /// The viewer has none that has much to play, and those that everyone begins with don't have this. At most there are pages for the browser.
        case noAddons(hasPages: Bool)
    }

    private(set) var step = Step.asking(0)
    @ObservationIgnored private var video: String?
    /// It may start now. One without a hardware decoder waits for what the other add-ons have.
    @ObservationIgnored private var isReady = false
    /// After so much patience, as the film's own screen counts it. `nil` for one that waits for every add-on.
    @ObservationIgnored private var startsAfter: Int?
    /// The core still has these sources open, so the one that was found can be played.
    @ObservationIgnored private var isOpen = false
    /// Nothing better is to be expected.
    @ObservationIgnored private var isSettled = false
    /// When the first answer was read.
    @ObservationIgnored private var since: ContinuousClock.Instant?

    var best: SourceChoice? {
        if isOpen, isReady, case .found(let choice) = step { choice } else { nil }
    }

    /// What Play starts at once. `nil` while the other add-ons still have time to bring a better one.
    var ready: SourceChoice? {
        if isSettled { return best }
        guard let since, let startsAfter else { return nil }
        return since.duration(to: .now) > Showing.waits[startsAfter - 1] ? best : nil
    }

    /// The add-ons have answered, and PPlay can't play any of it.
    var isHopeless: Bool {
        switch step {
        case .asking, .found: false
        case .elsewhere, .nothing, .noAddons: true
        }
    }

    /// Another add-on has to come first, and asking again doesn't help.
    var lacksAddons: Bool { if case .noAddons = step { true } else { false } }

    /// Forgets what was found for another episode. For the same one it stays in view until there is something newer.
    fileprivate func aim(at video: String?, isOpen: Bool) {
        if video != self.video, step != .asking(0) { step = .asking(0) }
        if video != self.video { since = nil }
        self.video = video
        if !isOpen { self.isOpen = false }
    }

    fileprivate func read(_ sources: Sources, _ ranked: [SourceChoice], _ taste: SourceTaste, hasMuch: Bool) {
        isOpen = true
        since = since ?? .now
        isSettled = ranked.first.map { SourceChooser.isSettled(sources, with: $0, taste: taste) } ?? false
        isReady = ranked.first.map(SourceChooser.isEasy) ?? false || SourceChooser.hasAnswered(sources)
        startsAfter = ranked.first.flatMap { best in (1...Showing.waits.count).first { SourceChooser.mayStart(best, patience: $0, taste: taste) } }
        let step = Self.step(sources, best: ranked.first, hasMuch: hasMuch)
        if step != self.step { self.step = step }
    }

    /// - Parameter hasMuch: one of the viewer's add-ons has films or series that play, or it isn't known yet whether one does.
    nonisolated static func step(_ sources: Sources, best: SourceChoice?, hasMuch: Bool) -> Step {
        let count = sources.groups.count
        if let best { return .found(best) }
        // Old films come from one that everyone has, but only after a moment.
        if !SourceChooser.hasAnswered(sources) { return .asking(count) }
        let hasPages = sources.groups.contains { $0.items.contains { $0.kind == .page } }
        if !hasMuch { return .noAddons(hasPages: hasPages) }
        return hasPages ? .elsewhere(count) : .nothing(count)
    }
}

/// Follows the core's sources for one title. It shows nothing.
struct SourcesReader: View {
    let title: TitleRef
    let video: String?
    /// The episode that comes next isn't known yet.
    let waits: Bool
    let found: TitleSources
    @Environment(Core.self) private var core
    /// The same as `SourceAim.saved`, so that a change in the settings is seen.
    @AppStorage(SourceAim.key) private var aim = SourceAim.quality
    @AppStorage(DataLimit.key) private var limit = DataLimit.usual
    /// Whether the title stays with a source can change in the list and in the player.
    @AppStorage(KeptSources.changeKey) private var kept = 0

    private struct Now: Equatable {
        var aim: SourceAim
        var limit: DataLimit
        var video: String?
        var sources: Sources?
        var advice: ReleaseAdvice?
        var hints: [String]
        var kept: Int
        var hasMuch: Bool
    }

    var body: some View {
        let now = Now(aim: aim, limit: DearData.shared.isOn ? limit : .none, video: video, sources: waits ? nil : core.sources(of: title, video: video),
                      advice: AnimeAdvice.shared.known(for: video ?? title.id), hints: core.sourceHints(of: title), kept: kept, hasMuch: core.mayHaveMuch)
        // Without any size, or VoiceOver finds something without a name as large as the page.
        Color.clear.frame(width: 0, height: 0).accessibilityHidden(true).asksForAdvice(about: video ?? title.id, of: title).task(id: now) {
            found.aim(at: now.video, isOpen: now.sources != nil)
            guard let sources = now.sources else { return }
            let taste = SourceTaste.saved(for: title, video: now.video, aim: now.aim, details: core.details(of: title)), ranked = await SourceChooser.rankedAway(sources, taste: taste)
            if !Task.isCancelled { found.read(sources, ranked, taste, hasMuch: now.hasMuch) }
        }
    }
}

extension SourceChooser {
    // Reading hundreds of sources and asking what the screen can do both take a few milliseconds.

    static func rankedAway(_ sources: Sources, taste: SourceTaste, without tried: Set<String> = []) async -> [SourceChoice] {
        await Task.detached(priority: .userInitiated) { ranked(sources, on: .current, taste: taste, without: tried) }.value
    }

    static func listedAway(_ sources: Sources, taste: SourceTaste) async -> SourceList {
        await Task.detached(priority: .userInitiated) { listed(sources, on: .current, taste: taste) }.value
    }
}

private struct AskingForAdvice: ViewModifier {
    let video: String
    let title: TitleRef
    @Environment(Core.self) private var core

    private struct Asked: Equatable {
        var video: String
        var genres: [String]
    }

    func body(content: Content) -> some View {
        let asked = Asked(video: video, genres: core.genres(of: title))
        content.task(id: asked) { await AnimeAdvice.shared.ask(asked.video, genres: asked.genres) }
    }
}

extension View {
    /// Finds out which copies of an anime are the best, for as long as this is on screen.
    func asksForAdvice(about video: String, of title: TitleRef) -> some View { modifier(AskingForAdvice(video: video, title: title)) }
}

extension Core {
    /// Empty until its details are here.
    func genres(of ref: TitleRef) -> [String] { isAt(ref) ? title?.details?.genres ?? [] : [] }

    /// `nil` until they are here.
    func details(of ref: TitleRef) -> Title.Details? { isAt(ref) ? title?.details : nil }

    /// What of the details has a say in the order of the sources: when it came out, where it was made, and whether it is anime.
    func sourceHints(of ref: TitleRef) -> [String] { details(of: ref).map { [$0.release ?? ""] + $0.countries + $0.genres } ?? [] }

    /// Also while it isn't known: an account whose add-ons didn't load can have some, and nobody should be told to add one then.
    var mayHaveMuch: Bool { givesSources || phase != .ready || account.addonsFailed || account.state == .signingIn }

    /// The core has one title open, and it can be another page's.
    func isAt(_ ref: TitleRef) -> Bool { title.map { $0.id == ref.id && $0.type == ref.type } ?? false }

    /// The sources of a film or episode, if those are the ones that are open.
    func sources(of ref: TitleRef, video: String?) -> Sources? {
        guard isAt(ref), let sources, video == nil || sources.video == video else { return nil }
        return sources
    }
}
