#import "SMPVDolbyOutput.h"
#import "PPFrameTextures.h"
#import <VideoToolbox/VTHDRPerFrameMetadataGenerationSession.h>
#import <QuartzCore/QuartzCore.h>

// Convert the final linear P3 picture (1 = 100 nits) to BT.2100 HLG for
// VideoToolbox. Invert the reference display OOTF before applying the OETF.
static const char *conversion=R"metal(
#include <metal_stdlib>
using namespace metal;
float3 hlg(float3 p) {
    float3 c=float3(dot(p,float3(.753833,.198597,.047570)),
                    dot(p,float3(.045744,.941777,.012479)),
                    dot(p,float3(-.001210,.017602,.983608)));
    c=max(c,0.0);
    float peak=max(c.r,max(c.g,c.b));
    // Smooth shoulder above 750 nits, maintaining channel ratios.
    if(peak>7.5) c*=(10.0-6.25/(peak-5.0))/peak;
    c*=.1;
    c*=pow(max(dot(c,float3(.2627,.678,.0593)),1e-8),-1.0/6.0);
    return select(.17883277*log(max(12*c-.28466892,1e-7))+.55991073,
                  sqrt(3*c),c<=1.0/12.0);
}
kernel void toHLG(texture2d<float,access::read> src [[texture(0)]],
                  texture2d<float,access::write> y [[texture(1)]],
                  texture2d<float,access::write> uv [[texture(2)]],
                  constant uint2 &origin [[buffer(0)]], uint2 pos [[thread_position_in_grid]]) {
    if(pos.x>=uv.get_width() || pos.y>=uv.get_height()) return;
    float2 chroma=0;
    for(uint i=0;i<4;i++) {
        uint2 pixel=pos*2+uint2(i&1,i>>1);
        float3 rgb=clamp(hlg(src.read(origin+pixel).rgb),0.,1.);
        float l=dot(rgb,float3(.2627,.678,.0593));
        chroma+=float2((rgb.b-l)/1.8814,(rgb.r-l)/1.4746);
        y.write(float4(round(64+876*l)*(64./65535.)),pixel);
    }
    uv.write(float4(round(512+224*chroma)*(64./65535.),0,0),pos);
}
// How bright the picture is on the whole, from 16 by 9 places in it. A jump means a new scene.
kernel void brightness(texture2d<float,access::read> y [[texture(0)]], device atomic_uint &total [[buffer(0)]],
                       uint2 pos [[thread_position_in_grid]]) {
    const uint2 size=uint2(y.get_width(),y.get_height());
    atomic_fetch_add_explicit(&total,uint(y.read((2*pos+1)*size/uint2(32,18)).r*65535+.5),memory_order_relaxed);
}
// Preserve the decoded 10-bit base layer, its original sampling grid and chroma.
// Only the local shader residual may move luma by up to four 10-bit codes.
kernel void originalDetail(texture2d<float,access::read> yIn [[texture(0)]],
                            texture2d<float,access::read> uvIn [[texture(1)]],
                            texture2d<float,access::write> y [[texture(2)]],
                            texture2d<float,access::write> uv [[texture(3)]],
                            texture2d<float> filtered [[texture(4)]],
                            constant float4 &rect [[buffer(0)]], uint2 pos [[thread_position_in_grid]]) {
    if(pos.x>=uv.get_width() || pos.y>=uv.get_height()) return;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    uv.write(uvIn.read(pos),pos);
    for(uint i=0;i<4;i++) {
        uint2 p=pos*2+uint2(i&1,i>>1);
        float2 t=(float2(p)+.5)/float2(y.get_width(),y.get_height());
        float delta=filtered.sample(s,rect.xy+t*rect.zw).r;
        float code=round(yIn.read(p).x*(65535./64.));
        float step=round(clamp(delta,-4.,4.));
        if(code>68 && code<936 && isfinite(step)) code+=step;
        y.write(float4(code*(64./65535.)),p);
    }
}
)metal";

@implementation SMPVDolbyFrame {
@public
    CVPixelBufferRef _buffer, _original;
    id<MTLTexture> _y, _uv, _yIn, _uvIn;
    NSMutableArray *_held;      // what those need
    CMSampleBufferRef _sample;
    id<MTLBuffer> _total;
}
- (void)dealloc {
    for (CFTypeRef held : {(CFTypeRef)_buffer,(CFTypeRef)_original,(CFTypeRef)_sample})
        if (held) CFRelease(held);
}
@end

