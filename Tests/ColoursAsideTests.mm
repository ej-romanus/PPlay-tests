#import <XCTest/XCTest.h>
#import <objc/runtime.h>
#import "../Engine/Apple/Shaders/PPRighter.h"
#import "../Engine/Apple/Shaders/PPFrameTextures.h"
#import "../Engine/Apple/Shaders/SMPVEnhancedHDR.h"

/// Red and blue that a studio moved away from green are found, and go back to where green is.
@interface ColoursAsideTests : XCTestCase
@end

namespace {
constexpr int W=1280, H=720;
float ink(float x,float y) {
    float dark=0;
    for (const float slope : {.3f,-1.4f,4.f}) {
        const float long_=std::sqrt(1+slope*slope), far=std::fabs(std::fmod(std::fabs(x*slope-y),61.f*long_)/long_-30);
        dark=std::max(dark,1/(1+std::exp((far-1.5f)*3)));
    }
    const float a=std::fmod(x,97.f)-48, b=std::fmod(y,83.f)-41;
    return std::max(dark,1/(1+std::exp((std::sqrt(a*a+b*b)-9)*3)));
}
// A drawing with its red and blue moved, stored as a film is.
CVPixelBufferRef drawing(BOOL ten,const aside::Shift &by) CF_RETURNS_RETAINED;
CVPixelBufferRef drawing(BOOL ten,const aside::Shift &by) {
    CVPixelBufferRef made=NULL;
    CVPixelBufferCreate(NULL,W,H,ten ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
        (__bridge CFDictionaryRef)@{(__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES},&made);
    CVBufferSetAttachment(made,kCVImageBufferYCbCrMatrixKey,kCVImageBufferYCbCrMatrix_ITU_R_709_2,kCVAttachmentMode_ShouldPropagate);
    CVBufferSetAttachment(made,kCVImageBufferChromaLocationTopFieldKey,kCVImageBufferChromaLocation_Left,kCVAttachmentMode_ShouldPropagate);
    std::vector<float> light(W*H), cb(W*H), cr(W*H);
    for (int y=0;y<H;y++) for (int x=0;x<W;x++) {
        const float red=.78f-.7f*ink(x-by.red[0],y-by.red[1]), green=.66f-.6f*ink(x,y), blue=.58f-.5f*ink(x-by.blue[0],y-by.blue[1]), l=.2126f*red+.7152f*green+.0722f*blue;
        light[y*W+x]=l; cb[y*W+x]=(blue-l)/1.8556f; cr[y*W+x]=(red-l)/1.5748f;
    }
    CVPixelBufferLockBaseAddress(made,0);
    const auto put=[&](size_t plane,int y,int x,float eight) {
        uint8_t *row=(uint8_t *)CVPixelBufferGetBaseAddressOfPlane(made,plane)+y*CVPixelBufferGetBytesPerRowOfPlane(made,plane);
        if (ten) ((uint16_t *)row)[x]=(uint16_t)(lround(eight*4)<<6); else row[x]=(uint8_t)lround(eight);
    };
    for (int y=0;y<H;y++) for (int x=0;x<W;x++) put(0,y,x,light[y*W+x]*219+16);
    for (int y=0;y<H/2;y++) for (int x=0;x<W/2;x++) for (int k=0;k<2;k++) {
        const auto &c=k ? cr : cb;
        float sum=0;
        for (int j=0;j<2;j++) for (int i=-1;i<=1;i++) sum+=(i ? 1 : 2)*c[(2*y+j)*W+std::clamp(2*x+i,0,W-1)]/8;
        put(1,y,2*x+k,sum*224+128);
    }
    CVPixelBufferUnlockBaseAddress(made,0);
    return made;
}
// How far two pictures are apart in light or in colour, in steps of 255, without their edges.
double apart(id<MTLBuffer> a,id<MTLBuffer> b,int width,int height,int parts) {
    const uint16_t *x=(const uint16_t *)a.contents, *y=(const uint16_t *)b.contents;
    double sum=0; long count=0;
    for (int j=8;j<height-8;j++) for (int i=8*parts;i<(width-8)*parts;i++) { sum+=abs(x[j*width*parts+i]-y[j*width*parts+i])/257.; count++; }
    return sum/count;
}
}

@implementation ColoursAsideTests
- (void)testColoursGoBackToTheirPlace {
    const aside::Shift moved={{.55f,.55f},{.45f,-.18f}}, none;
    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> queue=[device newCommandQueue];
    PPRighter *righter=[[PPRighter alloc] initWithDevice:device];
    XCTAssertNotNil(righter);
    PPFrameTextures *textures=[[PPFrameTextures alloc] initWithDevice:device];
    for (const BOOL ten : {NO,YES}) {
        CVPixelBufferRef good=drawing(ten,none), off=drawing(ten,moved);
        aside::Shift found;
        XCTAssertTrue(PPMeasureAside(good,found));
        XCTAssertFalse(found.any());
        XCTAssertTrue(PPMeasureAside(off,found));
        XCTAssertEqualWithAccuracy(found.red[0],moved.red[0],.15); XCTAssertEqualWithAccuracy(found.red[1],moved.red[1],.15);
        XCTAssertEqualWithAccuracy(found.blue[0],moved.blue[0],.15); XCTAssertEqualWithAccuracy(found.blue[1],moved.blue[1],.1);
        // It goes along with the picture, until it is taken away.
        XCTAssertFalse(PPAsideOf(off).any());
        PPSetAside(off,found);
        XCTAssertTrue(PPAsideOf(off)==found);
        PPSetAside(off,none);
        XCTAssertFalse(PPAsideOf(off).any());

        // Good, off, and off with its colours put back. No shift at all changes nothing.
        NSMutableArray<NSArray<id<MTLBuffer>> *> *read=[NSMutableArray array];
        const struct { CVPixelBufferRef frame; aside::Shift by; } all[]={{good,none},{off,none},{off,found}};
        for (const auto &one:all) {
            NSMutableArray *held=[NSMutableArray array];
            id<MTLTexture> light=[textures textureOf:one.frame plane:0 format:ten ? MTLPixelFormatR16Unorm : MTLPixelFormatR8Unorm usage:MTLTextureUsageShaderRead keep:held],
                colour=[textures textureOf:one.frame plane:1 format:ten ? MTLPixelFormatRG16Unorm : MTLPixelFormatRG8Unorm usage:MTLTextureUsageShaderRead keep:held];
            id<MTLCommandBuffer> command=[queue commandBuffer];
            XCTAssertTrue([righter right:light colour:colour as:SMPVVideoOf(one.frame) by:one.by on:command]);
            id<MTLBuffer> out[]={[device newBufferWithLength:W*H*2 options:MTLResourceStorageModeShared],[device newBufferWithLength:W*H options:MTLResourceStorageModeShared]};
            id<MTLBlitCommandEncoder> copy=[command blitCommandEncoder];
            [copy copyFromTexture:righter.light sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0) sourceSize:MTLSizeMake(W,H,1) toBuffer:out[0] destinationOffset:0 destinationBytesPerRow:W*2 destinationBytesPerImage:W*H*2];
            [copy copyFromTexture:righter.colour sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0) sourceSize:MTLSizeMake(W/2,H/2,1) toBuffer:out[1] destinationOffset:0 destinationBytesPerRow:W*2 destinationBytesPerImage:W*H];
            [copy endEncoding];
            [command commit]; [command waitUntilCompleted];
            XCTAssertNil(command.error);
            [read addObject:@[out[0],out[1]]];
        }
        const double light[]={apart(read[0][0],read[1][0],W,H,1),apart(read[0][0],read[2][0],W,H,1)}, colour[]={apart(read[0][1],read[1][1],W/2,H/2,2),apart(read[0][1],read[2][1],W/2,H/2,2)};
        XCTAssertLessThan(light[1],light[0]*.65); XCTAssertLessThan(colour[1],colour[0]*.45);
        CVPixelBufferRelease(good); CVPixelBufferRelease(off);
    }
}

