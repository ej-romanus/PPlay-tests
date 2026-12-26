import Foundation
import Observation

/// Shows subtitles to someone who has the sound off or, if they want that, who skipped back to hear a line again. What they
/// chose comes back afterwards.
@MainActor @Observable
final class SubtitleHelp {
    /// They are there for a few seconds only, which the screen says.
    private(set) var isShort = false

    @ObservationIgnored private weak var model: PlayerModel?
    @ObservationIgnored private let length: Duration
    @ObservationIgnored private let store: UserDefaults
    @ObservationIgnored private var isMuted = false
    @ObservationIgnored private var ending: Task<Void, Never>?

    init(model: PlayerModel, length: Duration = .seconds(10), store: UserDefaults = .standard) {
        (self.model, self.length, self.store) = (model, length, store)
    }

    func skipped(_ seconds: TimeInterval) {
        guard seconds < 0, PlaybackSettings.subtitlesAfterSkip(in: store), !isMuted, model?.lendSubtitles() == true else { return }
        isShort = true
        ending?.cancel()
        ending = Task { [length] in
            try? await Task.sleep(for: length)
            guard !Task.isCancelled else { return }
            isShort = false
            model?.takeSubtitlesBack()
        }
    }

    func soundIs(off: Bool) {
        isMuted = off && PlaybackSettings.subtitlesWhileMuted
        stop()
        if isMuted { model?.lendSubtitles() } else { model?.takeSubtitlesBack() }
    }

    /// Call it when the film's subtitles become known, or more were found.
    func look() {
        if isMuted { model?.lendSubtitles() }
    }

    func stop() {
        ending?.cancel()
        isShort = false
    }
}
