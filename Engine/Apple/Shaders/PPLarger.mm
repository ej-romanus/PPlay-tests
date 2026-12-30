#import "PPLarger.h"
#import "PPFrameTextures.h"
#import "SMPVMetalGraph.h"
#include "PPSizing.h"
#include <algorithm>
#include <cmath>
#include <vector>

NSString * const PPLargerNetwork=@"Neural engine ArtCNN_C4F16_Film";

static const char *Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
// How many dots go into one, and where red begins below blue. Before the shares of each dot is where they begin.
struct Line { int taps, rows; };
#define SIZES(name,Out) kernel void name(texture2d<float,access::read> film [[texture(0)]], texture2d<Out,access::write> out [[texture(1)]], \
    constant float *numbers [[buffer(0)]], constant Line &line [[buffer(1)]], uint2 at [[thread_position_in_grid]])
#define BEGIN(place) if (at.x>=out.get_width() || at.y>=out.get_height()) return; \
    constant float *own=numbers+place*uint(line.taps+1); const uint from=uint(as_type<int>(own[0]));
SIZES(acrossLight,float) {
    BEGIN(at.x)
    float sum=0;
    for (int i=0;i<line.taps;i++) sum+=film.read(uint2(from+i,at.y)).r*own[1+i];
    out.write(float4(sum),at);
}
SIZES(acrossColour,float) {
    BEGIN(at.x)
    float2 sum=0;
    for (int i=0;i<line.taps;i++) sum+=float2(film.read(uint2(from+i,at.y)).r,film.read(uint2(from+i,at.y+uint(line.rows))).r)*own[1+i];
    out.write(float4(sum,0,0),at);
}
// Ten bits in the film's own range: light from 64 to 940, and colour 448 to each side of 512.
SIZES(downLight,ushort) {
    BEGIN(at.y)
    float sum=0;
    for (int i=0;i<line.taps;i++) sum+=film.read(uint2(at.x,from+i)).r*own[1+i];
    out.write(ushort4(ushort(clamp(round(sum*876+64),4.f,1019.f))<<6),at);
}
SIZES(downColour,ushort) {
    BEGIN(at.y)
    float2 sum=0;
    for (int i=0;i<line.taps;i++) sum+=film.read(uint2(at.x,from+i)).rg*own[1+i];
    out.write(ushort4(ushort2(clamp(round(sum*896+512),4.f,1019.f))<<6,0,0),at);
}
)metal";

// The curves are those of ordinary films: Kaiser's window of three dots for light, and Catmull-Rom for colour, which gets more dots.
static std::vector<float> line(int length,int count,double step,bool light,int *taps) {
    const double wide=std::max(1.,step), most=light ? 3 : 2, reach=most*wide;
    *taps=std::min((int)std::floor(2*reach)+1,length);
    const int row=*taps+1, last=length-1;
    std::vector<float> all((size_t)count*row);
    for (int at=0;at<count;at++) {
        const double centre=length/2.-.5+(at-(count/2.-.5))*step;
        const int from=(int)std::ceil(centre-reach), start=std::min(std::max(from,0),last+1-*taps);
        float *own=&all[(size_t)at*row];
        memcpy(own,&start,sizeof(start));
        double total=0;
        auto share=[&](int i) { const double x=std::fabs(i-centre)/wide; return light ? sizing::kaiser(x,most) : x<1 ? (1.5*x-2.5)*x*x+1 : x<2 ? ((-.5*x+2.5)*x-4)*x+2 : 0; };
        for (int i=from;i<=centre+reach;i++) total+=share(i);
        // Beyond the film its edge goes on.
        for (int i=from;i<=centre+reach;i++) own[1+std::min(std::max(std::min(std::max(i,0),last)-start,0),*taps-1)]+=(float)(share(i)/total);
    }
    return all;
}

@implementation PPLarger {
    id<MTLDevice> _device;
    id<MTLComputePipelineState> _sizing[2][2];      // of light and colour, across and down
    PPFrameTextures *_textures;
    CVPixelBufferPoolRef _pool;
    NSArray *_made;                                 // what the tables below were made for
    id<MTLBuffer> _lines[2][2];
    int _taps[2][2];
    NSArray<id<MTLTexture>> *_between;
}
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    _device=device;
    _textures=[[PPFrameTextures alloc] initWithDevice:device];
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:@(Kernels) options:nil error:&error];
    NSString *names[2][2]={{@"acrossLight",@"downLight"},{@"acrossColour",@"downColour"}};
    BOOL all=_textures!=nil;
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        id<MTLFunction> function=[library newFunctionWithName:names[part][way]];
        _sizing[part][way]=function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
        all=all && _sizing[part][way];
    }
