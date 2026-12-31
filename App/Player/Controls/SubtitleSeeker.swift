import SwiftUI

/// Looks on the internet for what a film doesn't have in the viewer's language, without being asked, and says so when there is nothing.
struct SubtitleSeeker: ViewModifier {
    let model: PlayerModel
    let companion: Companion
    @Binding var panel: PlayerPanel?

    func body(content: Content) -> some View {
        let isOpen = model.phase == .ready && !(model.audio.isEmpty && model.subtitles.isEmpty)
        content
            .onChange(of: isOpen, initial: true) {
                if isOpen, companion.search.knowsFilm, model.seeksSubtitles { companion.search.look(for: companion.fileName) }
            }
            .onChange(of: companion.search.state) {
                // What the viewer looks for under another name isn't for this film.
                if companion.search.state == .done, companion.search.other == nil { model.knows(companion.search.found) }
            }
            .task(id: isOpen && model.showing) {
                guard isOpen, model.showing else { return }
                // Everyone who was asked gets a moment to answer.
                let end = ContinuousClock.now + .seconds(8)
                repeat { try? await Task.sleep(for: .milliseconds(500)) } while !Task.isCancelled && isAsking && ContinuousClock.now < end
                guard !Task.isCancelled, panel == nil, !companion.isStandIn else { return }
                model.tellOfMissingSubtitles { panel = .findSubtitles }
            }
    }

    private var isAsking: Bool { companion.search.state == .seeking || companion.showing?.found.isSeeking == true }
}
