#import "PPFrameTextures.h"

@interface PPFrameTextures ()
- (void)giveBack:(CVMetalTextureRef)texture;
@end

@interface PPFrameTexture : NSObject {
@public
    PPFrameTextures *_from;
    CVMetalTextureRef _texture;
}
@end
@implementation PPFrameTexture
- (void)dealloc { [_from giveBack:_texture]; }
@end

@implementation PPFrameTextures { CVMetalTextureCacheRef _cache; }
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    return device && !CVMetalTextureCacheCreate(NULL,NULL,device,NULL,&_cache) ? self : nil;
}
- (void)dealloc { if (_cache) CFRelease(_cache); }
- (void)giveBack:(CVMetalTextureRef)texture { @synchronized(self) { CFRelease(texture); } }
- (id<MTLTexture>)textureOf:(CVPixelBufferRef)frame plane:(size_t)plane format:(MTLPixelFormat)format usage:(MTLTextureUsage)usage
                       keep:(NSMutableArray *)held {
    const BOOL planar=CVPixelBufferIsPlanar(frame);
    CVMetalTextureRef made=NULL;
    @synchronized(self) {
        if (CVMetalTextureCacheCreateTextureFromImage(NULL,_cache,frame,(__bridge CFDictionaryRef)@{(__bridge id)kCVMetalTextureUsage:@(usage)},format,
            planar ? CVPixelBufferGetWidthOfPlane(frame,plane) : CVPixelBufferGetWidth(frame),
            planar ? CVPixelBufferGetHeightOfPlane(frame,plane) : CVPixelBufferGetHeight(frame),plane,&made) || !made) return nil;
    }
    PPFrameTexture *kept=[PPFrameTexture new];
    kept->_from=self; kept->_texture=made;
    [held addObject:kept];
    return CVMetalTextureGetTexture(made);
}
@end
