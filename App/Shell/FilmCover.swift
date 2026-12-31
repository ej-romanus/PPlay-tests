import SwiftUI

extension View {
    /// Lays the stage's film over this, without the clock and the app's name at the top. This gives them up as well: once a film has taken
    /// the place of another, the system asks what lies below the film about them, and they would stay over it.
    func showsFilms(of stage: Stage) -> some View {
        fullScreenCover(item: Binding { stage.showing } set: { if $0 == nil { stage.close() } }) { FilmCover(showing: $0) }
            .statusBarHidden(stage.covers)
            #if os(iOS)
            // One film that takes the place of another changes nothing.
            .onChange(of: stage.showing == nil) { _, isOver in
                if isOver { Sideways.shared.turnBack() } else if PlaybackSettings.opensSideways { Sideways.shared.turn() }
            }
            #endif
    }
}

/// Over everything else while a film is on screen, from the search for a source until it is closed.
struct FilmCover: View {
    let showing: Showing
    @Environment(Core.self) private var core
    @Environment(Stage.self) private var stage
    @Environment(Places.self) private var places

    var body: some View {
        content
            // What is below isn't laid out while it is covered, so the window is read again here.
            .measured()
            .themed(tint: Pictures.shared.knownTint(of: showing.about.poster))
            .environment(\.isUnderFilm, false)
            .preferredColorScheme(.dark)        // for menus and the keyboard, which lie over the film
            .statusBarHidden(true)
    }

    @ViewBuilder private var content: some View {
        switch showing.step {
        case .asking:
            OpeningView(about: showing.about, note: note, onClose: stage.close)
                .onChange(of: core.title) { showing.look() }
                .onChange(of: core.sources) { showing.look() }
                .onChange(of: core.account.state) { showing.look() }
                .task {
                    // Until the commands before this have run, the core can still have another title open.
                    await core.save(within: .zero)
                    guard !Task.isCancelled else { return }
                    showing.look()
                    let began = ContinuousClock.now
                    for (at, wait) in Showing.waits.enumerated() {
                        try? await Task.sleep(until: began.advanced(by: wait), clock: .continuous)
                        guard !Task.isCancelled else { return }
                        showing.hasWaited(at + 1)
                    }
                }
        // Trying again would never help.
        case .nothing(tried: 0) where !core.mayHaveMuch && !core.isOffline:
            FilmNotice(about: showing.about, title: tr("No add-on has sources yet"), text: tr("PPlay plays what your add-ons find. Add one, then try again."), onClose: stage.close) {
                Button("Find an add-on") {
                    stage.close()
                    places.findAddons()
                }
                .buttonStyle(.theme(.heroMain, height: 50, padding: 22))
                Button("Close", action: stage.close).buttonStyle(.theme(.film, height: 50))
            }
        case .nothing(let tried):
            FilmNotice(about: showing.about, title: tried > 0 ? tr("None of the sources worked") : tr("No source found"),
                       text: Self.reason(tried), onClose: stage.close) {
                Button("Try again") { showing.askAgain() }.buttonStyle(.theme(.heroMain, height: 50, padding: 22))
                Button("Close", action: stage.close).buttonStyle(.theme(.film, height: 50))
            }
        case .playing(let play):
            PlayerView(play, of: showing).id(play.id)
                .background { EpisodesReader(showing: showing) }
        }
    }

    /// Whoever waits hears for whom.
    private var note: String {
        let names = showing.waited > 0 ? showing.title.flatMap { core.sources(of: $0, video: $0.video) }.map(SourceChooser.stillAsking) ?? [] : []
        return names.isEmpty ? tr("Asking your add-ons") : tr("Still asking \(SourceWords.names(names)).")
    }

    /// Follows the core for the player, which isn't drawn again for that. It shows nothing.
    private struct EpisodesReader: View {
        let showing: Showing
        @Environment(Core.self) private var core

        var body: some View {
            Color.clear.accessibilityHidden(true)
                .onChange(of: core.title) { showing.learn() }
                // It can have come in while the episode was still being opened.
                .onChange(of: core.following, initial: true) { showing.learnSequel() }
                // Its films can be moved, and new ones come in, while one plays.
                .onChange(of: showing.waiting.films, initial: true) { showing.findNext() }
                .onChange(of: core.playback, initial: true) { showing.learnSubtitles() }
                .task(id: showing.title?.video) { showing.getToKnow() }
        }
    }

    private static func reason(_ tried: Int) -> String {
        switch tried {
        case 0: tr("None of your add-ons has this right now. Check your connection, or try again later.")
        case 1: tr("The only one your add-ons gave didn’t play. They may have others later.")
        default: tr("PPlay tried all \(count: tried) that your add-ons gave. They may have others later.")
        }
    }
}
