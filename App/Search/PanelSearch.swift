import Foundation
import Observation

/// The search of a small panel over the film. It knows and sorts titles as the page of Search does, and what is there stays while the
/// next words are looked up.
@MainActor @Observable
final class PanelSearch {
    /// What the add-ons have answered, and whether they had long enough to.
    struct Step: Equatable {
        var found: SearchFound?
        var answer: Search?
        var isLate: Bool
    }

    private(set) var shown: SearchShown?
    private var found: SearchFound?
    private var late: String?
    @ObservationIgnored private var finder: TitleFinder?

    /// Everything there is, the best first.
    var titles: [Poster] { (found?.yours.map(Poster.init) ?? []) + (shown?.lines ?? []) }
    /// Nothing more will come for these words.
    func isDone(_ words: String) -> Bool { found?.words == words && shown?.words == words && shown?.isDone == true }

    func step(_ core: Core) -> Step { Step(found: found, answer: core.search.flatMap { $0.text == found?.asks ? $0 : nil }, isLate: late != nil && late == found?.asks) }

    /// The device's own titles at once, and the add-ons after a pause in the typing.
    func look(for words: String, with core: Core) async {
        guard !words.isEmpty else { return (shown, found, late) = (nil, nil, nil) }
        let finder: TitleFinder
        if let ready = self.finder { finder = ready } else {
            let kept = await core.known() ?? []
            finder = await Task.detached(priority: .userInitiated) { TitleFinder(kept: kept) }.value
            self.finder = finder
        }
        let now = await Task.detached(priority: .userInitiated) { finder.find(words) }.value
        guard !Task.isCancelled else { return }
        (found, late) = (now, nil)
        if core.search?.text != now.asks {
            do { try await Task.sleep(for: .milliseconds(300)) } catch { return }
            core.send(.search(text: now.asks))
        }
        do { try await Task.sleep(for: .seconds(6)) } catch { return }
        late = now.asks
    }

    /// Puts it in order, away from the panel.
    func sort(_ step: Step) async {
        guard let found = step.found, let finder else { return }
        let held = shown
        let next = await Task.detached(priority: .userInitiated) {
            let typed = SearchWords(found.words), other = found.asks == found.words ? nil : SearchWords(found.asks)
            return SearchShown.next(after: held, step.answer, found, isLate: step.isLate) { poster, place in
                finder.score(poster, typed, place: place) ?? other.flatMap { finder.score(poster, $0, place: place) }
            }
        }.value
        if !Task.isCancelled { shown = next }
    }
}