@implementation SMPVDolbyOutput {
    VTHDRPerFrameMetadataGenerationSessionRef _session;
    PPFrameTextures *_textures;
    CVPixelBufferPoolRef _pool;
    id<MTLDevice> _device;
    id<MTLComputePipelineState> _pipeline, _detail, _brightness;
    NSUInteger _width, _height;
    double _lastTime, _lastLuma;
}
// Compiled once and kept for the next film.
+ (NSDictionary<NSString *,id<MTLComputePipelineState>> *)kernelsOn:(id<MTLDevice>)device {
    static NSMutableDictionary *made;
    static id<MTLDevice> last;
    @synchronized(self) {
        if (made && last==device) return made;
        last=device; made=[NSMutableDictionary dictionary];
        id<MTLLibrary> library=[device newLibraryWithSource:@(conversion) options:nil error:nil];
        for (NSString *name in @[@"toHLG",@"originalDetail",@"brightness"]) {
            id<MTLFunction> function=[library newFunctionWithName:name];
            made[name]=function ? [device newComputePipelineStateWithFunction:function error:nil] : nil;
        }
        return made;
    }
}
- (instancetype)initWithDevice:(id<MTLDevice>)device fps:(double)fps {
    if (!(self=[super init])) return nil;
    _device=device;
    NSDictionary *options=@{(__bridge id)kVTHDRPerFrameMetadataGenerationOptionsKey_HDRFormats:
        @[(__bridge id)kVTHDRPerFrameMetadataGenerationHDRFormatType_DolbyVision]};
    if (VTHDRPerFrameMetadataGenerationSessionCreate(NULL,fps>0 ? fps : 30,(__bridge CFDictionaryRef)options,&_session) ||
        !(_textures=[[PPFrameTextures alloc] initWithDevice:device])) return nil;
    NSDictionary<NSString *,id<MTLComputePipelineState>> *kernels=[SMPVDolbyOutput kernelsOn:device];
    _pipeline=kernels[@"toHLG"]; _detail=kernels[@"originalDetail"]; _brightness=kernels[@"brightness"];
    if (!_pipeline || !_brightness) return nil;
    _layer=[AVSampleBufferDisplayLayer layer];
    _layer.videoGravity=AVLayerVideoGravityResizeAspect;
    _layer.hidden=YES;
    _lastTime=-1;
    return self;
}
- (void)dealloc {
    if (_pool) CFRelease(_pool);
    if (_session) CFRelease(_session);
}
- (SMPVDolbyFrame *)encode:(id<MTLTexture>)source rect:(CGRect)rect command:(id<MTLCommandBuffer>)command {
    NSUInteger w=(NSUInteger)floor(rect.size.width)&~1UL, h=(NSUInteger)floor(rect.size.height)&~1UL;
    uint32_t origin[]={(uint32_t)MAX(0,round(rect.origin.x)),(uint32_t)MAX(0,round(rect.origin.y))};
    if (!w || !h || w+origin[0]>source.width || h+origin[1]>source.height || source.framebufferOnly) return nil;
    SMPVDolbyFrame *frame=[self frameWidth:w height:h];
    if (!frame || !(frame->_total=[_device newBufferWithLength:4 options:MTLResourceStorageModeShared])) return nil;
    id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
    if (!encoder) return nil;
    [encoder setComputePipelineState:_pipeline];
    [encoder setTexture:source atIndex:0];
    [encoder setTexture:frame->_y atIndex:1];
    [encoder setTexture:frame->_uv atIndex:2];
    [encoder setBytes:origin length:sizeof(origin) atIndex:0];
    [encoder dispatchThreadgroups:MTLSizeMake((w+15)/16,(h+15)/16,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [encoder setComputePipelineState:_brightness];
    [encoder setTexture:frame->_y atIndex:0];
    [encoder setBuffer:frame->_total offset:0 atIndex:0];
    [encoder dispatchThreadgroups:MTLSizeMake(1,1,1) threadsPerThreadgroup:MTLSizeMake(16,9,1)];
    [encoder endEncoding];
    return frame;
}
- (SMPVDolbyFrame *)frameWidth:(NSUInteger)w height:(NSUInteger)h {
    if (w!=_width || h!=_height) {
        if (_pool) { CFRelease(_pool); _pool=NULL; }
        NSDictionary *attrs=@{(__bridge id)kCVPixelBufferWidthKey:@(w),(__bridge id)kCVPixelBufferHeightKey:@(h),
            (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
            (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES};
        if (CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)attrs,&_pool)) return nil;
        _width=w; _height=h; _lastTime=-1;
    }
    SMPVDolbyFrame *frame=[SMPVDolbyFrame new];
    NSDictionary *limit=@{(__bridge id)kCVPixelBufferPoolAllocationThresholdKey:@8};
    if (CVPixelBufferPoolCreatePixelBufferWithAuxAttributes(NULL,_pool,(__bridge CFDictionaryRef)limit,&frame->_buffer)) return nil;
    CVBufferRemoveAllAttachments(frame->_buffer);
    CVBufferSetAttachment(frame->_buffer,kCVImageBufferColorPrimariesKey,kCVImageBufferColorPrimaries_ITU_R_2020,kCVAttachmentMode_ShouldPropagate);
    CVBufferSetAttachment(frame->_buffer,kCVImageBufferTransferFunctionKey,kCVImageBufferTransferFunction_ITU_R_2100_HLG,kCVAttachmentMode_ShouldPropagate);
    CVBufferSetAttachment(frame->_buffer,kCVImageBufferYCbCrMatrixKey,kCVImageBufferYCbCrMatrix_ITU_R_2020,kCVAttachmentMode_ShouldPropagate);
    const MTLTextureUsage usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    frame->_held=[NSMutableArray array];
    frame->_y=[_textures textureOf:frame->_buffer plane:0 format:MTLPixelFormatR16Unorm usage:usage keep:frame->_held];
    frame->_uv=[_textures textureOf:frame->_buffer plane:1 format:MTLPixelFormatRG16Unorm usage:usage keep:frame->_held];
    return frame->_y && frame->_uv ? frame : nil;
}
- (SMPVDolbyFrame *)encodeOriginal:(CVPixelBufferRef)raw linear:(id<MTLTexture>)linear
              filtered:(id<MTLTexture>)filtered rect:(CGRect)rect command:(id<MTLCommandBuffer>)command {
    if (!_detail || !raw || CVPixelBufferGetPixelFormatType(raw)!=kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange) return nil;
    NSDictionary *tags=CFBridgingRelease(CVBufferCopyAttachments(raw,kCVAttachmentMode_ShouldPropagate));
    NSData *rpu=tags[@"DolbyVisionRPUData"];
    NSString *transfer=tags[(__bridge id)kCVImageBufferTransferFunctionKey];
    if (![rpu isKindOfClass:NSData.class] || !rpu.length ||
        ![tags[(__bridge id)kCVImageBufferColorPrimariesKey] isEqual:(__bridge id)kCVImageBufferColorPrimaries_ITU_R_2020] ||
        ![tags[(__bridge id)kCVImageBufferYCbCrMatrixKey] isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_ITU_R_2020] ||
        (![transfer isEqual:(__bridge id)kCVImageBufferTransferFunction_ITU_R_2100_HLG] &&
         ![transfer isEqual:(__bridge id)kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ])) return nil;
    NSUInteger w=CVPixelBufferGetWidth(raw),h=CVPixelBufferGetHeight(raw);
    if (w!=linear.width || h!=linear.height || (w|h)&1) return nil;
    SMPVDolbyFrame *frame=[self frameWidth:w height:h];
    if (!frame) return nil;
    frame->_original=CVPixelBufferRetain(raw);
    CVBufferRemoveAllAttachments(frame->_buffer);
    CVBufferPropagateAttachments(raw,frame->_buffer);
    frame->_yIn=[_textures textureOf:raw plane:0 format:MTLPixelFormatR16Unorm usage:MTLTextureUsageShaderRead keep:frame->_held];
    frame->_uvIn=[_textures textureOf:raw plane:1 format:MTLPixelFormatRG16Unorm usage:MTLTextureUsageShaderRead keep:frame->_held];
    if (!frame->_yIn || !frame->_uvIn) return nil;
    id<MTLComputeCommandEncoder> e=[command computeCommandEncoder];
    if (!e) return nil;
    [e setComputePipelineState:_detail];
    [e setTexture:frame->_yIn atIndex:0];
    [e setTexture:frame->_uvIn atIndex:1];
    [e setTexture:frame->_y atIndex:2];
    [e setTexture:frame->_uv atIndex:3];
    [e setTexture:filtered atIndex:4];
    float bounds[]={(float)(rect.origin.x/filtered.width),(float)(rect.origin.y/filtered.height),
                    (float)(rect.size.width/filtered.width),(float)(rect.size.height/filtered.height)};
    [e setBytes:bounds length:sizeof(bounds) atIndex:0];
    [e dispatchThreadgroups:MTLSizeMake((w+15)/16,(h+15)/16,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [e endEncoding];
    return frame;
}
- (BOOL)generate:(SMPVDolbyFrame *)frame atTime:(double)time {
    if (!frame || !isfinite(time)) return NO;
    CVPixelBufferRef const buffer=frame->_buffer, original=frame->_original;
    if (original) {
        NSDictionary *before=CFBridgingRelease(CVBufferCopyAttachments(original,kCVAttachmentMode_ShouldPropagate));
        NSDictionary *after=CFBridgingRelease(CVBufferCopyAttachments(buffer,kCVAttachmentMode_ShouldPropagate));
        if (![before[@"DolbyVisionRPUData"] isEqual:after[@"DolbyVisionRPUData"]]) return NO;
#ifdef SMPV_TEST_HDR
        CVPixelBufferLockBaseAddress(original,kCVPixelBufferLock_ReadOnly);
        CVPixelBufferLockBaseAddress(buffer,kCVPixelBufferLock_ReadOnly);
        unsigned changed=0;
        for (int plane=0;plane<2;plane++) {
            for (size_t j=0;j<CVPixelBufferGetHeightOfPlane(buffer,plane);j++) {
                auto row=[&](CVPixelBufferRef b) {
                    return (const uint16_t *)((const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(b,plane)+j*CVPixelBufferGetBytesPerRowOfPlane(b,plane));
                };
                auto src=row(original), dst=row(buffer);
                for (size_t i=0;i<_width;i++) {
                    assert(abs(src[i]-dst[i])<=(plane ? 0 : 4*64));
                    changed+=src[i]!=dst[i];
                }
            }
        }
        fprintf(stderr,"Source frame changed %u of %lu luma codes\n",changed,(unsigned long)(_width*_height));
        CVPixelBufferUnlockBaseAddress(buffer,kCVPixelBufferLock_ReadOnly);
        CVPixelBufferUnlockBaseAddress(original,kCVPixelBufferLock_ReadOnly);
#endif
        return [self package:frame atTime:time];
    }
    const double luma=*(const uint32_t *)frame->_total.contents/(65535.*144.);
#ifdef SMPV_TEST_HDR
    // The generated PQ fixture has alternating dark grey and near-1000 nit bands.
    if (CVPixelBufferLockBaseAddress(buffer,kCVPixelBufferLock_ReadOnly)) return NO;
    auto base=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(buffer,0);
    const size_t stride=CVPixelBufferGetBytesPerRowOfPlane(buffer,0);
    double seen=0;
    for (NSUInteger j=0;j<9;j++) {
        auto row=(const uint16_t *)(base+stride*((2*j+1)*_height/18));
        for (NSUInteger i=0;i<16;i++) seen+=row[(2*i+1)*_width/32]/(65535.*144.);
    }
    assert(fabs(seen-luma)<.0001);
    int dark=1023, bright=0;
    for (NSUInteger i=0;i<_width;i++) {
        int code=((const uint16_t *)base)[i]>>6;
        dark=MIN(dark,code); bright=MAX(bright,code);
    }
    assert(dark>=64 && dark<450 && bright>800 && bright<=940);
    CVPixelBufferUnlockBaseAddress(buffer,kCVPixelBufferLock_ReadOnly);
#endif
    BOOL cut=_lastTime<0 || time<_lastTime || time-_lastTime>.3 || fabs(luma-_lastLuma)>.15;
    _lastTime=time; _lastLuma=luma;
#ifdef SMPV_TEST_HDR
    if (getenv("SMPV_SIMULATE_METADATA_FAILURE")) return NO;
#endif
    if (VTHDRPerFrameMetadataGenerationSessionAttachMetadata(_session,buffer,cut)) return NO;
    // Fail closed if the OS did not supply a fresh propagating RPU.
    NSDictionary *attachments=CFBridgingRelease(CVBufferCopyAttachments(buffer,kCVAttachmentMode_ShouldPropagate));
    NSData *rpu=attachments[@"DolbyVisionRPUData"];
    if (![rpu isKindOfClass:NSData.class] || !rpu.length) return NO;
    return [self package:frame atTime:time];
}
- (BOOL)package:(SMPVDolbyFrame *)frame atTime:(double)time {
    CMVideoFormatDescriptionRef format=NULL;
    if (CMVideoFormatDescriptionCreateForImageBuffer(NULL,frame->_buffer,&format)) return NO;
    CMSampleTimingInfo timing={kCMTimeInvalid,CMTimeMakeWithSeconds(time,60000),kCMTimeInvalid};
    OSStatus status=CMSampleBufferCreateReadyWithImageBuffer(NULL,frame->_buffer,format,&timing,&frame->_sample);
    CFRelease(format);
    if (status) return NO;
    NSArray *items=(__bridge NSArray *)CMSampleBufferGetSampleAttachmentsArray(frame->_sample,true);
    items.firstObject[(__bridge id)kCMSampleAttachmentKey_DisplayImmediately]=@YES;
    return YES;
}
- (BOOL)present:(SMPVDolbyFrame *)frame {
    AVSampleBufferVideoRenderer *renderer=_layer.sampleBufferRenderer;
    if (!frame->_sample || renderer.status==AVQueuedSampleBufferRenderingStatusFailed || !renderer.readyForMoreMediaData) return NO;
    [renderer enqueueSampleBuffer:frame->_sample];
    return renderer.status!=AVQueuedSampleBufferRenderingStatusFailed;
}
@end
