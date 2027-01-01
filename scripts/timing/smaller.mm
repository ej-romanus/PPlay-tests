// How long PPSmaller takes for a film in 4K on an 11-inch iPad's screen, and how far what it makes is from what another version of it made.
// scripts/timing/smaller.sh builds and runs it for two versions.
#import "PPFrameTextures.h"
#import "PPSmaller.h"
#import <QuartzCore/QuartzCore.h>
#include <algorithm>
#include <random>
#include <vector>

static CVPixelBufferRef frame(size_t w,size_t h) {
    CVPixelBufferRef made=NULL;
    CVPixelBufferCreate(NULL,w,h,kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,(__bridge CFDictionaryRef)@{
        (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES},&made);
    CVPixelBufferLockBaseAddress(made,0);
    std::mt19937 any(7);
    for (size_t plane=0;plane<2;plane++) {
        auto *start=(uint16_t *)CVPixelBufferGetBaseAddressOfPlane(made,plane);
        const size_t row=CVPixelBufferGetBytesPerRowOfPlane(made,plane)/2;
        for (size_t y=0;y<h/(plane+1);y++) for (size_t x=0;x<w;x++) start[y*row+x]=(uint16_t)((uint32_t)(500+300*sin(x*.31+y*.011)*cos(y*.23)+any()%60)<<6);
    }
    CVPixelBufferUnlockBaseAddress(made,0);
    return made;
}

int main(int count,char **words) { @autoreleasepool {
    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> queue=[device newCommandQueue];
    PPSmaller *smaller=[[PPSmaller alloc] initWithDevice:device];
    PPFrameTextures *textures=[[PPFrameTextures alloc] initWithDevice:device];
    if (!smaller || !textures) { fprintf(stderr,"The shaders don't build\n"); return 1; }
    CVPixelBufferRef film=frame(3840,2160), last=NULL;
    // One right after the other, and then as a film plays, when the chip runs more slowly.
    for (const bool paced : {false,true}) {
        std::vector<double> times;
        for (int i=0;i<(paced ? 120 : 200);i++) @autoreleasepool {
            const double began=CACurrentMediaTime();
            NSMutableArray *held=[NSMutableArray array];
            id<MTLTexture> light=[textures textureOf:film plane:0 format:MTLPixelFormatR16Uint usage:MTLTextureUsageShaderRead keep:held],
                colour=[textures textureOf:film plane:1 format:MTLPixelFormatRG16Uint usage:MTLTextureUsageShaderRead keep:held];
            id<MTLCommandBuffer> command=[queue commandBuffer];
            CVReturn result=0;
            CVPixelBufferRef made=[smaller encode:light colour:colour like:film to:CGSizeMake(2420,1360) step:3840/2420. on:command keep:held result:&result];
            if (!made) { fprintf(stderr,"Nothing made: %d\n",result); return 1; }
            [command commit]; [command waitUntilCompleted];
            if (command.error) { fprintf(stderr,"%s\n",command.error.description.UTF8String); return 1; }
            times.push_back((command.GPUEndTime-command.GPUStartTime)*1000);
            if (last) CVPixelBufferRelease(last);
            last=made;
            if (paced) [NSThread sleepForTimeInterval:MAX(0.,1/24.-(CACurrentMediaTime()-began))];
        }
        std::sort(times.begin(),times.end());
        printf("%-28s middle %.2f ms, nine of ten within %.2f ms\n",paced ? "24 pictures a second:" : "one after the other:",times[times.size()/2],times[times.size()*9/10]);
    }
    // The dots themselves, to compare with those of the other version.
    NSMutableData *dots=[NSMutableData data];
    CVPixelBufferLockBaseAddress(last,kCVPixelBufferLock_ReadOnly);
    for (size_t plane=0;plane<2;plane++) for (size_t y=0;y<CVPixelBufferGetHeightOfPlane(last,plane);y++)
        [dots appendBytes:(char *)CVPixelBufferGetBaseAddressOfPlane(last,plane)+y*CVPixelBufferGetBytesPerRowOfPlane(last,plane)
                   length:CVPixelBufferGetWidthOfPlane(last,plane)*(plane ? 4 : 2)];
    printf("%zu by %zu dots of colour\n",CVPixelBufferGetWidthOfPlane(last,1),CVPixelBufferGetHeightOfPlane(last,1));
    CVPixelBufferUnlockBaseAddress(last,kCVPixelBufferLock_ReadOnly);
    NSString *file=@(words[1]);
    if (NSData *other=count>2 ? [NSData dataWithContentsOfFile:@(words[2])] : nil; other.length) {
        const auto *a=(const uint16_t *)dots.bytes, *b=(const uint16_t *)other.bytes;
        // Colour only where both have as much of it.
        for (int plane=0;plane<(other.length==dots.length ? 2 : 1);plane++) {
            const size_t from=plane ? 2420*1360 : 0, to=plane ? dots.length/2 : 2420*1360;
            int most=0; double all=0;
            for (size_t i=from;i<to;i++) { const int off=abs((a[i]>>6)-(b[i]>>6)); most=std::max(most,off); all+=off; }
            printf("%s: up to %d of 1023 from the other version, %.3f on average\n",plane ? "colour" : "light",most,all/(to-from));
        }
    }
    [dots writeToFile:file atomically:YES];
} return 0; }
