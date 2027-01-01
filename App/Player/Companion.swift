import Foundation
import Observation

/// Goes along with one film in the player, and looks after everything that isn't playing it: what can be skipped now, the
/// next episode, subtitles for a missed line, pictures on the timeline, the sleep timer, and a source that doesn't work. It hears what the player reports.
@MainActor @Observable
final class Companion {
    let skipper = Skipper()
    let upNext = UpNext()
    let help: SubtitleHelp
    let previews: Previews
    let sleep: SleepTimer
    /// Subtitles on the internet, for when someone looks for them.
    private(set) var search: SubtitleSearch
    /// Where the film came from, and what comes after it. A link has none.
    @ObservationIgnored private(set) weak var showing: Showing?
    /// What came is a clip that says that the film isn't ready, or a file that is far too short for it.
    @ObservationIgnored private(set) var isStandIn = false
    @ObservationIgnored private var refusal = StandInClip.reason
    @ObservationIgnored private var hasRefused = false
    /// The viewer is doing something, such as dragging the timeline or choosing in a panel, so nothing moves by itself.
    @ObservationIgnored var isBusy = false

    @ObservationIgnored private weak var model: PlayerModel?
    @ObservationIgnored private let number: VideoNumber?
    @ObservationIgnored private let finder: SkipFinder
    @ObservationIgnored private var finding: Task<Void, Never>?
    @ObservationIgnored private var found: [SkipPart] = []
    /// What the parts were last made of.
    @ObservationIgnored private var known: (length: TimeInterval, chapters: [Chapter], found: [SkipPart])?
    /// Where the credits begin, as whoever counts what is watched has heard it.
    @ObservationIgnored private var credits: TimeInterval?
    /// The torrent's video that this is about.
    @ObservationIgnored private var file: Int?
    @ObservationIgnored private var isOtherVideo = false
    @ObservationIgnored private var videoName: String?
    @ObservationIgnored private var hasLooked = false
    /// There has been a picture.
    @ObservationIgnored private var hasShown = false
    @ObservationIgnored private let memory: MemoryNote
    /// The next film is about to take over. Nothing here is about this one any more.
    private(set) var isLeaving = false
    /// The way back to the episode that was left in its middle.
    enum WayBack { case none, alone, withControls }
    private(set) var wayBack = WayBack.none
    @ObservationIgnored private var shownAt: ContinuousClock.Instant?
    /// How long picture and sound take to go then. 0 when neither is there.
    @ObservationIgnored private(set) var fade: TimeInterval = 0

    /// The next episode's source is looked for this long before it is offered. Whoever skips the credits by hand wants it sooner than that,
    /// and a film that isn't open yet takes seconds to start.
    static let ahead: TimeInterval = 150

    /// - Parameter number: how the lists of skip times know the film. Without one only its chapters say something.
    init(model: PlayerModel, number: VideoNumber? = nil, showing: Showing? = nil, finder: SkipFinder = SkipFinder(),
         sleep: SleepTimer? = nil) {
        (self.model, self.number, self.showing, self.finder, self.sleep) = (model, number, showing, finder, sleep ?? SleepTimer())
        let previews = Previews { [weak model] in model.flatMap { FilmPictures.of($0.item, trustsServer: $0.choices.trustsServer) } }
        self.previews = previews
        memory = MemoryNote(previews: { previews.pictures.count }, film: { [weak model] in model?.held })
        help = SubtitleHelp(model: model)
        search = SubtitleSearch(film: number)
    }

    /// What the film's file is called, as far as anyone says.
    var fileName: String { videoName ?? showing?.file ?? model?.item.url.lastPathComponent ?? "" }