// A film that stands still gets no other picture, so the one that shows is looked at when this is turned on, and is as the film has it when it is turned off.
- (void)testAPausedFilmGetsItsColoursBack {
    const aside::Shift moved={{.5f,.5f},{-.5f,.5f}};
    const auto inside=[](SMPVEnhancedHDR *of,const char *name) { return (uint8_t *)(__bridge void *)of+ivar_getOffset(class_getInstanceVariable(SMPVEnhancedHDR.class,name)); };
    for (const BOOL ten : {NO,YES}) {
        SMPVEnhancedHDR *film=[SMPVEnhancedHDR new];
        film.standard=YES; film.bits=ten ? 10 : 8;
        CVPixelBufferRef frame=drawing(ten,moved);
        *(CVPixelBufferRef *)inside(film,"_frame")=CVPixelBufferRetain(frame);
        BOOL *dirty=(BOOL *)inside(film,"_dirty");
        film.rights=YES;
        *dirty=NO;
        NSDate *end=[NSDate dateWithTimeIntervalSinceNow:10];
        while (!PPAsideOf(frame).any() && end.timeIntervalSinceNow>0) [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:.02]];
        const aside::Shift found=PPAsideOf(frame);
        XCTAssertEqualWithAccuracy(found.red[0],moved.red[0],.15); XCTAssertEqualWithAccuracy(found.red[1],moved.red[1],.15);
        XCTAssertEqualWithAccuracy(found.blue[0],moved.blue[0],.15); XCTAssertEqualWithAccuracy(found.blue[1],moved.blue[1],.15);
        XCTAssertTrue(*dirty,@"it is drawn again");
        *dirty=NO;
        film.rights=NO;
        XCTAssertFalse(PPAsideOf(frame).any());
        XCTAssertTrue(*dirty,@"it is drawn again");
        [film stop];
        CVPixelBufferRelease(frame);
    }
}
@end
