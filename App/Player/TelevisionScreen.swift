#if os(iOS)
import SwiftUI

/// A television on a cable, or one that this screen is mirrored to. While a film plays it shows only that, as large as it goes, with
/// its shaders, colours and subtitles. The controls stay on the device.
@MainActor @Observable final class TelevisionScreen {
    static let shared = TelevisionScreen()

    private(set) var isThere = false
    /// In points.
    private(set) var size = CGSize.zero
    @ObservationIgnored private var window: UIWindow?
    private var stage: UIView? { window?.rootViewController?.view }

    func open(_ window: UIWindow) {
        close()
        let page = UIViewController()
        page.view.backgroundColor = .black
        window.rootViewController = page
        // The keyboard and everything else that asks for the key window stay with the device.
        window.isHidden = false
        window.isUserInteractionEnabled = false
        self.window = window
        size = window.bounds.size
        isThere = true
    }

    func resized() {
        if let window, window.bounds.size != size { size = window.bounds.size }
    }

    func has(_ window: UIWindow) -> Bool { self.window === window }

    func close() {
        guard let window else { return }
        PictureDisplay.television = nil
        stage?.subviews.forEach { $0.removeFromSuperview() }
        window.isHidden = true
        self.window = nil
        isThere = false
    }

    /// A picture can only be in one place, and whoever asked last has it. So nothing is taken away here that is elsewhere by now.
    func show(_ picture: UIView?) {
        guard let stage else { return }
        PictureDisplay.television = picture == nil ? nil : window?.screen
        guard stage.subviews.first !== picture else { return }
        stage.subviews.forEach { $0.removeFromSuperview() }
        guard let picture else { return }
        (picture as? LayerView).map { $0.shade.show(nil, in: $0.canvas, animated: false) }
        picture.frame = stage.bounds
        picture.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        stage.addSubview(picture)
    }
}

/// Since iOS 27 an app only gets a television's screen when a page that is open asks for it. Before that the screen is mirrored.
struct TelevisionLink: UIViewControllerRepresentable {
    let picture: UIView?
    /// Without a film to show, the television shows what the device does.
    let isWanted: Bool

    func makeUIViewController(context: Context) -> Page { Page() }

    func updateUIViewController(_ page: Page, context: Context) {
        page.ask(isWanted)
        TelevisionScreen.shared.show(picture)
    }

    static func dismantleUIViewController(_ page: Page, coordinator: ()) { page.leave() }

    final class Page: UIViewController {
        private var asked: AnyObject?

        func ask(_ isWanted: Bool) {
            guard #available(iOS 27, *) else { return }
            if let asked = asked as? UISceneAccessoryRegistration {
                if asked.isEnabled != isWanted { asked.isEnabled = isWanted }
            } else if isWanted {
                let scene = UISceneConfiguration()
                scene.delegateClass = TelevisionDelegate.self
                asked = registerSceneAccessory(.externalNonInteractive(sceneConfiguration: scene))
            }
        }

        func leave() {
            guard #available(iOS 27, *), let registration = asked as? UISceneAccessoryRegistration else { return }
            asked = nil
            unregisterSceneAccessory(registration)
        }
    }
}

final class TelevisionDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        self.window = window
        TelevisionScreen.shared.open(window)
    }

    func windowScene(_ scene: UIWindowScene, didUpdate space: UICoordinateSpace, interfaceOrientation: UIInterfaceOrientation, traitCollection: UITraitCollection) {
        TelevisionScreen.shared.resized()
    }

    func sceneDidDisconnect(_ scene: UIScene) {
        // The next film's page may have asked for the screen before this one was gone.
        if let window, TelevisionScreen.shared.has(window) { TelevisionScreen.shared.close() }
        window = nil
    }
}
#endif