#ifdef DEBUG
    if (!all) NSLog(@"Larger pictures: %@",error);
#endif
    return all ? self : nil;
}
- (void)dealloc { if (_pool) CFRelease(_pool); }
- (id<MTLTexture>)between:(MTLPixelFormat)format width:(NSUInteger)width height:(NSUInteger)height {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    what.storageMode=MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:what];
}
// For a film and a screen of these sizes, once.
- (BOOL)prepare:(SMPVLarger *)larger film:(CVPixelBufferRef)film to:(CGSize)dots step:(double)step {
    const size_t w=CVPixelBufferGetWidth(film), h=CVPixelBufferGetHeight(film), wide=(size_t)dots.width, high=(size_t)dots.height;
    const double times=(double)larger.width/w;
    NSArray *now=@[@(w),@(h),@(wide),@(high),@(step),@(times)];
    if ([_made isEqual:now]) return YES;
    _made=nil;
    if (_pool) { CFRelease(_pool); _pool=NULL; }
    NSDictionary *all=@{(__bridge id)kCVPixelBufferWidthKey:@(wide),(__bridge id)kCVPixelBufferHeightKey:@(high),
        (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange),
        (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES};
    if (CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)all,&_pool)) return NO;
    const size_t from[2][2]={{larger.width,larger.height},{w,h}}, to[]={wide,high};
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        const std::vector<float> numbers=line((int)from[part][way],(int)to[way],part ? step : step*times,!part,&_taps[part][way]);
        _lines[part][way]=[_device newBufferWithBytes:numbers.data() length:numbers.size()*sizeof(float) options:MTLResourceStorageModeShared];
        if (!_lines[part][way]) return NO;
    }
    id<MTLTexture> light=[self between:MTLPixelFormatR16Float width:wide height:larger.height], colour=[self between:MTLPixelFormatRG16Float width:wide height:h];
    if (!light || !colour) return NO;
    _between=@[light,colour];
    _made=now;
    return YES;
}
- (CVPixelBufferRef)encode:(SMPVLarger *)larger like:(CVPixelBufferRef)film to:(CGSize)dots step:(double)step
                        on:(id<MTLCommandBuffer>)command keep:(NSMutableArray *)held result:(CVReturn *)result {
    *result=kCVReturnInvalidArgument;
    // The network gives light from 0 to 1 and colour around zero, both whole and in the film's place.
    if (dots.width<16 || dots.height<16 || !(step>0) || !larger.luma || !larger.tint || larger.margin || larger.from || larger.scale!=1 || larger.offset ||
        larger.width<CVPixelBufferGetWidth(film) || ![self prepare:larger film:film to:dots step:step]) return NULL;
    CVPixelBufferRef out=NULL;
    NSDictionary *limit=@{(__bridge id)kCVPixelBufferPoolAllocationThresholdKey:@12};
    if ((*result=CVPixelBufferPoolCreatePixelBufferWithAuxAttributes(NULL,_pool,(__bridge CFDictionaryRef)limit,&out))) return NULL;
    CVBufferRemoveAllAttachments(out);
    CVBufferPropagateAttachments(film,out);
    // What isn't true any more: its size, and where every four dots have their colour.
    for (CFStringRef old : {kCVImageBufferCleanApertureKey,kCVImageBufferDisplayDimensionsKey,kCVImageBufferChromaLocationTopFieldKey,kCVImageBufferChromaLocationBottomFieldKey}) CVBufferRemoveAttachment(out,old);
    id<MTLTexture> outs[]={[_textures textureOf:out plane:0 format:MTLPixelFormatR16Uint usage:MTLTextureUsageShaderWrite keep:held],
        [_textures textureOf:out plane:1 format:MTLPixelFormatRG16Uint usage:MTLTextureUsageShaderWrite keep:held]}, films[]={larger.luma,larger.tint};
    id<MTLComputeCommandEncoder> encoder=outs[0] && outs[1] ? [command computeCommandEncoder] : nil;
    if (!encoder) { CVPixelBufferRelease(out); *result=kCVReturnError; return NULL; }
    [held addObject:larger];
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        id<MTLTexture> into=way ? outs[part] : _between[part];
        const int32_t about[]={_taps[part][way],(int32_t)larger.tintRows};
        [encoder setComputePipelineState:_sizing[part][way]];
        [encoder setTexture:way ? _between[part] : films[part] atIndex:0];
        [encoder setTexture:into atIndex:1];
        [encoder setBuffer:_lines[part][way] offset:0 atIndex:0];
        [encoder setBytes:about length:sizeof(about) atIndex:1];
        [encoder dispatchThreadgroups:MTLSizeMake((into.width+15)/16,(into.height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
    }
    [encoder endEncoding];
    return out;
}
@end
