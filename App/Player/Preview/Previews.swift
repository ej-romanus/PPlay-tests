import CoreGraphics
import Foundation
import Observation

/// Pictures of the film for as long as a finger is on the timeline. The film is only opened a second time for someone who
/// really looks for a place, and closed again a while later.
@MainActor @Observable
final class Previews {
    var scrub: Scrub? {
        didSet {
            guard scrub != oldValue else { return }
            if oldValue == nil { latest = nil }
            look()
        }
    }
    /// By the second they are of.
    private(set) var pictures: [Int: CGImage] = [:]
    /// This film has none, or its server wants no second connection.
    private(set) var isOff = false
    /// The last one that came while this finger is down.
    private(set) var latest: CGImage?

    @ObservationIgnored private let open: () -> PictureTaker?
    @ObservationIgnored private let patience: Duration
    @ObservationIgnored private let rest: Duration
    @ObservationIgnored private let grudge: Duration
    @ObservationIgnored private var taker: PictureTaker?
    @ObservationIgnored private var working: Task<Void, Never>?
    @ObservationIgnored private var resting: Task<Void, Never>?
    @ObservationIgnored private var forgiving: Task<Void, Never>?
    /// In the order they came.
    @ObservationIgnored private var kept: [Int] = []
    /// How many in a row didn't come.
    @ObservationIgnored private var missed = 0

    private static let most = 60

    /// - Parameters:
    ///   - patience: a tap on the timeline is over before this.
    ///   - rest: how long the film stays open for the next finger.
    ///   - grudge: how long it does without, when pictures that used to come stay away.
    init(patience: Duration = .milliseconds(120), rest: Duration = .seconds(30), grudge: Duration = .seconds(20), open: @escaping () -> PictureTaker?) {
        (self.patience, self.rest, self.grudge, self.open) = (patience, rest, grudge, open)
    }

    /// The picture for one finger. Until it is there, the last one.
    var current: CGImage? { scrub?.places.first.flatMap { pictures[$0] } ?? latest }

    func close() {
        working?.cancel()
        resting?.cancel()
        forgiving?.cancel()
        letGo()
        isOff = true
    }

    private var wanted: Int? { scrub?.places.first { pictures[$0] == nil } }

    private func look() {
        guard !isOff else { return }
        if scrub == nil { return comeToRest() }
        resting?.cancel()
        guard working == nil, wanted != nil else { return }
        working = Task {
            try? await Task.sleep(for: patience)
            while !Task.isCancelled, !isOff, let place = wanted {
                guard let taker = taker ?? open() else {
                    isOff = true
                    break
                }
                self.taker = taker
                let picture = await taker.picture(at: place)
                guard !Task.isCancelled else { break }
                keep(picture, of: place)
            }
            working = nil
            if scrub == nil { comeToRest() }
        }
    }

    private func keep(_ picture: CGImage?, of place: Int) {
        guard let picture else {
            missed += 1
            if missed >= 3 {
                isOff = true
                letGo()
                // The film has pictures, so it was the connection.
                if !kept.isEmpty { forgive() }
            }
            return
        }
        missed = 0
        pictures[place] = picture
        kept.append(place)
        if kept.count > Self.most { pictures[kept.removeFirst()] = nil }
        if scrub != nil { latest = picture }
    }

    private func forgive() {
        forgiving = Task { [grudge] in
            try? await Task.sleep(for: grudge)
            guard !Task.isCancelled else { return }
            (isOff, missed) = (false, 0)
            look()
        }
    }

    private func comeToRest() {
        resting?.cancel()
        resting = Task { [rest] in
            try? await Task.sleep(for: rest)
            if !Task.isCancelled { letGo() }
        }
    }

    private func letGo() {
        taker?.stop()
        taker = nil
    }
}