    /// Whether what happens is about the film, and so counts as watching it. Ask before anyone else hears of it.
    func isAboutFilm(_ report: PlayerReport) -> Bool {
        guard !isStandIn, !hasLooked, case .moved(_, let length) = report, length > 0, let model else { return !isStandIn }
        hasLooked = true
        // A link of the viewer's own is what it is, and so is a torrent.
        guard showing != nil, model.item.magnet == nil, !model.item.url.isFileURL else { return true }
        isStandIn = StandInClip.isOne(model.item.url.lastPathComponent, length: length, isKnown: number != nil)
        // A playlist can still grow.
        if !isStandIn, let expected = showing?.expectedLength, model.item.url.pathExtension.lowercased() != "m3u8", StandInClip.isTooShort(length, for: expected) {
            (isStandIn, refusal) = (true, StandInClip.shortReason)
        }
        return !isStandIn
    }

    func hears(_ report: PlayerReport) {
        if isStandIn {
            guard !hasRefused else { return }
            hasRefused = true
            // Not while the player is still telling what happened.
            Task { @MainActor [weak self] in if let self, showing?.replaceDead() != true { model?.refuse(refusal) } }
            return
        }
        switch report {
        case .moved(let time, let length): moved(to: time, of: length)
        case .ended: ended()
        case .failed:
            if !hasShown, model?.serverIsUnknown == false, model?.waitsForInternet == false { _ = showing?.replaceDead() }
        case .paused, .learned, .credits: break
        }
    }

    private func moved(to time: TimeInterval, of length: TimeInterval) {
        guard let model, !isLeaving else { return }
        if model.showing { hasShown = true }
        memory.look()
        offerWayBack()
        if finding == nil, length > 0, !isOtherVideo { find(length) }
        know(length, model.chapters)
        let isWatching = !isBusy && !model.paused && model.showing && !model.buffering
        if let place = skipper.moved(to: time, isWatching: isWatching) { return model.seek(to: place) }

        guard let showing, !isOtherVideo, sleep.choice != .atEnd, !model.repeats else { return upNext.clear() }
        guard showing.next != nil else {
            // Not before it is known that nothing follows.
            return showing.details == nil ? upNext.clear() : upNext.closes(at: time, of: length, parts: skipper.parts)
        }
        let wishes = showing.nextWishes, offer = UpNext.closing(length, skipper.parts, wishes.credits).offer
        // On the Mac the pages can be used beside the small window, and they need the core for themselves.
        if length > 0, time > offer - Self.ahead * max(1, model.choices.speed), model.smallWindow != .open || !SmallWindow.isOurs { showing.prepareNext() }
        // In a small window nobody sees that it counts.
        let isTime = upNext.moved(to: time, of: length, parts: skipper.parts, speed: model.choices.speed, alone: showing.alone,
                                  untouched: showing.untouched, isWatching: isWatching && isSeen, wishes: wishes)
        if isTime { leave(byItself: true) }
    }

    /// A wrong tap is noticed in the first seconds. After that the way back only stands with the controls, and not for long.
    private func offerWayBack() {
        guard hasShown, showing?.left != nil else { return }
        let shownAt = shownAt ?? .now, passed = shownAt.duration(to: .now)
        self.shownAt = shownAt
        let now: WayBack = passed < .seconds(8) ? .alone : passed < .seconds(60) ? .withControls : .none
        if now != wayBack { wayBack = now }
    }

    /// It asks whether anyone is still there.
    var isAsking: Bool { if case .asking = upNext.card { true } else { false } }

    private func ended() {
        let sleeps = sleep.choice == .atEnd
        if sleeps { sleep.fallsAsleep() }
        guard let showing, !isOtherVideo, !isLeaving else { return }
        guard showing.next != nil else { return upNext.clear() }
        var wishes = showing.nextWishes
        if sleeps { wishes.playsNext = false }
        if upNext.ended(alone: showing.alone, untouched: showing.untouched, isSeen: isSeen && !isBusy, wishes: wishes) { leave(byItself: true) }
    }

    /// The next episode only starts by itself for someone who has the player in front of them.
    private var isSeen: Bool { model?.onTelevision == true || !Device.appIsAway && model?.smallWindow != .open }

    // MARK: What the viewer does

