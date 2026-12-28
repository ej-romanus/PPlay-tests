#import <TargetConditionals.h>
#import <AVFoundation/AVFoundation.h>
#if TARGET_OS_IPHONE
#import <UIKit/UIKit.h>
#else
#import <AppKit/AppKit.h>
#endif
@class SMPVRemux;

NS_ASSUME_NONNULL_BEGIN

/// Why both layers aren't put together any more.
typedef NS_ENUM(NSInteger, PPSecondEnd) {
    PPSecondEndNothing, PPSecondEndSlow NS_SWIFT_NAME(slow), PPSecondEndBroken NS_SWIFT_NAME(broken)
};

/// Dolby Vision profile 7 keeps a part of the picture in a second layer, which Apple's player ignores. This adds it, and shows
/// the result over Apple's picture. Whenever it can't, that picture is what shows. Main thread only.
@interface PPSecondLayer : NSObject
- (instancetype)init NS_UNAVAILABLE;
/// nil on a device that can't do it.
- (nullable instancetype)initWithRemux:(SMPVRemux *)remux above:(AVPlayerLayer *)layer fps:(double)fps;
#if !TARGET_OS_IPHONE
/// The view that the layer is in, which knows its screen.
@property(nonatomic,weak,nullable) NSView *view;
#else
/// The screen that the layer is on, or nil for the device's own. Before starting.
@property(nonatomic,weak,nullable) UIScreen *screen;
#endif
/// Waits for a second layer to come in, and draws it from then on.
- (void)start;
@property(nonatomic,readonly) BOOL displaying;
@property(nonatomic,readonly) double gpuMilliseconds;
/// It has stopped by itself, and won't work for this film.
@property(nonatomic,copy,nullable) void (^onEnd)(PPSecondEnd why);
/// What it draws in, to turn along with the view.
@property(nonatomic,readonly) CALayer *layer;
/// Apple's picture has another size.
- (void)resize;
/// The most the screen can do, so that this keeps step with it at the speed the film plays.
- (void)followScreen:(double)fastest;
/// The film stands still, so this only looks now and then whether something changed. followScreen wakes it at once.
@property(nonatomic,readonly) BOOL rests;
- (void)stop;
#ifdef DEBUG
/// For tests: every picture as it is shown.
@property(nonatomic,copy,nullable) void (^onPicture)(CVPixelBufferRef picture,double seconds);
#endif
@end

NS_ASSUME_NONNULL_END
