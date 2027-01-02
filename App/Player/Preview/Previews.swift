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
            if oldValue == nil { fresh = [] }
            look()
        }
    }
    /// Where a swipe across the film would take it.
    var sweep: Scrub? {
        didSet {
            guard sweep != oldValue else { return }
            if oldValue == nil, scrub == nil { fresh = [] }
            look()
        }
    }
    /// Where a pointer rests on the timeline, before anyone presses.
    var glance: Scrub? {
        didSet {
            guard glance != oldValue else { return }
            if oldValue == nil, scrub == nil, sweep == nil { fresh = [] }
            look()
        }
    }
    /// Where the timeline was let go, with the picture it showed, until the film is there.
    struct Landing {
        let scrub: Scrub
        let picture: CGImage?
    }
    private(set) var landing: Landing?
    /// By the second they are of.
    private(set) var pictures: [Int: CGImage] = [:]
    /// This film has none, or its server wants no second connection.
    private(set) var isOff = false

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
    /// What came since this finger is down.
    @ObservationIgnored private var fresh: Set<Int> = []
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
    private var place: Scrub? { scrub ?? sweep ?? glance }

    /// This close, another picture says where one is, too.
    private static let near = 30.0

    /// The picture for one finger. Until it is there, the nearest, but none from far away that an earlier finger left.
    var current: CGImage? {
        guard let place, let wanted = place.places.first else { return nil }
        if let picture = pictures[wanted] { return picture }
        func nearest(_ seconds: some Sequence<Int>) -> Int? { seconds.min { Self.way(from: $0, to: place) < Self.way(from: $1, to: place) } }
        if let there = nearest(kept), Self.way(from: there, to: place) <= Self.near { return pictures[there] }
        return nearest(fresh).flatMap { pictures[$0] }
    }

    private static func way(from second: Int, to place: Scrub) -> Double { abs(Double(second) - place.to) }

    /// The finger let go there, and the film is on its way.
    func lands(_ scrub: Scrub) {
        self.scrub = scrub
        landing = Landing(scrub: scrub, picture: current)
    }

    func hasLanded() { if landing != nil { landing = nil } }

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
        hasLanded()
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
            try? await Task.sleep(for: scrub == nil && sweep == nil && listed.isEmpty ? glancing : patience)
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
        if self.place?.places.contains(place) == true { fresh.insert(place) }
        if kept.count > Self.most { dropOne() }
    }

    /// The farthest from the finger, but nothing that is wanted now, or it would be fetched again without end. With nobody there, the oldest.
    private func dropOne() {
        let place = place, wanted = Set(listed + (place?.places ?? []))
        let far = place.flatMap { place in
            kept.indices.filter { !wanted.contains(kept[$0]) }.max { Self.way(from: kept[$0], to: place) < Self.way(from: kept[$1], to: place) }
        }
        let gone = kept.remove(at: far ?? 0)
        pictures[gone] = nil
        fresh.remove(gone)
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
