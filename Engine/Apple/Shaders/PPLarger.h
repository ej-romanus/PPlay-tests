#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
@class SMPVLarger;

NS_ASSUME_NONNULL_BEGIN

// The stage that makes a film in HDR larger, for SMPVFrameStage.
FOUNDATION_EXPORT NSString * const PPLargerNetwork;

// Makes a picture for Apple's layer from what the network made of a film in HDR: as large as the screen, with a colour for each dot (4:4:4, ten
// bits), in the film's own values and with all that it says about them. So Apple shows it as bright as the film itself.
@interface PPLarger : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// Gives colour light's finest detail (PPFollower.h). On at first, and what a device that is too slow leaves out.
@property(nonatomic) BOOL follows;
// How much more of it than usual (PPFollower.h).
@property(nonatomic) double sharper;
// The film is drawn: flat colours and hardly any grain, so light's detail counts sooner (PPFollower.h).
@property(nonatomic) BOOL drawn;
// How many of the film's rows there are for one of the picture's, where the picture has another shape than the film. 0: as many as across.
@property(nonatomic) double down;
// A new picture with so many dots, `step` of the film's apart, around its middle. `film` is a frame with its attachments. Null with a reason that
// is kCVReturnWouldExceedAllocationThreshold while the screen is behind.
- (nullable CVPixelBufferRef)encode:(SMPVLarger *)larger like:(CVPixelBufferRef)film to:(CGSize)dots step:(double)step
                                 on:(id<MTLCommandBuffer>)command keep:(NSMutableArray *)held result:(CVReturn *)result CF_RETURNS_RETAINED;
@end

NS_ASSUME_NONNULL_END
