#import <AVFoundation/AVFoundation.h>
@class SMPVSubtitles;

NS_ASSUME_NONNULL_BEGIN

/// What mpv knows about the picture. Its frames don't always say so themselves. 0 is unknown.
typedef struct {
    int primaries, transfer, matrix;        // the numbers of ITU-T H.273
    double pixelAspect;
    double minLight, maxLight;              // of the display the film was made on, in nits
    double maxContentLight, maxFrameLight;
    float corners[8];                       // that display's red, green, blue and white
} PPFilmLook;

/// What mpv gets instead of a layer. It passes mpv's frames on to iOS, untouched unless something is
/// missing from them. Main thread only, except where it says so.
@interface PPSampleBufferOutput : NSObject
@property (nonatomic, readonly) AVSampleBufferDisplayLayer *layer;
/// Plain text, which can also be below the picture. Its layer goes above the other one, at the same place.
@property (nonatomic, readonly) SMPVSubtitles *text;
/// The other output has the film.
@property (nonatomic, getter=isHidden) BOOL hidden;
/// The first frame after the output started is on its way to the screen. Called on mpv's video thread.
@property (atomic, copy, nullable) void (^onPicture)(void);
@property (nonatomic) BOOL fills;
@property (nonatomic) BOOL paused;
/// iOS shows only the frames in the small window, so while it is open mpv's own subtitles are drawn into them.
@property (nonatomic) BOOL inSmallWindow;
@property (nonatomic) CMVideoDimensions smallWindowSize;
/// The clock the frames are shown by. It never stops or goes back.
@property (nonatomic, readonly) NSTimeInterval now;

- (void)fitIn:(CGRect)bounds scale:(CGFloat)scale NS_SWIFT_NAME(fit(in:scale:));
/// The frame on the screen as a PNG file, without subtitles. HDR comes out as SDR. Any thread but the main one.
- (BOOL)savePicture:(NSString *)path;
/// Until this is called, the first frame waits. Any thread but mpv's own.
- (void)describe:(PPFilmLook)look;
/// The lines to show now. With nil for both, or with pictures among them, mpv's own subtitles are shown too, always on the film.
- (void)say:(nullable NSString *)first second:(nullable NSString *)second height:(NSInteger)height pictures:(BOOL)pictures;
/// Takes the last picture away.
- (void)clear;
/// From here on nothing mpv does counts. Any thread.
- (void)detach;
@end

NS_ASSUME_NONNULL_END
