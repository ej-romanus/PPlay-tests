#import "PPSmaller.h"
#import "PPFrameTextures.h"
#include "PPSizing.h"

static const char *Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
struct Line { int taps; };
constexpr sampler quads(coord::normalized,address::clamp_to_edge,filter::nearest);
// Four dots at once, around a corner: two that follow each other, and the same two of the line beside it. Of colour both parts.
template <typename Film> void take(Film film,float2 at,bool across,thread float2 &one,thread float2 &next) {
    const float4 q=float4(film.gather(quads,at));
    one=float2(q.w,across ? q.x : q.z); next=float2(across ? q.z : q.x,q.y);
}
template <typename Film> void take(Film film,float2 at,bool across,thread float4 &one,thread float4 &next) {
    const float4 u=float4(film.gather(quads,at,int2(0),component::x)), v=float4(film.gather(quads,at,int2(0),component::y));
    one=float4(u.w,across ? u.x : u.z,v.w,across ? v.x : v.z); next=float4(across ? u.z : u.x,u.y,across ? v.z : v.x,v.y);
}
// One dot of the smaller picture in two lines beside each other, which is a quarter of the reading of one after the other.
template <typename T,typename Film> T sized(Film film,constant Line &line,constant float *numbers,uint place,uint pair,bool across) {
    constant float *own=numbers+place*uint(line.taps+3);
    constant int *places=(constant int *)own;
    const int from=places[0], left=places[1]-from, right=places[2]-from;
    const float2 size=float2(film.get_width(),film.get_height());
    T sum=0, low=INFINITY, high=-INFINITY;
    for (int i=0;i<line.taps;i+=2) {
        const float along=float(from+i+1), beside=float(pair*2+1);
        T one, next;
        take(film,(across ? float2(along,beside) : float2(beside,along))/size,across,one,next);
        sum+=one*own[3+i];
        if (i+1<line.taps) sum+=next*own[4+i];
        if (i>=left && i<=right) { low=min(low,one); high=max(high,one); }
        if (i+1>=left && i+1<=right) { low=min(low,next); high=max(high,next); }
    }
    return mix(sum,clamp(sum,low,high),.8f);
}
// Between both ways a dot has sixteen bits, with room for what goes beyond black and white.
constant float Room=.75, Below=.125;
#define SMALLER(name,T,Film,Out) kernel void name(texture2d<Film> film [[texture(0)]], texture2d<Out,access::write> out [[texture(1)]], \
    constant float *numbers [[buffer(0)]], constant Line &line [[buffer(1)]], uint2 at [[thread_position_in_grid]])
SMALLER(acrossLight,float2,ushort,float) {
    const uint y=at.y*2;
    if (at.x>=out.get_width() || y>=out.get_height()) return;
    const float2 sum=sized<float2>(film,line,numbers,at.x,at.y,true)/65535*Room+Below;
    out.write(float4(sum.x),uint2(at.x,y));
    if (y+1<out.get_height()) out.write(float4(sum.y),uint2(at.x,y+1));
}
SMALLER(acrossColour,float4,ushort,float) {
    const uint y=at.y*2;
    if (at.x>=out.get_width() || y>=out.get_height()) return;
    const float4 sum=sized<float4>(film,line,numbers,at.x,at.y,true)/65535*Room+Below;
    out.write(float4(sum.xz,0,0),uint2(at.x,y));
    if (y+1<out.get_height()) out.write(float4(sum.yw,0,0),uint2(at.x,y+1));
}
// Ten bits, as the film has them.
template <typename T> T ten(T sum) { return clamp(round((sum-Below)*(65535/(Room*64))),0.f,1023.f); }
SMALLER(downLight,float2,float,ushort) {
    const uint x=at.x*2;
    if (x>=out.get_width() || at.y>=out.get_height()) return;
    const ushort2 dots=ushort2(ten(sized<float2>(film,line,numbers,at.y,at.x,false)))<<6;
    out.write(ushort4(dots.x),uint2(x,at.y));
    if (x+1<out.get_width()) out.write(ushort4(dots.y),uint2(x+1,at.y));
}
SMALLER(downColour,float4,float,ushort) {
    const uint x=at.x*2;
    if (x>=out.get_width() || at.y>=out.get_height()) return;
    const ushort4 dots=ushort4(ten(sized<float4>(film,line,numbers,at.y,at.x,false)))<<6;
    out.write(ushort4(dots.xz,0,0),uint2(x,at.y));
    if (x+1<out.get_width()) out.write(ushort4(dots.yw,0,0),uint2(x+1,at.y));
}
)metal";

// Nobody sees the finest detail of colour, which is half as fine as light to begin with. This keeps 98% of it.
static const double ColourReach=4;

