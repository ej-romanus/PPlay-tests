#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

/// Small pictures from anywhere in a film, for the timeline. It has its own mpv with its own connection, without sound, which
/// opens the film at the first picture. Call it from one background thread, except for `stop`.
@interface PreviewDecoder : NSObject
- (instancetype)initWithURL:(NSURL *)url headers:(NSDictionary<NSString *, NSString *> *)headers trustsServer:(BOOL)trusts;
/// The keyframe nearest to this place. Takes as long as the link does, up to a few seconds.
- (nullable CGImageRef)pictureAt:(double)seconds CF_RETURNS_RETAINED;
/// Ends what it is doing, for good. Any thread.
- (void)stop;
@end

NS_ASSUME_NONNULL_END
