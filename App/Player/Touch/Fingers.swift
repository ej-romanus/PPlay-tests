import Foundation
import Observation
import SwiftUI

/// What fingers, a trackpad and a keyboard do with the film, and what the screen says about it meanwhile.
@MainActor @Observable
final class Fingers {
    enum Shown: Equatable {
        /// So many seconds in all, for as long as the taps keep coming. Below 0 for back.
        case skipped(Int)
        /// A finger moves through the film, and hasn't let go.
        case moving(from: TimeInterval, to: TimeInterval)
        case brightness(Double), volume(Double)
        /// Faster for as long as a finger holds, or for good.
        case fast(stays: Bool)
        case paused(Bool)
        case word(String)
    }

    enum Loop: Equatable {
        case from(TimeInterval)
        case between(TimeInterval, TimeInterval)
    }

    private(set) var shown: Shown?
    /// A finger moves through the film, so nothing else may. Apart from `shown`, which changes with every move of the finger.
    private(set) var isMoving = false
    /// Where that finger would take it.
    var movesTo: TimeInterval? { if case .moving(_, let to) = shown { to } else { nil } }
    /// Fingers have the picture itself, and nothing else is on the screen meanwhile.
    private(set) var isCarried = false
    /// How many points a finger is past the end of the brightness or volume. Below 0 at the lower one.
    private(set) var past = 0.0
    /// Only the button that unlocks it takes touches.
    private(set) var isLocked: Bool
    private(set) var showsUnlock = false
    /// Where the film was before it was moved far.
    private(set) var cameFrom: TimeInterval?
    /// Set from outside only for another source of the same film.
    var loop: Loop?

    @ObservationIgnored private let model: PlayerModel
    @ObservationIgnored let levels: Levels?
    /// A light tap from the device.
    @ObservationIgnored var feel: () -> Void = {}
    /// The film was swiped away.
    @ObservationIgnored var leave: () -> Void = {}
    /// The speed of a holding finger stays, so it is the viewer's choice from now on.
    @ObservationIgnored var keeps: () -> Void = {}
    @ObservationIgnored let picture = HeldPicture()

    @ObservationIgnored private var hiding: Task<Void, Never>?
    @ObservationIgnored private var hidingUnlock: Task<Void, Never>?
    @ObservationIgnored private var forgetting: Task<Void, Never>?
    /// While a finger holds, and whether it slid up.
    @ObservationIgnored private var speedBefore: Double?
    @ObservationIgnored private var keepsSpeed = false
    @ObservationIgnored private var swipe: Swipe?
    @ObservationIgnored private var swipeBegan = 0.5
    @ObservationIgnored private var mayLeave = false
    /// How far down the picture is, and whether it was ever far enough to close.
    @ObservationIgnored private var down = 0.0
    @ObservationIgnored private var wasFar = false
    @ObservationIgnored private var pinch: Pinch?
    @ObservationIgnored private var wouldFill = false
    /// Where the finger was when it became clear what it does, and what that was then.
    @ObservationIgnored private var origin = CGPoint.zero
    @ObservationIgnored private var start = 0.0
    @ObservationIgnored private var stop = EndStop(at: 0.5)
    @ObservationIgnored private var lastSubtitles: Int?
    /// The last speed that wasn't the usual one.
    @ObservationIgnored private var lastSpeed = 1.5

    static let fast = 2.0

    init(model: PlayerModel, levels: Levels? = nil, isLocked: Bool = false) {
        (self.model, self.levels, self.isLocked) = (model, levels, isLocked)
    }

    private func show(_ next: Shown, for time: Duration? = nil) {
        hiding?.cancel()
        shown = next
        guard let time else { return }
        hiding = Task { [weak self] in
            try? await Task.sleep(for: time)
            if !Task.isCancelled { self?.shown = nil }
        }
    }

    /// - Parameter time: as long as it takes to read, if nothing else is said.
    func say(_ word: String, for time: Duration? = nil) { show(.word(word), for: time ?? Self.reading(word)) }

    static func reading(_ word: String) -> Duration { .seconds(min(5, max(1.6, 0.8 + 0.055 * Double(word.count)))) }

    // MARK: Taps

