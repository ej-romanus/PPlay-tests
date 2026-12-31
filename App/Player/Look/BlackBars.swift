import AVFoundation

/// Black that is part of a film's own pictures, as parts of their height and width. A film from a Blu-ray is always stored as 16:9,
/// so a wider one has bars above and below it, and an old series often has them at its sides.
struct BlackBars: Equatable {
    var top = 0.0, bottom = 0.0, left = 0.0, right = 0.0

    /// The film goes up to all of its edges.
    static let nothing = BlackBars()

    /// Where the film itself is, in a picture of this size.
    func film(in size: CGSize) -> CGRect {
        CGRect(x: size.width * left, y: size.height * top, width: size.width * (1 - left - right), height: size.height * (1 - top - bottom))
    }

    /// What is black at the edges of a picture, or `nil` if it says nothing: it is dark, or what is in it has no straight edges.
    init?(of picture: CVPixelBuffer) {
        guard let seen = Self.look(at: picture) else { return nil }
        self = seen
    }

    init(top: Double = 0, bottom: Double = 0, left: Double = 0, right: Double = 0) { (self.top, self.bottom, self.left, self.right) = (top, bottom, left, right) }
}

extension BlackBars {
    /// Whether something other than black is where these bars are. Then they are none after all: a film that changes its shape, or words in them.
    func hold(in picture: CVPixelBuffer) -> Bool {
        Self.read(picture) { dots in
            // Next to the film a little of it spills over.
            let rows = max(0, Int(top * Double(dots.height)) - 4), below = max(0, Int(bottom * Double(dots.height)) - 4)
            let columns = max(0, Int(left * Double(dots.width)) - 4), beside = max(0, Int(right * Double(dots.width)) - 4)
            func isBlack(_ xs: Range<Int>, _ ys: Range<Int>) -> Bool {
                var lit = 0
                for y in stride(from: ys.lowerBound, to: ys.upperBound, by: 2) {
                    for x in stride(from: xs.lowerBound, to: xs.upperBound, by: 4) where dots[x, y] > Self.black + 8 { lit += 1 }
                    if lit > 12 { return false }
                }
                return true
            }
            return isBlack(0..<dots.width, 0..<rows) && isBlack(0..<dots.width, dots.height - below..<dots.height)
                && isBlack(0..<columns, 0..<dots.height) && isBlack(dots.width - beside..<dots.width, 0..<dots.height)
        } ?? true
    }

    /// Of 255. Video has its black at 16, and compression leaves a little on it.
    private static let black = 20

    private struct Dots {
        let base: UnsafeRawPointer, width: Int, height: Int, stride: Int, isDeep: Bool
        subscript(x: Int, y: Int) -> Int {
            let row = base + y * stride
            return isDeep ? Int(row.load(fromByteOffset: x * 2, as: UInt16.self) >> 8) : Int(row.load(fromByteOffset: x, as: UInt8.self))
        }
    }

