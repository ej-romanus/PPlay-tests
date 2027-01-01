#import <AVFoundation/AVFoundation.h>
#if TARGET_OS_OSX
#import <AppKit/AppKit.h>
#else
#import <UIKit/UIKit.h>
#endif
@class SMPVRemux, MPVSubtitleStyle;

NS_ASSUME_NONNULL_BEGIN

/// The text colours of the settings, as 0xRRGGBBAA.
#ifdef __cplusplus
extern "C"
#endif
uint32_t SMPVColour(NSString *hex,double alpha);

/// What to show in one of the two places for subtitles.
@interface SMPVSubtitleChoice : NSObject
@property(nonatomic) NSInteger embedded;                  // position among the file's own tracks, or -1
@property(nonatomic,copy,nullable) NSURL *file;           // a subtitle file, instead
@property(nonatomic) double delay;
@property(nonatomic) double rate;                         // how much longer than they say everything takes, before the delay
/// Pairs of doubles: a moment of the film and the one of the file that is shown then, both in order. Between two of them it
/// goes evenly, and outside of them the delay and the rate count.
@property(nonatomic,copy,nullable) NSData *places;
@property(nonatomic) BOOL second;                         // drawn at its own height, without its own styling
@property(nonatomic) NSInteger height;                    // 0 at the top to 100, for the second one
@property(nonatomic) BOOL hidden;                         // followed, but not shown
/// What of the subtitles is shown at a moment of the film, in seconds.
- (double)momentAt:(double)film;
@end

/// Draws subtitles over the film with the renderer mpv uses, so that every format and
/// setting works the same in both players. Use it on the main thread.
@interface SMPVSubtitles : NSObject
@property(nonatomic,readonly) CALayer *layer;             // over the whole screen, not just the picture
/// remux is nil for files Apple opens itself. Their own subtitles then come from Apple's player.
/// Without a player, `say` does everything and nothing runs in between.
- (instancetype)initWithPlayer:(nullable AVPlayer *)player remux:(nullable SMPVRemux *)remux fonts:(nullable NSString *)folder;
/// The first and second subtitles, or nil for none.
- (void)show:(nullable SMPVSubtitleChoice *)first second:(nullable SMPVSubtitleChoice *)second;
/// The lines to show from now on, as mpv's sub-text/ass has them, or nil. height is where the second ones go.
- (void)say:(nullable NSString *)first second:(nullable NSString *)second height:(NSInteger)height;
- (void)setStyle:(MPVSubtitleStyle *)style;
/// Of the screen's ordinary white. HDR films can make that look too bright.
@property(nonatomic) double brightness;
/// The video is ordinary HD. Older styled subtitles need their colours corrected for it, as in mpv.
@property(nonatomic) BOOL ordinaryHD;
/// The screen and where the picture is on it, in points. size is what the video is stored at.
- (void)setScreen:(CGRect)screen picture:(CGRect)picture scale:(CGFloat)scale size:(CGSize)size fps:(double)fps;
#if TARGET_OS_OSX
/// The view they are shown in. It knows the screen's pace, also after its window has moved to another one.
@property(nonatomic,weak,nullable) NSView *view;
#else
/// The screen that sets the pace, or nil for the device's own.
@property(nonatomic,weak,nullable) UIScreen *display;
#endif
/// The first or the second subtitles couldn't be fetched or read, so there are none in their place.
@property(nonatomic,copy,nullable) void (^onProblem)(BOOL second);
/// They are here. A file from the internet can take a while.
@property(nonatomic,copy,nullable) void (^onReady)(BOOL second);
- (void)stop;
@end

NS_ASSUME_NONNULL_END