    /// - Parameter part: from 0 at the left edge to 1 at the right.
    /// - Returns: false when it did nothing, and is for the controls.
    func tapped(at part: Double) -> Bool {
        if isLocked {
            offerUnlock()
            return true
        }
        guard isSkipping(at: part), let side = Swipe.side(at: part) else { return false }
        skip(side)
        return true
    }

    func tappedTwice(at part: Double) {
        guard !isLocked else { return offerUnlock() }
        if let side = Swipe.side(at: part) { skip(side) } else { togglePlay() }
    }

    /// Every further tap there counts for as long as the last skip shows.
    func isSkipping(at part: Double) -> Bool {
        guard let side = Swipe.side(at: part) else { return false }
        return skipped(side) != nil
    }

    /// So many seconds in all that way, while a skip shows.
    func skipped(_ way: Int) -> Int? {
        if case .skipped(let sum) = shown, sum.signum() == way { sum } else { nil }
    }

    /// - Parameters:
    ///   - way: 1 for forward, -1 for back.
    ///   - feels: not for a button, which one feels already.
    func skip(_ way: Int, feels: Bool = true) {
        guard !isLocked, model.takesSkips else { return }
        let step = PlaybackSettings.skipStep * way
        let sum = step + (skipped(way) ?? 0)
        model.skip(TimeInterval(step))
        if feels { feel() }
        show(.skipped(sum), for: .seconds(0.9))
    }

    func togglePlay() {
        guard !isLocked else { return }
        model.togglePlay()
        feel()
        show(.paused(model.paused), for: .seconds(0.6))
    }

    // MARK: Holding for double speed

    func holds() {
        guard !isLocked, PlaybackSettings.holdsForSpeed, speedBefore == nil, model.phase == .ready, !model.paused,
              model.choices.speed < Self.fast else { return }
        (speedBefore, keepsSpeed) = (model.choices.speed, false)
        model.setSpeed(Self.fast)
        feel()
        show(.fast(stays: false))
    }

    /// - Parameter up: how far the finger is above where it began to hold.
    func holds(up: Double) {
        guard speedBefore != nil, !keepsSpeed, up >= 40 else { return }
        keepsSpeed = true
        keeps()
        feel()
        show(.fast(stays: true))
    }

    func letsGo() {
        guard let speedBefore else { return }
        self.speedBefore = nil
        if keepsSpeed { return show(.fast(stays: true), for: .seconds(1.2)) }
        model.setSpeed(speedBefore)
        if shown == .fast(stays: false) { shown = nil }
    }

    /// The speed that the viewer chose, and not the one that only lasts for as long as a finger holds.
    var chosenSpeed: Double { speedBefore.flatMap { keepsSpeed ? nil : $0 } ?? model.choices.speed }

    // MARK: Swipes

    /// - Parameter mayLeave: the picture is there to be swiped away, and nothing lies over it.
    func swipeBegins(at part: Double, mayLeave: Bool = false) {
        swipe = nil
        Feel.ready()
        (swipeBegan, self.mayLeave) = (part, mayLeave)
    }

    /// - Parameters: how far the finger has come, to the right and down, and how wide the film's area is.
    func swipes(x: Double, y: Double, width: Double) {
        guard !isLocked, speedBefore == nil else { return }
        if swipe == nil {
            guard let next = Swipe.begins(x: x, y: y, at: swipeBegan, changesLevels: PlaybackSettings.swipesForLevels, leaves: mayLeave),
                  begin(next) else { return }
            origin = CGPoint(x: x, y: y)
        }
        let x = x - origin.x, y = y - origin.y
        switch swipe {
        case .across:
            show(.moving(from: start, to: Swipe.stays(x: x) ? start : Swipe.place(from: start, x: x, width: width, duration: model.duration)))
        case .brightness:
            let level = Swipe.level(from: start, y: y)
            levels?.brightness = level
            show(.brightness(level))
            meets(level, y)
        case .volume:
            let level = Swipe.level(from: start, y: y)
            setVolume(level)
            meets(level, y)
        case .away:
            down = picture.follows(x: x, y: y)
            guard down >= Swipe.far, !wasFar else { return }
            wasFar = true
            feel()
        case nil: break
        }
    }

