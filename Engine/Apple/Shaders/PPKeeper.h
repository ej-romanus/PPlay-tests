#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#ifdef __cplusplus
#include "PPKept.h"
#endif

NS_ASSUME_NONNULL_BEGIN

// Finishes a picture that a network for drawings made twice as large. First its lines: each is followed a long way and made even, and across it an edge gets as
// narrow as an evenly drawn one. One that is soft on purpose stays so, and grain isn't touched.
// Then it is kept true to the film. Made small again and as blurred as the film is, it is compared with the film, and what is missing is given back: a soft
// shade beside a line stays a shade, whatever the network took it for. Nothing gets brighter or darker than what lies close by already, so the bright rims
// of a film that was sharpened don't come back with it. The network learned with that step behind it.
// And where the film is painted (ground, leaves, clouds, paper) and ours doesn't explain it, most of ours goes back to the film itself: a network for lines
// cuts soft marks out into hard chips and squiggles.
@interface PPKeeper : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// Its kernels are compiled once for all of them, away from the main thread, before one is needed.
+ (void)prepare:(id<MTLDevice>)device;
#ifdef __cplusplus
// Both hold light alone, from 0 to 1. `large` is twice as large as `film`, and is changed in place. `lines` is how bold the viewer wants them. `paint` says
// two things for each 4x4 dots of the film, 0 being half sure: in its upper half how surely they are painted and not drawn, in its lower half how surely the
// film itself is better there. Each half is as large as the film, and a number stands in all of its dots. Without it nothing is taken for paint.
- (BOOL)keep:(id<MTLTexture>)large to:(id<MTLTexture>)film paint:(nullable id<MTLTexture>)paint as:(const kept::Fit &)fit lines:(const kept::Lines &)lines on:(id<MTLCommandBuffer>)command;
#endif
@end

NS_ASSUME_NONNULL_END
