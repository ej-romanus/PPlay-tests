import Metal
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// What this device can do for a picture right now. Ask on the main thread.
enum PictureDisplay {
    private static let speed = MTLCreateSystemDefaultDevice().map { PicturePlan.speed(ofChip: $0.name) } ?? 0.5

    static var now: PicturePlan.Display {
        #if os(iOS)
        let device = UIDevice.current
        device.isBatteryMonitoringEnabled = true
        let isCharging = device.batteryState == .charging || device.batteryState == .full
        #else
        let isCharging = false
        #endif
        return .init(speed: speed, isCharging: isCharging, savesPower: ProcessInfo.processInfo.isLowPowerModeEnabled)
    }

    /// The whole screen in its own dots, the long side first, as a film is watched.
    static var size: CGSize {
        #if os(iOS)
        let all = UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first?.screen.nativeBounds.size ?? .zero
        #else
        let screen = NSApp.keyWindow?.screen ?? NSScreen.main, scale = screen?.backingScaleFactor ?? 1
        let all = screen.map { CGSize(width: $0.frame.width * scale, height: $0.frame.height * scale) } ?? .zero
        #endif
        return CGSize(width: max(all.width, all.height), height: min(all.width, all.height))
    }

    /// How many pictures a second the screen can show.
    static var rate: Double {
        #if os(iOS)
        Double(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first?.screen.maximumFramesPerSecond ?? 60)
        #else
        Double((NSApp.keyWindow?.screen ?? NSScreen.main)?.maximumFramesPerSecond ?? 60)
        #endif
    }
}

extension FilmWish {
    static func now(_ choices: PlayerChoices) -> FilmWish {
        let screen = PictureDisplay.size, look = choices.picture, preset = look.preset ?? PictureSettings.preset()
        let hasPreset = preset == .own ? look.ownShaders?.isEmpty == false : preset != .plain
        return FilmWish(width: screen.width, height: screen.height, draws: hasPreset || !look.colours.arePlain || look.shape != .own || look.reducesNoise,
                        needsMPV: look.needsMPV || choices.sound.delay != 0, savesPower: PictureDisplay.now.savesPower)
    }
}