    private func begin(_ next: Swipe) -> Bool {
        switch next {
        case .across:
            guard model.duration > 0, model.takesSkips else { return false }
            start = model.time
            isMoving = true
            feel()
        case .brightness:
            guard let brightness = levels?.brightness else { return false }
            start = brightness
            stop = EndStop(at: start)
        case .volume:
            levels?.open()
            start = volume
            stop = EndStop(at: start)
        case .away:
            (down, wasFar) = (0, false)
            picture.begins()
            carry(true)
        }
        swipe = next
        return true
    }

    /// The end of a level gives way a little, and one feels it.
    private func meets(_ level: Double, _ y: Double) {
        let past = Swipe.past(from: start, y: y)
        if past != self.past { self.past = past }
        if stop.reaches(level) { feel() }
    }

    /// What lies over the film goes and comes back with it.
    private func carry(_ isCarried: Bool) { withAnimation(.easeOut(duration: 0.16)) { self.isCarried = isCarried } }

    /// - Parameters:
    ///   - isMeant: false when the system took the finger.
    ///   - speed: down, as it let go.
    func swipeEnds(isMeant: Bool = true, speed: Double = 0) {
        defer { swipe = nil }
        switch swipe {
        case .across:
            isMoving = false
            guard case .moving(let from, let to) = shown else { return }
            shown = nil
            guard isMeant, from != to else { return }
            let now = model.time
            model.drag(to: to)
            moved(from: now)
        case .brightness, .volume:
            if swipe == .volume { levels?.close() }
            if past != 0 { withAnimation(.spring(duration: 0.3, bounce: 0.2)) { past = 0 } }
            if let shown { show(shown, for: .seconds(0.5)) }
        case .away:
            if isMeant, Swipe.leaves(y: down, speed: speed) {
                picture.goes(then: leave) { [weak self] in self?.carry(false) }
            } else {
                picture.comesBack(speed: speed)
                carry(false)
            }
        case nil: break
        }
    }

    // MARK: Two fingers

    /// - Parameter mayMove: the picture is there, and nothing lies over it. Otherwise it only changes once they let go.
    func pinchBegins(mayMove: Bool) {
        Feel.ready()
        pinch = isLocked || !mayMove ? nil : picture.pinchBegins(fills: model.choices.fills)
        guard pinch != nil else { return }
        wouldFill = model.choices.fills
        carry(true)
    }

    func pinches(_ scale: Double) {
        guard let pinch else { return }
        picture.pinches(to: pinch.scale(scale))
        guard pinch.ends(scale) != wouldFill else { return }
        wouldFill.toggle()
        feel()
    }

    /// - Parameter speed: how much larger it would be after a second.
    func pinchEnds(_ scale: Double, speed: Double = 0, isMeant: Bool = true) {
        let isClear = isMeant && (scale > 1.12 || scale < 0.88)
        guard let pinch else {
            if isClear { setFills(scale > 1) }
            return
        }
        self.pinch = nil
        let fills = isMeant ? pinch.ends(scale, speed: speed) : pinch.fills
        picture.settles(at: pinch.end(fills: fills)) { [weak self] in
            guard let self else { return }
            if isClear || fills != pinch.fills { setFills(fills) }
            carry(false)
        }
    }

    // MARK: Sound

    /// The device's own, or else the film's.
    private var volume: Double { levels?.volume ?? model.choices.volume }

    private func setVolume(_ volume: Double) {
        if levels?.volume != nil {
            levels?.volume = volume
            if model.choices.volume == 0 { model.setVolume(1) }
        } else {
            model.setVolume(volume)
            #if os(macOS)
            Volume.saved = model.choices.volume
            #endif
        }
        show(.volume(volume))
    }

    private func louder(by step: Double) {
        levels?.open()
        setVolume(min(1, max(0, volume + step)))
        levels?.close()
        if let shown { show(shown, for: .seconds(1)) }
    }

    // MARK: Back to where it was

