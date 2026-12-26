import Foundation
import Observation

/// Shows subtitles to someone who skipped back to hear a line again, or who has the sound off. What they chose comes back
/// afterwards.
@MainActor @Observable
final class SubtitleHelp {
    /// They are there for a few seconds only, which the screen says.
    private(set) var isShort = false

    @ObservationIgnored private weak var model: PlayerModel?
    @ObservationIgnored private let length: Duration
    @ObservationIgnored private var isMuted = false
    @ObservationIgnored private var ending: Task<Void, Never>?

    init(model: PlayerModel, length: Duration = .seconds(10)) { (self.model, self.length) = (model, length) }

    func skipped(_ seconds: TimeInterval) {
        guard seconds < 0, PlaybackSettings.subtitlesAfterSkip, !isMuted, model?.lendSubtitles() == true else { return }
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
