import Foundation
import Observation

/// Finds the most work of Anime4K's sizes that this device keeps up with, by showing the film with each for a few seconds.
struct ShaderTrial: Equatable {
    /// One second of the film.
    struct Second: Equatable {
        /// How much of the time between two pictures it takes to draw one. `nil` where that isn't known.
        var share: Double?
        var skipped = 0
        /// The player went to lighter shaders by itself, or took them away.
        var gaveUp = false
    }

    enum Step: Equatable {
        case goOn
        /// The size to show next.
        case next(Int)
        /// The best one, or `nil` if none runs well.
        case done(Int?)
    }

    private(set) var size = 0
    private(set) var best: Int?
    private var seconds = 0
    private var bad = 0

    static let length = 8

    /// How far the whole test is, from 0 to 1.
    var part: Double { min(1, (Double(size) + Double(seconds) / Double(Self.length)) / Double(ShaderSet.sizes.count)) }

    mutating func count(_ second: Second) -> Step {
        seconds += 1
        // The first pictures of any shader are slow.
        if second.gaveUp { bad = 2 } else if seconds > 2, second.skipped > 0 || (second.share ?? 0) > 0.85 { bad += 1 }
        guard seconds >= Self.length || bad > 1 else { return .goOn }
        if bad > 1 { return .done(best) }
        best = size
        guard size < ShaderSet.sizes.count - 1 else { return .done(best) }
        (size, seconds, bad) = (size + 1, 0, 0)
        return .next(size)
    }

    private static let key = "Anime4KTrial"

    /// What came of the last one. It is the device that counts, so it is worth knowing for other films too.
    static var last: Int? {
        get { (UserDefaults.standard.object(forKey: key) as? Int).flatMap { ShaderSet.sizes.indices.contains($0) ? $0 : nil } }
        set { UserDefaults.standard.set(newValue, forKey: key) }
    }
}

/// Runs the test with the film that plays.
@MainActor @Observable
final class ShaderTrialRun {
    enum State: Equatable {
        case testing(size: Int, part: Double)
        case found(Int?)
        /// Nothing was found out, and why.
        case stopped(String)
    }

    private(set) var state = State.testing(size: 0, part: 0)
    @ObservationIgnored private var isRunning = false

    /// Until it is done, or until its task is cancelled. Then the film is shown as before.
    func run(_ model: PlayerModel, soft: Bool, every second: Duration = .seconds(1)) async {
        guard !isRunning else { return }
        isRunning = true
        defer { isRunning = false }
        if let why = Self.obstacle(model) {
            state = .stopped(why)
            return
        }
        let before = model.choices.picture
        var trial = ShaderTrial(), skipped = model.pictureLoad?.skipped ?? 0, waited = 0, result: State?
        state = .testing(size: 0, part: 0)
        model.tryPicture(Self.look(before, 0, soft))
        if model.paused { model.resume() }
        while result == nil {
            do { try await Task.sleep(for: second) } catch { break }
            // The viewer chose something else meanwhile.
            guard model.choices.picture == before else { return }
            model.refreshInfo()
            if let why = Self.obstacle(model) { result = .stopped(why); break }
            // While the film waits or the shaders are made ready, nothing can be said about them.
            guard !model.paused, !model.buffering, let now = Self.second(model, after: skipped) else {
                waited += 1
                if waited > 30 { result = .stopped(tr("The film didn’t play long enough to tell.")) }
                continue
            }
            waited = 0
            skipped = model.pictureLoad?.skipped ?? skipped
            switch trial.count(now) {
            case .goOn: break
            case .next(let size): model.tryPicture(Self.look(before, size, soft))
            case .done(let best): result = .found(best)
            }
            if result == nil { state = .testing(size: trial.size, part: trial.part) }
        }
        guard let result, case .found(let best) = result else {
            model.tryPicture(nil)
            if let result { state = result }
            return
        }
        ShaderTrial.last = best
        if let best { model.setPicture(Self.look(before, best, soft)) } else { model.tryPicture(nil) }
        state = result
    }

    private static func look(_ before: PictureLook, _ size: Int, _ soft: Bool) -> PictureLook {
        var look = before
        (look.preset, look.shaders) = (.own, ShaderSet.anime4K(size: size, soft: soft))
        return look
    }

    private static func second(_ model: PlayerModel, after skipped: Int) -> ShaderTrial.Second? {
        switch model.pictureState {
        case .lighter, .withoutBetweens, .tooMuch, .stopped: return .init(gaveUp: true)
        case .preparing, .plain, .leftAlone, .elsewhere: return nil
        case .working:
            guard let load = model.pictureLoad else { return nil }
            // It begins to count again when it begins to draw again.
            return .init(share: load.milliseconds / max(1, load.limit), skipped: max(0, load.skipped - skipped))
        }
    }

    /// Why it can't run now.
    private static func obstacle(_ model: PlayerModel) -> String? {
        if model.phase != .ready { return tr("Start a film or an episode first.") }
        if ProcessInfo.processInfo.thermalState.rawValue >= ProcessInfo.ThermalState.serious.rawValue { return tr("This device is too warm to tell. Try again when it has cooled down.") }
        if case .elsewhere(let why) = model.pictureState { return why.isEmpty ? tr("The film has to be on this screen.") : why }
        if model.isIn4K { return tr("Films in 4K need no Anime4K. Play something smaller first.") }
        if model.upscalesAnime {
            return model.isAnime ? tr("“Upscale anime” is on, so this film gets no Anime4K. Turn it off under Picture first.")
                : tr("“Upscale cartoon” is on, so this film gets no Anime4K. Turn it off under Picture first.")
        }
        return nil
    }
}
