#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#ifdef __cplusplus
#include "PPKept.h"
#endif

NS_ASSUME_NONNULL_BEGIN

// Finishes a picture that a network for drawings made twice as large. First its lines: along them they are made even, and across them an edge gets as narrow
// as an evenly drawn one. One that is soft on purpose stays so, and grain isn't touched.
// Then it is kept true to the film. Made small again and as blurred as the film is, it is compared with the film, and what is missing is given back: a soft
// shade beside a line stays a shade, whatever the network took it for. Nothing gets brighter or darker than what lies close by already, so the bright rims
// of a film that was sharpened don't come back with it. The network learned with that step behind it.
@interface PPKeeper : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// Its kernels are compiled once for all of them, away from the main thread, before one is needed.
+ (void)prepare:(id<MTLDevice>)device;
#ifdef __cplusplus
// Both hold light alone, from 0 to 1. `large` is twice as large as `film`, and is changed in place. `lines` is how bold the viewer wants them.
- (BOOL)keep:(id<MTLTexture>)large to:(id<MTLTexture>)film as:(const kept::Fit &)fit lines:(const kept::Lines &)lines on:(id<MTLCommandBuffer>)command;
#endif
@end

NS_ASSUME_NONNULL_END
