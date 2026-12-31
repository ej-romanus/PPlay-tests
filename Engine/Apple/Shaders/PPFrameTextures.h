#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

// The dots of decoded frames as textures, without copying them.
//
// The graphics chip may still be drawing when a film is closed, and only gives a texture back when it is done. The texture then
// tells the cache that made it, so whoever keeps a texture keeps that cache as well. Textures come back on other threads than
// they are made on, one at a time.
@interface PPFrameTextures : NSObject
- (instancetype)initWithDevice:(id<MTLDevice>)device;
// One plane, or the frame itself where it has none. Good for as long as what was put into the list is there. Nil if it can't be made.
- (id<MTLTexture>)textureOf:(CVPixelBufferRef)frame plane:(size_t)plane format:(MTLPixelFormat)format usage:(MTLTextureUsage)usage
                       keep:(NSMutableArray *)held;
@end

// Whether an HDR film's colour lies on the upper one of two rows. Apple says "left" both for a film that says so and for one that says nothing. The
// standards for HDR (BT.2020, and those for discs and broadcasts) have it on the upper row, so a film that says nothing means that. Dolby Vision
// from streaming services (profile 5) has a way of its own to store colour, for which Apple has no name, and it lies on the upper row there too. Only
// where an older standard's name stands is it between the two.
static inline BOOL PPColourIsAbove(CVPixelBufferRef film) {
    NSString *place=CFBridgingRelease(CVBufferCopyAttachment(film,kCVImageBufferChromaLocationTopFieldKey,NULL));
    if (place && ![place isEqual:(__bridge id)kCVImageBufferChromaLocation_Left]) return [place isEqual:(__bridge id)kCVImageBufferChromaLocation_TopLeft];
    NSString *matrix=CFBridgingRelease(CVBufferCopyAttachment(film,kCVImageBufferYCbCrMatrixKey,NULL));
    return ![matrix isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_ITU_R_709_2] && ![matrix isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_ITU_R_601_4];
}
