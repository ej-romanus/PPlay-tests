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
/// the result over Apple's picture. Whenever it can't, that picture is what shows. It can also make the pictures of any HDR film
/// as large as the screen without losing their finest detail, with or without such a layer, and enlarge a film that has fewer dots than
/// the screen with PPlay's own network, or in the plain way where that can't. Main thread only.
@interface PPSecondLayer : NSObject
- (instancetype)init NS_UNAVAILABLE;
/// nil on a device that can't do it.
- (nullable instancetype)initWithRemux:(nullable SMPVRemux *)remux above:(AVPlayerLayer *)layer fps:(double)fps;
/// For a film without a second layer, whose pictures are only made smaller or larger.
- (nullable instancetype)initAbove:(AVPlayerLayer *)layer fps:(double)fps;
/// How many dots of the screen there are for a point, to size the film's pictures here, or 0 to leave that to Apple. Before starting.
@property(nonatomic) CGFloat scale;
/// How large a film is that the network makes larger, on a layer without a second one, or zero for one that it doesn't. It can change with the
/// room that the film has.
@property(nonatomic) CGSize enlarges;
/// The noise is taken off a film before it is made smaller. It stays while nothing is sized. Before starting.
@property(nonatomic) BOOL quiets;
/// How many times as much of light's finest detail colour gets as usual (PPFollower.h). Before starting.
@property(nonatomic) double sharper;
/// The film is drawn, so light's detail counts sooner for its colour (PPFollower.h). At any time.
@property(nonatomic) BOOL drawn;
/// The film has Dolby Vision's data for each picture, and nothing is sized without that. Before starting.
@property(nonatomic) BOOL isDolby;
/// An ordinary 8-bit film, whose frames are read as 8-bit so Apple doesn't shift its brightness on the way. Before starting.
@property(nonatomic) BOOL eightBits;
/// The pictures of such a film came without it.
@property(nonatomic,readonly) BOOL lacksData;
/// For how bright a screen the film was made, in nits, as its first picture says. 0 where it doesn't. Apple shows the whole film darker for a brighter one.
@property(nonatomic,readonly) double madeFor;
/// Whether pictures are sized here, and whether a second layer is added.
@property(nonatomic,readonly) BOOL sizes, adds;
/// The smaller pictures have as much colour as light. That ends for a film where Apple refuses them, and for a while where the device falls behind.
@property(nonatomic,readonly) BOOL hasFullColour;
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
/// The same for the neural engine, which makes films larger. Zero without that.
@property(nonatomic,readonly) double engineMilliseconds;
/// How often all of this was too much for the device, as at twice the speed. Apple's picture shows until the film plays slower again, or for a while.
@property(nonatomic,readonly) NSUInteger rested;
/// For how much of the film the pictures had full colour that follows light, from 0 to 1.
@property(nonatomic,readonly) double atBest;
/// How many pictures ahead of the film the newest one was on average, while it played.
@property(nonatomic,readonly) double lead;
/// How many pictures there are before their time, here and with Apple, and about how much memory they take.
@property(nonatomic,readonly) NSUInteger waiting, waitingBytes;
/// What Apple says about when the pictures came to the screen, for the log. nil where it doesn't know.
@property(nonatomic,readonly,nullable) NSString *appleSays;
/// Where in the film pictures were left out or late, for the first ten times, with how many and for how long the app hadn't come for one.
@property(nonatomic,readonly) NSArray<NSString *> *losses;
/// How many times a second the screen comes for a picture.
@property(nonatomic,readonly) double pace;
/// Pictures that were left out, and those that were done after their moment.
@property(nonatomic,readonly) NSUInteger skipped, late;
/// It has stopped by itself, and won't work for this film.
@property(nonatomic,copy,nullable) void (^onEnd)(PPSecondEnd why);
/// What it draws in, to turn along with the view.
@property(nonatomic,readonly) CALayer *layer;
/// Apple's picture has another size.
- (void)resize;
/// Where the middle of a picture of this size, in points, has to be for its dots to lie on those of the screen, and not between two.
+ (CGPoint)middleOf:(CGSize)size near:(CGPoint)middle scale:(CGFloat)scale;
/// The most the screen can do, so that this keeps step with it at the speed the film plays.
- (void)followScreen:(double)fastest;
/// The film stands still, so this only looks now and then whether something changed. followScreen wakes it at once.
@property(nonatomic,readonly) BOOL rests;
- (void)stop;
#ifdef DEBUG
/// For tests: every picture as it is shown.
@property(nonatomic,copy,nullable) void (^onPicture)(CVPixelBufferRef picture,double seconds);
/// For tests: as if the last pictures had been too much for the device.
- (void)takeBreath;
#endif
@end

NS_ASSUME_NONNULL_END