    /// The film has just gone to another place. A long way off, it offers to go back.
    func moved(from place: TimeInterval) {
        forgetting?.cancel()
        guard abs(model.time - place) >= 30 else { return cameFrom = nil }
        cameFrom = place
        forgetting = Task { [weak self] in
            // The way back is only offered once the film is there.
            for _ in 0..<24 where self?.model.isLanding == true && !Task.isCancelled { try? await Task.sleep(for: .milliseconds(250)) }
            try? await Task.sleep(for: .seconds(5))
            if !Task.isCancelled { self?.cameFrom = nil }
        }
    }

    func goBack() {
        guard let cameFrom else { return }
        forgetting?.cancel()
        self.cameFrom = nil
        model.seek(to: cameFrom)
        feel()
    }

    // MARK: Lock

    func lock() {
        letsGo()
        isLocked = true
        feel()
        offerUnlock()
    }

    func unlock() {
        guard isLocked else { return }
        hidingUnlock?.cancel()
        (isLocked, showsUnlock) = (false, false)
        feel()
    }

    func offerUnlock() {
        showsUnlock = true
        hidingUnlock?.cancel()
        // Nobody could find it again without seeing the screen.
        guard !Device.readsScreenAloud else { return }
        hidingUnlock = Task { [weak self] in
            try? await Task.sleep(for: .seconds(3))
            if !Task.isCancelled { self?.showsUnlock = false }
        }
    }

    /// A finger is on the button.
    func keepsUnlock() { hidingUnlock?.cancel() }

    /// It let go too early.
    func letsUnlockGo() { if isLocked { offerUnlock() } }

    // MARK: Keys

    /// Does nothing for a key that is about more than the film.
    func press(_ key: FilmKey) {
        switch key {
        case .play: togglePlay()
        case .back: skip(-1)
        case .forward: skip(1)
        case .louder: louder(by: 1.0 / 16)
        case .quieter: louder(by: -1.0 / 16)
        case .mute:
            model.setVolume(model.choices.volume > 0 ? 0 : 1)
            say(model.choices.volume > 0 ? tr("Sound on") : tr("Sound off"))
        case .slower: changeSpeed(to: PlayerModel.speeds.last { $0 < model.choices.speed - 0.01 })
        case .faster: changeSpeed(to: PlayerModel.speeds.first { $0 > model.choices.speed + 0.01 })
        case .skip: nextSubtitles()
        case .lastChapter: changeChapter(by: -1)
        case .nextChapter: changeChapter(by: 1)
        case .subtitles: toggleSubtitles()
        case .sound: nextSound()
        case .earlier: moveSubtitles(by: -0.1)
        case .later: moveSubtitles(by: 0.1)
        case .fill: setFills(!model.choices.fills)
        case .window: if model.smallWindow != .unavailable { model.toggleSmallWindow() } else { say(tr("Picture in Picture isn’t possible here")) }
        case .frame: model.step(1)
        case .lastFrame: model.step(-1)
        case .loop: markLoop()
        case .next, .episodes, .statistics, .take, .close: break
        }
    }

    /// What holding a button of the player does, so that nobody has to open its panel for that.
    func hold(_ button: PlayerButton, sleep: SleepTimer) {
        guard !isLocked else { return }
        switch button {
        case .speed:
            let now = model.choices.speed
            if now != 1 { lastSpeed = now }
            changeSpeed(to: now == 1 ? lastSpeed : 1)
        case .tracks: toggleSubtitles()
        case .picture:
            guard model.pictureName != nil else { return say(tr("The picture is as it was made")) }
            model.showOriginalBriefly()
            say(tr("As it was made, for 3 seconds"))
        case .chapters: changeChapter(by: 1)
        case .moment: markLoop()
        case .sleep:
            sleep.set(sleep.choice == nil ? .minutes(30) : nil)
            say(sleep.choice == nil ? tr("Sleep timer off") : tr("Sleep in 30 minutes"))
        case .sources, .lock, .episodes, .next, .airplay, .window, .fill, .turn: break
        }
    }

    /// So many tenths into the film.
    func jump(toTenth tenth: Int) {
        guard !isLocked, model.takesSkips, model.duration > 0 else { return }
        go(to: model.duration * Double(tenth) / 10)
    }

    private func go(to place: TimeInterval) {
        let before = model.time
        model.seek(to: place)
        moved(from: before)
    }