    private static func read<Answer>(_ picture: CVPixelBuffer, _ look: (Dots) -> Answer?) -> Answer? {
        let format = CVPixelBufferGetPixelFormatType(picture)
        guard format == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange || format == kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
              CVPixelBufferLockBaseAddress(picture, .readOnly) == kCVReturnSuccess else { return nil }
        defer { CVPixelBufferUnlockBaseAddress(picture, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddressOfPlane(picture, 0) else { return nil }
        let dots = Dots(base: base, width: CVPixelBufferGetWidthOfPlane(picture, 0), height: CVPixelBufferGetHeightOfPlane(picture, 0),
                        stride: CVPixelBufferGetBytesPerRowOfPlane(picture, 0), isDeep: format == kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange)
        return dots.width >= 64 && dots.height >= 64 ? look(dots) : nil
    }

    private static func look(at picture: CVPixelBuffer) -> BlackBars? {
        read(picture) { dots in
            // How many black lines there are from an edge on. The film has to begin along most of the line where they end, or it is
            // only something bright on a black picture, such as a title.
            func bar(_ lines: Int, across: Int, _ dot: (_ line: Int, _ at: Int) -> Int) -> Int? {
                let step = max(1, across / 160), most = lines * 2 / 5
                func lit(_ line: Int) -> Double {
                    var count = 0, all = 0
                    for at in Swift.stride(from: step / 2, to: across, by: step) {
                        all += 1
                        if dot(line, at) > black { count += 1 }
                    }
                    return Double(count) / Double(all)
                }
                guard let first = (0..<most).first(where: { lit($0) > 0.02 }) else { return nil }
                if first <= 2 { return 0 }
                return (first..<first + 5).contains { lit($0) > 0.6 } ? first : nil
            }
            guard let top = bar(dots.height, across: dots.width, { dots[$1, $0] }), let bottom = bar(dots.height, across: dots.width, { dots[$1, dots.height - 1 - $0] }),
                  let left = bar(dots.width, across: dots.height, { dots[$0, $1] }), let right = bar(dots.width, across: dots.height, { dots[dots.width - 1 - $0, $1] }) else { return nil }
            // They are made to be alike. If they aren't, one of them is a dark part of the film.
            guard abs(top - bottom) <= max(4, dots.height / 100), abs(left - right) <= max(4, dots.width / 100) else { return nil }
            func part(_ bar: Int, of whole: Int) -> Double { bar == 0 ? 0 : Double(bar + 1) / Double(whole) }      // the first line is often half black
            return BlackBars(top: part(top, of: dots.height), bottom: part(bottom, of: dots.height), left: part(left, of: dots.width), right: part(right, of: dots.width))
        }
    }

    fileprivate func isLike(_ other: BlackBars) -> Bool {
        [(top, other.top), (bottom, other.bottom), (left, other.left), (right, other.right)].allSatisfy { abs($0 - $1) < 0.004 }
    }
}

/// Makes up its mind about the bars from one picture after another. They are only cut away once several pictures agree, and come
/// back as soon as there is something in them.
struct BarsJudge {
    private(set) var bars = BlackBars.nothing
    /// Nothing will change any more.
    private(set) var isDone = false
    private var last: BlackBars?, since = 0.0, alike = 0, looks = 0, wasWrong = false

    /// - Parameters:
    ///   - seen: of a picture, or `nil` if it says nothing.
    ///   - time: where in the film it is, in seconds.
    mutating func see(_ seen: BlackBars?, at time: Double) {
        guard !isDone, bars == .nothing else { return }
        looks += 1
        guard let seen else {
            // Dark for minutes on end.
            if looks > 1200 { isDone = true }
            return
        }
        if let last, last.isLike(seen), time >= since { alike += 1 } else { (last, since, alike) = (seen, time, 1) }
        if seen.isLike(.nothing) {
            // A studio's sign can fill a picture whose film doesn't.
            if alike >= 160 { isDone = true }
        } else if alike >= 4, time - since >= (wasWrong ? 240 : 1.5) { bars = seen }
    }

    /// There was something in them. It can have been one card before the film, but a film that does it twice changes its shape.
    mutating func giveBack() {
        guard bars != .nothing else { return }
        (bars, last, alike, looks, isDone) = (.nothing, nil, 0, 0, wasWrong)
        wasWrong = true
    }
}

/// Looks at the pictures of a film in Apple's player for as long as bars would make it smaller. Used on the main thread only.
final class BarsWatch {
    /// The bars to cut away, whenever that changes.
    var onChange: ((BlackBars) -> Void)?
    private(set) var bars = BlackBars.nothing

    private let item: AVPlayerItem, output: AVPlayerItemVideoOutput, isPlaying: () -> Bool
    private let queue = DispatchQueue(label: "black bars", qos: .utility)
    private var judge = BarsJudge(), timer: Timer?, isLooking = false, isOn = false, isAttached = false

    init(_ item: AVPlayerItem, isDeep: Bool, isPlaying: @escaping () -> Bool) {
        self.item = item
        self.isPlaying = isPlaying
        output = AVPlayerItemVideoOutput(pixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: isDeep ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
        ])
    }

    /// Whether bars would matter now. A film that is left alone isn't looked at, and costs nothing.
    func set(on: Bool) {
        let on = on && !judge.isDone
        guard on != isOn else { return }
        isOn = on
        timer?.invalidate()
        timer = nil
        if on {
            if !isAttached { item.add(output) }
            isAttached = true
            timer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in self?.look() }
            timer?.tolerance = 0.05
        } else { rest() }
    }

    /// Lets go of the film once nothing is looked at any more. Apple's player jumps a twentieth of a second or more when it loses an output while it
    /// plays, which every film without bars did after 40 seconds (30 December). So this waits until the film stands still.
    func rest() {
        guard isAttached, !isOn, !isPlaying() else { return }
        item.remove(output)
        isAttached = false
    }

    func stop() {
        set(on: false)
        if isAttached { item.remove(output) }
        isAttached = false
        onChange = nil
    }

    private func look() {
        let time = item.currentTime()
        guard !isLooking, output.hasNewPixelBuffer(forItemTime: time), let picture = output.copyPixelBuffer(forItemTime: time, itemTimeForDisplay: nil) else { return }
        isLooking = true
        let cut = judge.bars
        queue.async { [weak self] in
            let holds = cut == .nothing || cut.hold(in: picture), seen = cut == .nothing ? BlackBars(of: picture) : nil
            DispatchQueue.main.async { self?.saw(seen, holds: holds, at: time.seconds) }
        }
    }

    private func saw(_ seen: BlackBars?, holds: Bool, at time: Double) {
        isLooking = false
        guard isOn else { return }
        if holds { judge.see(seen, at: time) } else { judge.giveBack() }
        if judge.isDone { set(on: false) }
        guard judge.bars != bars else { return }
        bars = judge.bars
        onChange?(bars)
    }
}
