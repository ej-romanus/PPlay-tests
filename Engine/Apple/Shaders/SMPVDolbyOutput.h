#import <AVFoundation/AVFoundation.h>
#import <Metal/Metal.h>

// Everything about one frame on its way to the screen.
API_AVAILABLE(ios(18.0),macos(15.0))
@interface SMPVDolbyFrame : NSObject
@end

// Encode on main, analyse after the graphics chip is done, present on main. Frames keep their order.
API_AVAILABLE(ios(18.0),macos(15.0))
@interface SMPVDolbyOutput : NSObject
@property(nonatomic,readonly) AVSampleBufferDisplayLayer *layer;
- (instancetype)initWithDevice:(id<MTLDevice>)device fps:(double)fps;
- (SMPVDolbyFrame *)encode:(id<MTLTexture>)source rect:(CGRect)rect command:(id<MTLCommandBuffer>)command;
- (SMPVDolbyFrame *)encodeOriginal:(CVPixelBufferRef)raw linear:(id<MTLTexture>)linear
              filtered:(id<MTLTexture>)filtered rect:(CGRect)rect command:(id<MTLCommandBuffer>)command;
- (BOOL)generate:(SMPVDolbyFrame *)frame atTime:(double)time;
- (BOOL)present:(SMPVDolbyFrame *)frame;
@end