    /// Back goes to this one's own start first, unless it has only just begun.
    private func changeChapter(by way: Int) {
        guard model.takesSkips else { return }
        let all = model.chapters, now = model.time
        guard all.count > 1 else { return say(tr("No chapters here")) }
        guard let place = way > 0 ? all.firstIndex(where: { $0.start > now + 0.5 }) : all.lastIndex(where: { $0.start < now - 3 }) ?? 0 else {
            return say(tr("This is the last chapter"))
        }
        go(to: all[place].start)
        say(all[place].title.isEmpty ? tr("Chapter \(place + 1)") : all[place].title)
    }

    func setFills(_ fills: Bool) {
        guard !isLocked else { return }
        model.setFills(fills)
        say(fills ? tr("Fills the screen") : tr("Shows the whole picture"))
    }

    private func changeSpeed(to speed: Double?) {
        guard let speed else { return }
        model.setSpeed(speed)
        say(tr("Speed \(PlayerWords.speed(speed))"))
    }

    private func select(_ track: PlayerTrack?) {
        // As their list calls it, before the choice changes that.
        let name = track.map { ToldTrack.all(model.listedSubtitles)[$0.id]?.words ?? $0.name }
        model.selectSubtitles(track?.id ?? 0)
        say(name.map { tr("Subtitles: \($0)") } ?? tr("Subtitles off"))
    }

    private func toggleSubtitles() {
        let tracks = model.subtitles
        guard !tracks.isEmpty else { return say(tr("No subtitles here")) }
        if let now = tracks.first(where: \.selected) {
            lastSubtitles = now.id
            select(nil)
        } else if let last = tracks.first(where: { $0.id == lastSubtitles }) ?? model.readableSubtitles {
            select(last)
        } else {
            say(tr("No subtitles in your language"))
        }
    }

    /// Through those that the panel lists, and then off. Add-ons can find hundreds, each of which would be fetched on the way.
    private func nextSubtitles() {
        var tracks = TrackOrder.sorted(model.listedSubtitles, by: model.orderOfSubtitles(startsAtChosen: false))
        if tracks.isEmpty { tracks = [model.readableSubtitles].compactMap { $0 } }
        guard !tracks.isEmpty else { return say(model.subtitles.isEmpty ? tr("No subtitles here") : tr("No subtitles in your language")) }
        let next = (tracks.firstIndex(where: \.selected) ?? -1) + 1
        select(next < tracks.count ? tracks[next] : nil)
    }

    private func nextSound() {
        let tracks = model.audio
        guard tracks.count > 1 else { return say(tr("There is only one audio track")) }
        let next = tracks[((tracks.firstIndex(where: \.selected) ?? -1) + 1) % tracks.count]
        model.selectAudio(next.id)
        say(tr("Audio: \(ToldTrack.all(tracks)[next.id]?.words ?? next.name)"))
    }

    private func moveSubtitles(by step: Double) {
        model.setSubtitleDelay(model.choices.subtitleDelay + step)
        let delay = model.choices.subtitleDelay, seconds = abs(delay).formatted(.number.precision(.fractionLength(1)))
        say(delay == 0 ? tr("Subtitles on time") : delay < 0 ? tr("Subtitles \(seconds) s earlier") : tr("Subtitles \(seconds) s later"))
    }

    // MARK: Loop

    /// The first time it starts here, then it ends here, and then there is none.
    private func markLoop() {
        guard model.phase == .ready else { return }
        switch loop {
        case nil:
            loop = .from(model.time)
            say(tr("The part starts here"))
        case .from(let start):
            let from = min(start, model.time), to = max(start, model.time)
            guard to - from >= 0.5 else { return say(tr("Too short to repeat")) }
            loop = .between(from, to)
            model.seek(to: from)
            say(tr("Repeating this part"))
        case .between:
            loop = nil
            say(tr("No longer repeating"))
        }
    }

    /// Goes back at the loop's end. Someone who has moved the film out of it isn't pulled in again.
    func plays(at time: TimeInterval) {
        if case .between(let from, let to) = loop, time >= to, time < to + 2, !model.paused { model.seek(to: from) }
    }
}
