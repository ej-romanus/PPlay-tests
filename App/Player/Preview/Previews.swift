import CoreGraphics
import Foundation
import Observation

/// Pictures of the film for as long as a finger or a pointer is on the timeline, and for the list of chapters. The film is only
/// opened a second time for someone who really looks for a place, and closed again a while later.
@MainActor @Observable
final class Previews {
    var scrub: Scrub? {
        didSet {
            guard scrub != oldValue else { return }
            if oldValue == nil { latest = nil }
            look()
        }
    }
    /// Where a pointer rests on the timeline, before anyone presses.
    var glance: Scrub? {
        didSet {
            guard glance != oldValue else { return }
            if oldValue == nil, scrub == nil { latest = nil }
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
    @ObservationIgnored private let glancing: Duration
    @ObservationIgnored private let rest: Duration
    @ObservationIgnored private let grudge: Duration
    @ObservationIgnored private var taker: PictureTaker?
    @ObservationIgnored private var working: Task<Void, Never>?
    @ObservationIgnored private var resting: Task<Void, Never>?
    @ObservationIgnored private var forgiving: Task<Void, Never>?
    /// In the order they came.
    @ObservationIgnored private var kept: [Int] = []
    /// What a list wants, from its top.
    @ObservationIgnored private var listed: [Int] = []
    /// Of these there is none.
    @ObservationIgnored private var none: Set<Int> = []
    /// How many in a row didn't come.
    @ObservationIgnored private var missed = 0

    private static let most = 60

    /// - Parameters:
    ///   - patience: a tap on the timeline is over before this.
    ///   - glancing: a pointer on its way to somewhere else has left the timeline before this.
    ///   - rest: how long the film stays open for the next finger.
    ///   - grudge: how long it does without, when pictures that used to come stay away.
    init(patience: Duration = .milliseconds(120), glancing: Duration = .milliseconds(250), rest: Duration = .seconds(30), grudge: Duration = .seconds(20),
         open: @escaping () -> PictureTaker?) {
        (self.patience, self.glancing, self.rest, self.grudge, self.open) = (patience, glancing, rest, grudge, open)
    }

    /// The finger, or else the pointer.
    private var place: Scrub? { scrub ?? glance }

    /// The picture for one finger. Until it is there, the last one.
    var current: CGImage? { place?.places.first.flatMap { pictures[$0] } ?? latest }

    /// For the lines of a list that can be seen, or none once it is gone. Whoever is on the timeline comes first.
    func want(_ places: [Int]) {
        guard places != listed else { return }
        listed = places
        look()
    }

    func close() {
        working?.cancel()
        resting?.cancel()
        forgiving?.cancel()
        letGo()
        isOff = true
    }

    private var wanted: Int? { place?.places.first { pictures[$0] == nil } ?? listed.first { pictures[$0] == nil && !none.contains($0) } }
    private var isIdle: Bool { place == nil && listed.isEmpty }

    private func look() {
        guard !isOff else { return }
        if isIdle { return comeToRest() }
        resting?.cancel()
        guard working == nil, wanted != nil else { return }
        working = Task {
            try? await Task.sleep(for: scrub == nil && listed.isEmpty ? glancing : patience)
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
            if isIdle { comeToRest() }
        }
    }

    private func keep(_ picture: CGImage?, of place: Int) {
        guard let picture else {
            // The start of a chapter can be a place without one. The next line may still have its own.
            if self.place?.places.contains(place) != true { none.insert(place) }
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
        if self.place?.places.contains(place) == true { latest = picture }
    }

    private func forgive() {
        forgiving = Task { [grudge] in
            try? await Task.sleep(for: grudge)
            guard !Task.isCancelled else { return }
            (isOff, missed, none) = (false, 0, [])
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
