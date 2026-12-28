import Foundation

/// How bright the screen is and how loud the device, from 0 to 1. `nil` for what this one can't change.
@MainActor protocol Levels: AnyObject {
    var brightness: Double? { get set }
    var volume: Double? { get set }
    /// They are about to change, and won't for now.
    func open()
    func close()
}

#if os(iOS)
import AVFoundation
import MediaPlayer
import UIKit

/// An app may not set the device's volume, but Apple's own slider may. It is in the window only while the volume changes: as
/// long as it is there, the system doesn't show the volume itself.
@MainActor final class DeviceLevels: Levels {
    weak var window: UIWindow?
    private lazy var view = MPVolumeView(frame: CGRect(x: -1000, y: -1000, width: 200, height: 40))
    private var slider: UISlider? { view.subviews.lazy.compactMap { $0 as? UISlider }.first }
    /// The slider takes nothing in the first moment.
    private var isReady = false
    private var wanted: Double?
    private var turn = 0

    var brightness: Double? {
        get { window.map { Double($0.screen.brightness) } }
        set { if let newValue, let screen = window?.screen { ScreenLight.shared.set(newValue, on: screen) } }
    }

    /// A simulator has no slider.
    var volume: Double? {
        get { slider == nil ? nil : wanted ?? Double(AVAudioSession.sharedInstance().outputVolume) }
        set {
            wanted = newValue
            if isReady { set() }
        }
    }

    func open() {
        turn += 1
        guard view.superview == nil, let window else { return }
        window.addSubview(view)
        Task {
            try? await Task.sleep(for: .milliseconds(50))
            isReady = view.superview != nil
            set()
        }
    }

    func close() {
        Task { [turn] in
            try? await Task.sleep(for: .seconds(1))
            guard turn == self.turn else { return }
            view.removeFromSuperview()
            (isReady, wanted) = (false, nil)
        }
    }

    private func set() {
        if isReady, let wanted { slider?.setValue(Float(wanted), animated: false) }
    }
}

/// What a swipe does to the screen is for the film. Afterwards, and in other apps, it is as bright as it was.
@MainActor final class ScreenLight {
    static let shared = ScreenLight()

    private weak var screen: UIScreen?
    private var before: Double?
    private var wanted = 0.0

    private init() {
        for (name, back) in [(UIApplication.didEnterBackgroundNotification, false), (UIApplication.willEnterForegroundNotification, true)] {
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { _ in
                MainActor.assumeIsolated { back ? ScreenLight.shared.goOn() : ScreenLight.shared.rest() }
            }
        }
    }

    func set(_ level: Double, on screen: UIScreen) {
        if before == nil { before = Double(screen.brightness) }
        (self.screen, wanted) = (screen, level)
        screen.brightness = level
    }

    /// The film is over.
    func giveBack() {
        rest()
        before = nil
    }

    /// Whoever has changed it elsewhere since then wants it like that.
    private func rest() {
        guard let screen, let before else { return }
        if Self.isOurs(Double(screen.brightness), wanted) { screen.brightness = before } else { self.before = nil }
    }

    private func goOn() { if before != nil { screen?.brightness = wanted } }

    /// The light in the room moves it a little by itself.
    static func isOurs(_ now: Double, _ wanted: Double) -> Bool { abs(now - wanted) < 0.1 }
}
#endif