    /// Someone is there.
    func touched() {
        sleep.touched()
        showing?.touched()
    }

    /// The skip button was used.
    func skip() {
        if let place = skipper.take() { model?.seek(to: place) }
    }

    func playNext() { leave(byItself: false) }
    func goOn(to episode: Episode) { leave(to: episode, byItself: false) }

    /// To the episode that was left in its middle.
    func goBack() {
        guard let showing, showing.left != nil else { return }
        leave { showing.goBack() }
    }

    private func leave(to episode: Episode? = nil, byItself: Bool) {
        guard let showing, let episode = episode ?? showing.next else { return }
        // At its end nobody has left it by mistake.
        let from: (place: TimeInterval, length: TimeInterval)? = model.flatMap { $0.phase == .ended ? nil : ($0.time, $0.duration) }
        leave(byItself: byItself) { showing.goOn(to: episode, byItself: byItself, from: from) }
    }

    private func leave(byItself: Bool = false, _ goOn: @escaping @MainActor () -> Void) {
        guard !isLeaving else { return }
        if let model, model.showing, !model.paused, model.phase != .ended { fade = byItself ? 0.24 : 0.12 }
        isLeaving = true
        upNext.clear()
        showing?.leftAt = .now
        // Not while the player is still telling what happened.
        Task { @MainActor [model, sleep, memory, fade] in
            let steps = Int((fade / 0.03).rounded())
            for step in 0..<steps {
                // The sleep timer has it already.
                if !sleep.isFading { model?.fade(to: 1 - Double(step + 1) / Double(steps)) }
                try? await Task.sleep(for: .milliseconds(30))
            }
            memory.close()
            // The last one lets go of the sound before the next one takes it.
            SystemPlayback.expectMore()
            model?.close()
            sleep.model = nil
            goOn()
        }
    }

    /// What there is over the film, or in its place, once it is over.
    enum Over: Equatable { case nothing, next, after }

    /// - Parameters:
    ///   - card: what `upNext` offers.
    ///   - hasNext: something follows. It can be gone from there already while the player leaves for it.
    ///   - isKnown: a film, or a series whose episodes are known.
    static func over(hasEnded: Bool, isLeaving: Bool, card: UpNext.Card?, hasNext: Bool, isKnown: Bool) -> Over {
        guard hasEnded, !isLeaving else { return .nothing }
        switch card {
        case .next, .asking: return .next
        case .over, nil: return !hasNext && isKnown ? .after : .nothing
        }
    }

    // MARK: What is known about this film

    /// Another video of the same torrent is about to play, which the lists were not asked about.
    func plays(_ video: TorrentFile) {
        if file == nil { file = video.index }
        isOtherVideo = video.index != file
        videoName = video.name
        search.close()
        search = SubtitleSearch(film: isOtherVideo ? nil : number)
        finding?.cancel()
        (finding, found, known) = (nil, [], nil)
    }

    func close() {
        finding?.cancel()
        help.stop()
        memory.close()
        previews.close()
        search.close()
    }

    private func find(_ length: TimeInterval) {
        guard let number else { return finding = Task {} }
        finding = Task { @MainActor [weak self, finder] in
            for await parts in finder.parts(of: number, length: length) {
                guard !Task.isCancelled else { return }
                self?.found = parts
            }
        }
    }

    /// Looks at the marks again only when there are new ones. This runs several times a second.
    private func know(_ length: TimeInterval, _ chapters: [Chapter]) {
        if let known, abs(known.length - length) < 1, known.chapters == chapters, known.found == found { return }
        known = (length, chapters, found)
        let isAnime = number?.isAnime ?? false || found.contains { $0.source == SkipList.aniSkip.rawValue }
        skipper.knows(SkipVote.all(found, chapters, length: length, isAnime: isAnime), length: length, isSeries: number?.isSeries ?? false)
        let credits = UpNext.credits(length, skipper.parts)
        guard credits != self.credits else { return }
        self.credits = credits
        model?.onReport?(.credits(credits))
    }
}
