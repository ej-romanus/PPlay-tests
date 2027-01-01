import SwiftUI

// What tells of the downloads outside their page.

/// How fast a download comes in. Connections come in bursts, and a figure that follows each of them makes the time that is left jump.
struct DownloadPace {
    private var points: [(bytes: Int64, at: ContinuousClock.Instant)] = []
    private var lastGain: ContinuousClock.Instant?
    private var mean: Double?
    private var weighs = 0.0
    private var shown: Int?

    /// Bytes per second. `nil` for the first seconds, and once nothing has come for a while.
    mutating func speed(at bytes: Int64, _ now: ContinuousClock.Instant) -> Double? {
        // It began again.
        if let last = points.last, bytes < last.bytes { self = DownloadPace() }
        if points.last.map({ bytes > $0.bytes }) ?? true { lastGain = now }
        points.append((bytes, now))
        if points.count > 30 { points.removeFirst() }
        guard let first = points.first, let lastGain else { return nil }
        guard lastGain.duration(to: now) < .seconds(15) else {
            (mean, weighs, shown) = (nil, 0, nil)
            return nil
        }
        let time = first.at.duration(to: now) / .seconds(1)
        guard time >= 8 else { return nil }
        // Of the last half minute at first, and then more and more of all of them.
        let speed = Double(bytes - first.bytes) / time
        weighs += 1
        let part = max(0.01, 1 / weighs), now = (mean ?? speed) * (1 - part) + speed * part
        mean = now
        return now
    }

    /// In steps, and it only takes the next one when that is clear, or it would go up and down.
    mutating func minutes(for missing: Int64) -> Int? {
        guard let mean, mean > 0 else { return nil }
        let minutes = Double(missing) / mean / 60
        guard minutes < 1e6 else { return nil }
        func step(_ minutes: Double) -> Double { minutes <= 10 ? 1 : minutes <= 60 ? 5 : 10 }
        if let shown = shown.map(Double.init), minutes <= shown + 0.4 * step(shown), minutes > shown - 1.2 * step(shown) { return self.shown }
        shown = max(1, Int((minutes / step(minutes)).rounded(.up) * step(minutes)))
        return shown
    }
}

extension Downloads {
    /// For the corner with the viewer's picture and for the button that leads to the downloads.
    enum Sign: Equatable {
        case none
        /// - Parameter tenths: how much of all of them is here.
        case moving(Int, tenths: Int)
        /// They need the viewer, who hasn't seen that yet.
        case failed(Int)

        init(_ items: [Download], seen: Set<String>) {
            let failed = items.filter { $0.state.isFailed && $0.again == nil && !seen.contains($0.id.uuidString) }.count
            let moving = items.filter(\.isMoving), size = moving.reduce(0) { $0 + ($1.size ?? 0) }
            guard failed == 0 else { self = .failed(failed); return }
            guard !moving.isEmpty else { self = .none; return }
            let isKnown = size > 0 && moving.allSatisfy { $0.size != nil }
            self = .moving(moving.count, tenths: isKnown ? min(10, Int(Double(moving.reduce(0) { $0 + $1.bytes }) / Double(size) * 10)) : 0)
        }

        /// "2 on their way"
        var words: String? {
            switch self {
            case .none: nil
            case .moving(let count, _): tr("\(count: count) on their way")
            case .failed(let count): tr("\(count: count) failed")
            }
        }
    }
}

/// A ring that fills around the viewer's picture or a button while something downloads, and a dot where one failed.
struct DownloadMark: View {
    /// The ring's.
    let size: Double
    /// What it lies on, which cuts the dot out.
    var ground: Tone?
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reducesMotion

    var body: some View {
        let sign = Downloads.shared.sign
        ZStack {
            switch sign {
            case .none: EmptyView()
            case .moving(_, let tenths):
                Circle().stroke(theme.faint(0.22), lineWidth: 2.5)
                Circle().trim(from: 0, to: Double(tenths) / 10).stroke(theme.ink, style: StrokeStyle(lineWidth: 2.5, lineCap: .round)).rotationEffect(.degrees(-90))
            case .failed:
                Circle().fill(theme.accent).frame(width: 9, height: 9).padding(2)
                    .background(ground ?? theme.background, in: .circle)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
            }
        }
        .frame(width: size, height: size)
        .animation(reducesMotion ? nil : .easeOut(duration: 0.25), value: sign)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Downloads in a menu, with how they stand. A view of its own, so that only this one follows them.
struct DownloadsItem: View {
    let act: () -> Void

    var body: some View {
        let name = tr("Downloads")
        Button(action: act) { Label { Text(Downloads.shared.sign.words.map { "\(name), \($0)" } ?? name) } icon: { Image("icon-drop") } }
    }
}

/// The button that leads to them.
struct DownloadsButton: View {
    let act: () -> Void

    var body: some View {
        IconButton(tr("Downloads"), .drop, action: act)
            .overlay { DownloadMark(size: 36) }
            .accessibilityValue(Downloads.shared.sign.words ?? "")
    }
}
