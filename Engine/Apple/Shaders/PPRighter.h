#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#import "SMPVMetalGraph.h"
#ifdef __cplusplus
#include "PPAside.h"

// How far the red and blue of this picture lie from its green (PPAside.h). It goes along with the picture, so that everything that works on it knows.
void PPSetAside(CVPixelBufferRef frame,const aside::Shift &shift);
aside::Shift PPAsideOf(CVPixelBufferRef frame);
// The same as it is measured, from what the picture stores: eight bits or ten, brightness and colour apart. NO where it says nothing.
BOOL PPMeasureAside(CVPixelBufferRef frame,aside::Shift &shift);
#endif

NS_ASSUME_NONNULL_BEGIN

// Puts the red and blue of an ordinary film back where its green is, before it is made larger.
@interface PPRighter : NSObject
- (nullable instancetype)initWithDevice:(id<MTLDevice>)device;
// Its kernels are compiled once for all of them. That took 0.4 s the first time on an M1 Pro, so it is done away from the main thread before one is needed,
// and until it is ready pictures stay as they are.
+ (void)prepare:(id<MTLDevice>)device;
@property(class,nonatomic,readonly) BOOL ready;
#ifdef __cplusplus
// Both planes come as textures from 0 to 1, with one value and with two. What it makes of them is here afterwards, with the same meaning, until the
// next picture on the same queue.
- (BOOL)right:(id<MTLTexture>)light colour:(id<MTLTexture>)colour as:(const SMPVVideo &)video by:(const aside::Shift &)shift on:(id<MTLCommandBuffer>)command;
#endif
@property(nonatomic,readonly,nullable) id<MTLTexture> light, colour;
@end

NS_ASSUME_NONNULL_END
