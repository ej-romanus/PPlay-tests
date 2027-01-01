import SwiftUI
#if os(iOS)
import CoreMotion
#endif

/// How far a card leans, in degrees, after how the device is held. It goes by the change, so that a device held at any angle
/// comes to rest with a straight card.
struct Lean: Equatable {
    static let most = 5.0
    /// Smaller changes aren't worth drawing.
    private static let least = 0.12

    private(set) var across = 0.0, along = 0.0
    private var usual: (x: Double, y: Double)?

    static func == (one: Lean, other: Lean) -> Bool { one.across == other.across && one.along == other.along }

    /// - Parameters:
    ///   - x: how much of gravity goes to the right edge, from -1 to 1.
    ///   - y: how much goes to the upper edge.
    /// - Returns: whether the card moves.
    mutating func feel(x: Double, y: Double) -> Bool {
        guard let usual else {
            self.usual = (x, y)
            return false
        }
        // Within about two seconds the new way of holding it is the usual one.
        self.usual = (usual.x + (x - usual.x) * 0.02, usual.y + (y - usual.y) * 0.02)
        func soft(_ change: Double) -> Double { Self.most * tanh(change * 3.2) }
        let wanted = (across: soft(x - usual.x), along: soft(y - usual.y))
        // At rest the card is quite straight, because its words are sharpest then.
        func step(_ now: Double, _ wanted: Double) -> Double { abs(now) < 0.6 && abs(wanted) < 0.3 ? 0 : now + (wanted - now) * 0.25 }
        let next = (across: step(across, wanted.across), along: step(along, wanted.along))
        guard abs(next.across - across) > Self.least || abs(next.along - along) > Self.least else { return false }
        (across, along) = next
        return true
    }
}

extension View {
    /// Leans a little as the device is tilted. Only on an iPhone, which one moves in the hand all the time.
    func leans(_ isWanted: Bool) -> some View { modifier(Leans(isWanted: isWanted)) }
}

private struct Leans: ViewModifier {
    let isWanted: Bool

    func body(content: Content) -> some View {
        #if os(iOS)
        if UIDevice.current.userInterfaceIdiom == .phone { content.modifier(LeansInHand(isWanted: isWanted)) } else { content }
        #else
        content
        #endif
    }
}

#if os(iOS)
private struct LeansInHand: ViewModifier {
    let isWanted: Bool
    @State private var lean = Lean()
    @State private var hand = Hand()
    @State private var isInSight = false
    @Environment(\.accessibilityReduceMotion) private var reducesMotion
    @Environment(\.scenePhase) private var scene

    /// Changes all the time, without drawing anything.
    private final class Hand { var lean = Lean() }

    private var isOn: Bool { isWanted && isInSight && !reducesMotion && scene == .active && !ProcessInfo.processInfo.isLowPowerModeEnabled }

    func body(content: Content) -> some View {
        content
            .rotation3DEffect(.degrees(lean.across), axis: (0, 1, 0), perspective: 0.6)
            .rotation3DEffect(.degrees(-lean.along), axis: (1, 0, 0), perspective: 0.6)
            .onGeometryChange(for: Bool.self) { $0.frame(in: .scrollView).maxY > 120 } action: { isInSight = $0 }
            .task(id: isOn) { if isOn { await follow() } }
    }

    /// Asks twenty-five times a second, and draws only what changed enough. The sensor sleeps again when nobody asks.
    private func follow() async {
        let sensor = CMMotionManager()
        guard sensor.isDeviceMotionAvailable else { return }
        sensor.deviceMotionUpdateInterval = 1 / 25
        sensor.startDeviceMotionUpdates()
        defer { sensor.stopDeviceMotionUpdates() }
        while !Task.isCancelled {
            if let gravity = sensor.deviceMotion?.gravity {
                if hand.lean.feel(x: gravity.x, y: gravity.y) { withAnimation(.linear(duration: 0.06)) { lean = hand.lean } }
            }
            do { try await Task.sleep(for: .milliseconds(40)) } catch { return }
        }
    }
}
#endif
