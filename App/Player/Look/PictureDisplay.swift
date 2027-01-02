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
        .init(speed: speed, isCharging: Device.isPlugged, savesPower: ProcessInfo.processInfo.isLowPowerModeEnabled)
    }

    #if os(iOS)
    /// The television that a film is on by itself, while there is one.
    static weak var television: UIScreen?

    /// The screen that films are on.
    static var screen: UIScreen? {
        television ?? UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first { $0.session.role == .windowApplication }?.screen
    }

    static var hasTelevision: Bool { television != nil }
    #else
    static var hasTelevision: Bool { false }
    #endif

    /// The whole screen in its own dots, the long side first, as a film is watched.
    static var size: CGSize {
        #if os(iOS)
        let all = screen?.nativeBounds.size ?? .zero
        #else
        let screen = NSApp.keyWindow?.screen ?? NSScreen.main, scale = screen?.backingScaleFactor ?? 1
        let all = screen.map { CGSize(width: $0.frame.width * scale, height: $0.frame.height * scale) } ?? .zero
        #endif
        return CGSize(width: max(all.width, all.height), height: min(all.width, all.height))
    }

    /// How many pictures a second the screen can show.
    static var rate: Double {
        #if os(iOS)
        Double(screen?.maximumFramesPerSecond ?? 60)
        #else
        Double((NSApp.keyWindow?.screen ?? NSScreen.main)?.maximumFramesPerSecond ?? 60)
        #endif
    }
}

extension PictureDisplay {
    /// Whether an iPad Pro is in Reference Mode, where the system itself shows ordinary films as on a studio's screen.
    static var isReference: Bool {
        #if os(iOS)
        guard let status = screen?.referenceDisplayModeStatus else { return false }
        return status == .enabled || status == .limited
        #else
        false
        #endif
    }

    /// Whether the screen can ever get brighter than the white of ordinary pictures.
    static var showsHDR: Bool {
        #if os(iOS)
        (screen?.potentialEDRHeadroom ?? 1) > 1.1
        #else
        ((NSApp.keyWindow?.screen ?? NSScreen.main)?.maximumPotentialExtendedDynamicRangeColorComponentValue ?? 1) > 1.1
        #endif
    }

    /// How bright this device can show HDR just now, for the log: what an HDR film looks like depends on it as much as on the film.
    static func lightWords(for view: PlatformView) -> String {
        #if os(iOS)
        let most = Double(view.window?.screen.potentialEDRHeadroom ?? 1), bright = view.window.map { ", brightness \(Int(($0.screen.brightness * 100).rounded()))%" } ?? ""
        #else
        let most = Double(view.window?.screen?.maximumPotentialExtendedDynamicRangeColorComponentValue ?? 1), bright = ""
        #endif
        return String(format: "HDR %.1f of %.1f times white", room(for: view), most) + bright + (isReference ? ", Reference Mode" : "")
    }

    /// How many times as bright as that white it can get right now. It changes with the brightness that the viewer sets.
    static func room(for view: PlatformView) -> Double {
        #if os(iOS)
        Double(view.window?.screen.currentEDRHeadroom ?? 1)
        #else
        Double(view.window?.screen?.maximumExtendedDynamicRangeColorComponentValue ?? 1)
        #endif
    }
}

extension FilmWish {
    static func now(_ choices: PlayerChoices, isAnime: Bool = false) -> FilmWish {
        let look = choices.picture, preset = look.preset ?? PictureSettings.preset()
        let lifts = look.lifted(savesPower: PictureDisplay.now.savesPower) != .off && PictureDisplay.showsHDR
        let hasPreset = preset == .own ? look.ownShaders?.isEmpty == false : preset != .plain
        return FilmWish(draws: hasPreset || lifts || !look.colours.arePlain || look.shape != .own || look.reducesNoise,
                        needsMPV: look.needsMPV(isAnime: isAnime), movesSound: choices.sound.delay != 0, savesPower: PictureDisplay.now.savesPower,
                        upscales: look.wantsUpscaling(isAnime: isAnime), screen: PictureDisplay.size)
    }
}
