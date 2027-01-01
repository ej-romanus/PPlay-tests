#import "SMPVDecoders.h"
#import <CoreMedia/CoreMedia.h>
#import <QuartzCore/QuartzCore.h>
#import <VideoToolbox/VideoToolbox.h>
#include <algorithm>
#include <mutex>

// Some devices say that they decode AV1 and then have no decoder for it, so one is asked for.
BOOL SMPVHasAV1(const mkv::Track &t) {
    if (!VTIsHardwareDecodeSupported(kCMVideoCodecType_AV1)) return NO;
    if (t.priv.empty()) return YES;             // an MP4, which AVPlayer opens by itself
    NSDictionary *more=@{(id)kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms:@{@"av1C":[NSData dataWithBytes:t.priv.data() length:t.priv.size()]}};
    CMVideoFormatDescriptionRef format=NULL;
    if (CMVideoFormatDescriptionCreate(NULL,kCMVideoCodecType_AV1,(int32_t)t.width,(int32_t)t.height,(__bridge CFDictionaryRef)more,&format)) return NO;
    VTDecompressionSessionRef decoder=NULL;
    const OSStatus missing=VTDecompressionSessionCreate(NULL,format,(__bridge CFDictionaryRef)@{(id)kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder:@YES},NULL,NULL,&decoder);
    if (decoder) { VTDecompressionSessionInvalidate(decoder); CFRelease(decoder); }
    CFRelease(format);
    return !missing;
}

// One grey picture of 320 x 192, made with x264. Its light is 601 of 1023, which eight bits don't have.
static const uint8_t kSet[]={0x67,0x6e,0x00,0x33,0xa6,0xcd,0x94,0x14,0x19,0xb0,0x11,0x00,0x00,0x03,0x00,0x01,0x00,0x00,0x03,0x00,0x30,0x0f,0x18,0x31,0x96};
static const uint8_t kMore[]={0x68,0xe9,0x38,0x08,0xb2,0xc8,0xb0};
static const uint8_t kPicture[]={0x00,0x00,0x00,0x40,0x65,0x88,0x84,0x00,0xeb,0xfe,0xee,0x82,0xbe,0x05,0x37,0x59,0x62,0x97,0xbc,0xac,0x42,0xb3,0xc9,0xe7,0x3e,0x3a,0xa0,0xbd,
    0x34,0x37,0xc5,0x75,0x7f,0xa6,0xf5,0x0b,0x88,0xc6,0x1c,0x79,0x2d,0xc0,0x01,0xb8,0x9e,0xfb,0xea,0xae,0xbe,0xd3,0x53,0x0d,0x7f,0xc0,0x49,0x80,0x00,0x01,0xe4,0x0f,0x08,0xd9,
    0xf6,0xd7,0x37,0x34,0xe5,0x0d};
constexpr int kLight=601;

static void Drawn(void *light,void *,OSStatus failed,VTDecodeInfoFlags,CVImageBufferRef picture,CMTime,CMTime) {
    if (failed || !picture || CVPixelBufferLockBaseAddress(picture,kCVPixelBufferLock_ReadOnly)) return;
    const auto *row=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(picture,0);
    if (row && CVPixelBufferGetHeightOfPlane(picture,0)>96) *(int *)light=((const uint16_t *)(row+96*CVPixelBufferGetBytesPerRowOfPlane(picture,0)))[160]>>6;
    CVPixelBufferUnlockBaseAddress(picture,kCVPixelBufferLock_ReadOnly);
}

// A decoder can be had for it even where every picture fails then, so it has to show one.
static BOOL ShowsDeepH264() {
    const uint8_t *sets[]={kSet,kMore};
    const size_t sizes[]={sizeof kSet,sizeof kMore};
    CMVideoFormatDescriptionRef format=NULL;
    if (CMVideoFormatDescriptionCreateFromH264ParameterSets(NULL,2,sets,sizes,4,&format)) return NO;
    int light=0;
    const VTDecompressionOutputCallbackRecord heard={Drawn,&light};
    VTDecompressionSessionRef decoder=NULL;
    CMBlockBufferRef bytes=NULL;
    CMSampleBufferRef sample=NULL;
    const size_t size=sizeof kPicture;
    if (!VTDecompressionSessionCreate(NULL,format,(__bridge CFDictionaryRef)@{(id)kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder:@YES},
                                      (__bridge CFDictionaryRef)@{(id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange)},&heard,&decoder) &&
        !CMBlockBufferCreateWithMemoryBlock(NULL,NULL,size,NULL,NULL,0,size,kCMBlockBufferAssureMemoryNowFlag,&bytes) && !CMBlockBufferReplaceDataBytes(kPicture,bytes,0,size) &&
        !CMSampleBufferCreateReady(NULL,bytes,format,1,0,NULL,1,&size,&sample)) {
        VTDecompressionSessionDecodeFrame(decoder,sample,0,NULL,NULL);
        VTDecompressionSessionWaitForAsynchronousFrames(decoder);
    }
    if (sample) CFRelease(sample);
    if (bytes) CFRelease(bytes);
    if (decoder) { VTDecompressionSessionInvalidate(decoder); CFRelease(decoder); }
    CFRelease(format);
    return abs(light-kLight)<=1;
}

BOOL SMPVHasDeepH264() {
    // A chip can say no because it is busy or the app isn't in front, so it is asked again later, and less and less often.
    static std::mutex one;
    static bool shown=false;
    static double wait=10, next=0;
    std::lock_guard<std::mutex> hold(one);
    const double now=CACurrentMediaTime();
    if (shown || now<next) return shown;
    shown=ShowsDeepH264();
    next=now+wait;
    wait=std::min(wait*2,600.);
    return shown;
}
