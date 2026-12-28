#import <QuartzCore/CAMetalLayer.h>

NS_ASSUME_NONNULL_BEGIN

/// Subclass of CAMetalLayer matching libmpv/MoltenVK requirements on iOS and the Mac:
/// - Guards against 0x0 drawables during SwiftUI/UIKit transitions
/// - Dispatches wantsExtendedDynamicRangeContent updates asynchronously on iOS 16+
///   to work around CA/Metal deadlock bugs when MoltenVK configures HDR swapchains.
/// - Gives the system what it needs to fit HDR to the display. MoltenVK does this on macOS
///   only, with the same numbers, and without it anything brighter than the display can show is cut off.
@interface IMPVMetalLayer : CAMetalLayer
/// Brightest value to make room for. 0 leaves HDR values as they are. Safe to set from any thread.
@property(atomic) double peakNits;
/// Called once, on any thread, when the next picture is on the screen.
@property(atomic, copy, nullable) void (^onPicture)(void);
@end

NS_ASSUME_NONNULL_END
