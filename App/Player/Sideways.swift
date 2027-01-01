#if os(iOS)
import SwiftUI

/// Turns an iPhone's screen sideways for a film, also for someone who keeps the rotation locked.
@MainActor @Observable
final class Sideways {
    static let shared = Sideways()

    /// The screen stays sideways, however the phone is held.
    private(set) var isHeld = false
    @ObservationIgnored private var following: Task<Void, Never>?

    /// What the app allows now.
    var allowed: UIInterfaceOrientationMask { Device.canHavePointer ? .all : isHeld ? .landscape : .allButUpsideDown }

    func turn() {
        guard !Device.canHavePointer, !isHeld, Self.scene?.interfaceOrientation.isLandscape == false else { return }
        isHeld = true
        follow()
        ask(for: .landscapeRight)
    }

    func turnBack() {
        guard isHeld else { return }
        letGo()
        ask(for: .portrait)
    }

    /// Once the phone itself is on its side, the screen follows it as usual. The system isn't asked again, or a locked one would turn back at once.
    /// It says nothing about how the phone is held while the rotation is locked.
    private func follow() {
        UIDevice.current.beginGeneratingDeviceOrientationNotifications()
        following = Task { [weak self] in
            for await _ in NotificationCenter.default.notifications(named: UIDevice.orientationDidChangeNotification).map({ _ in true }) {
                guard UIDevice.current.orientation.isLandscape else { continue }
                self?.letGo()
                return
            }
        }
    }

    private func letGo() {
        guard isHeld else { return }
        isHeld = false
        following?.cancel()
        following = nil
        UIDevice.current.endGeneratingDeviceOrientationNotifications()
    }

    private static var scene: UIWindowScene? { UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first }

    private func ask(for side: UIInterfaceOrientationMask) {
        guard let scene = Self.scene, let root = (scene.keyWindow ?? scene.windows.first)?.rootViewController else { return letGo() }
        // The film lies over the app's own page.
        for controller in sequence(first: root, next: \.presentedViewController) { controller.setNeedsUpdateOfSupportedInterfaceOrientations() }
        scene.requestGeometryUpdate(.iOS(interfaceOrientations: side)) { _ in Task { @MainActor in Sideways.shared.letGo() } }
    }
}

/// SwiftUI has no word for which way the screen may turn.
final class PhoneLife: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask {
        Sideways.shared.allowed
    }
}
#endif
