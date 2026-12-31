#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

NS_ASSUME_NONNULL_BEGIN

// Makes the pictures of an HDR film as large as the screen without losing their finest detail (PPSizing.h). It can also make them larger, for films that
// the network can't take (PPLarger.h), and where they have the screen's size already only their colour changes. They keep the film's own values
// and all that it says about them, Dolby Vision's data as well, so Apple shows them as bright as the film itself.
@interface PPSmaller : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// As much colour as light in what it makes (4:4:4). A film in 4K has 1920 dots of colour across, and a picture for an 11-inch iPad would have room
// for only 1210 of them in the film's own 4:2:0. On at first, and off by itself where there are no such pictures.
@property(nonatomic) BOOL full;
// Colour gets the fine detail that only light still has (PPFollower.h). Only while it is full. On at first.
@property(nonatomic) BOOL follows;
// How much more of it than usual (PPFollower.h).
@property(nonatomic) double sharper;
// The film is drawn: flat colours and hardly any grain, so light's detail counts sooner (PPFollower.h).
@property(nonatomic) BOOL drawn;
// How many of the film's rows go into one of the picture's, where the picture has another shape than the film. 0: as many as across.
@property(nonatomic) double down;
// How many dots there are for a film that takes up so many of a view that has so many. Both even, as colour may have half of them.
+ (CGSize)dotsFor:(CGSize)place in:(CGSize)all;
// A new picture with so many dots, `step` of the film's apart, around its middle. The film's come in as textures of whole numbers, and `like` is
// a frame with its attachments. Null with a reason that is kCVReturnWouldExceedAllocationThreshold while the screen is behind.
- (nullable CVPixelBufferRef)encode:(id<MTLTexture>)light colour:(id<MTLTexture>)colour like:(CVPixelBufferRef)film to:(CGSize)dots step:(double)step
                                 on:(id<MTLCommandBuffer>)command keep:(NSMutableArray *)held result:(CVReturn *)result CF_RETURNS_RETAINED;
@end

NS_ASSUME_NONNULL_END