@implementation PPSmaller {
    id<MTLDevice> _device;
    id<MTLComputePipelineState> _sizing[2][2];      // of light and colour, across and down
    PPFrameTextures *_textures;
    CVPixelBufferPoolRef _pool;
    NSArray *_made;                         // what the tables below were made for
    id<MTLBuffer> _lines[2][2];                     // the same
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
    if (!all) NSLog(@"Smaller pictures: %@",error);
#endif
    return all ? self : nil;
}
- (void)dealloc { if (_pool) CFRelease(_pool); }
+ (CGSize)dotsFor:(CGSize)place in:(CGSize)all {
    auto even=[](double a,double b) { return (double)((long)MIN(round(a),round(b))&~1L); };
    return CGSizeMake(even(place.width,all.width),even(place.height,all.height));
}
- (id<MTLTexture>)between:(MTLPixelFormat)format width:(NSUInteger)width height:(NSUInteger)height {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    what.storageMode=MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:what];
}
// For a film and a screen of these sizes, once.
- (BOOL)prepare:(CVPixelBufferRef)film to:(CGSize)dots step:(double)step {
    const size_t w=CVPixelBufferGetWidth(film), h=CVPixelBufferGetHeight(film);
    const size_t wide=(size_t)dots.width, high=(size_t)dots.height;
    // Where in every four dots their colour is. In the smaller picture it is in the same place.
    NSString *place=CFBridgingRelease(CVBufferCopyAttachment(film,kCVImageBufferChromaLocationTopFieldKey,NULL));
    const BOOL top=[place isEqual:(__bridge id)kCVImageBufferChromaLocation_TopLeft], centre=[place isEqual:(__bridge id)kCVImageBufferChromaLocation_Center];
    NSArray *now=@[@(w),@(h),@(wide),@(high),@(step),@(top),@(centre)];
    if ([_made isEqual:now]) return YES;
    _made=nil;
    if (_pool) { CFRelease(_pool); _pool=NULL; }
    NSDictionary *all=@{(__bridge id)kCVPixelBufferWidthKey:@(wide),(__bridge id)kCVPixelBufferHeightKey:@(high),
        (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
        (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES};
    if (CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)all,&_pool)) return NO;
    const double from[]={(double)w,(double)h}, to[]={(double)wide,(double)high}, aside[]={centre ? .5 : 0,top ? 0 : .5};
    for (int way=0;way<2;way++) {
        // Around the middle of both.
        const double first=from[way]/2-.5-(to[way]/2-.5)*step, own=aside[way];
        const sizing::Line lines[]={sizing::smaller((int)from[way],(int)to[way],step,first),
            sizing::smaller((int)from[way]/2,(int)to[way]/2,step,(first+own*step-own)/2,ColourReach)};
        for (int part=0;part<2;part++) {
            _taps[part][way]=lines[part].taps;
            _lines[part][way]=[_device newBufferWithBytes:lines[part].numbers.data() length:lines[part].numbers.size()*sizeof(float) options:MTLResourceStorageModeShared];
            if (!_lines[part][way]) return NO;
        }
    }
    id<MTLTexture> light=[self between:MTLPixelFormatR16Unorm width:wide height:h], colour=[self between:MTLPixelFormatRG16Unorm width:wide/2 height:h/2];
    if (!light || !colour) return NO;
    _between=@[light,colour];
    _made=now;
    return YES;
}
- (CVPixelBufferRef)encode:(id<MTLTexture>)light colour:(id<MTLTexture>)colour like:(CVPixelBufferRef)film to:(CGSize)dots step:(double)step
                        on:(id<MTLCommandBuffer>)command keep:(NSMutableArray *)held result:(CVReturn *)result {
    *result=kCVReturnInvalidArgument;
    if (dots.width<16 || dots.height<16 || step<1 || light.width!=CVPixelBufferGetWidth(film) || light.height!=CVPixelBufferGetHeight(film) ||
        colour.width!=light.width/2 || colour.height!=light.height/2 || ![self prepare:film to:dots step:step]) return NULL;
    CVPixelBufferRef out=NULL;
    NSDictionary *limit=@{(__bridge id)kCVPixelBufferPoolAllocationThresholdKey:@12};
    if ((*result=CVPixelBufferPoolCreatePixelBufferWithAuxAttributes(NULL,_pool,(__bridge CFDictionaryRef)limit,&out))) return NULL;
    // All that the film says about its colours, its brightness and each scene. Only what it says about its size isn't true any more.
    CVBufferRemoveAllAttachments(out);
    CVBufferPropagateAttachments(film,out);
    CVBufferRemoveAttachment(out,kCVImageBufferCleanApertureKey);
    CVBufferRemoveAttachment(out,kCVImageBufferDisplayDimensionsKey);
    id<MTLTexture> outs[]={[_textures textureOf:out plane:0 format:MTLPixelFormatR16Uint usage:MTLTextureUsageShaderWrite keep:held],
        [_textures textureOf:out plane:1 format:MTLPixelFormatRG16Uint usage:MTLTextureUsageShaderWrite keep:held]}, films[]={light,colour};
    id<MTLComputeCommandEncoder> encoder=outs[0] && outs[1] ? [command computeCommandEncoder] : nil;
    if (!encoder) { CVPixelBufferRelease(out); *result=kCVReturnError; return NULL; }
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        id<MTLTexture> into=way ? outs[part] : _between[part];
        const int32_t taps=_taps[part][way];
        [encoder setComputePipelineState:_sizing[part][way]];
        [encoder setTexture:way ? _between[part] : films[part] atIndex:0];
        [encoder setTexture:into atIndex:1];
        [encoder setBuffer:_lines[part][way] offset:0 atIndex:0];
        [encoder setBytes:&taps length:sizeof(taps) atIndex:1];
        // Each thread makes two dots.
        const NSUInteger wide=way ? (into.width+1)/2 : into.width, high=way ? into.height : (into.height+1)/2;
        [encoder dispatchThreadgroups:MTLSizeMake((wide+15)/16,(high+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
    }
    [encoder endEncoding];
    return out;
}
@end
