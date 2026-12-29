#import "PPSmaller.h"
#import "PPFrameTextures.h"
#include "PPSizing.h"

static const char *Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
struct Line { int taps, across; };
template <typename Film> float4 sized(Film film,constant Line &line,constant float *numbers,uint place,uint other) {
    constant float *own=numbers+place*uint(line.taps+3);
    constant int *places=(constant int *)own;
    const int from=places[0], left=places[1], right=places[2];
    float4 sum=0, low=INFINITY, high=-INFINITY;
    for (int i=0;i<line.taps;i++) {
        const uint at=uint(from+i);
        const float4 one=float4(film.read(line.across ? uint2(at,other) : uint2(other,at)));
        sum+=one*own[3+i];
        if (from+i>=left && from+i<=right) { low=min(low,one); high=max(high,one); }
    }
    return mix(sum,clamp(sum,low,high),.8);
}
kernel void across(texture2d<ushort,access::read> film [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                   constant float *numbers [[buffer(0)]], constant Line &line [[buffer(1)]], uint2 at [[thread_position_in_grid]]) {
    if (at.x>=out.get_width() || at.y>=out.get_height()) return;
    out.write(sized(film,line,numbers,at.x,at.y),at);
}
// Ten bits, as the film has them.
kernel void down(texture2d<float,access::read> film [[texture(0)]], texture2d<ushort,access::write> out [[texture(1)]],
                 constant float *numbers [[buffer(0)]], constant Line &line [[buffer(1)]], uint2 at [[thread_position_in_grid]]) {
    if (at.x>=out.get_width() || at.y>=out.get_height()) return;
    const float4 sum=sized(film,line,numbers,at.y,at.x);
    out.write(ushort4(clamp(round(sum/64),0.f,1023.f))<<6,at);
}
)metal";

@implementation PPSmaller {
    id<MTLDevice> _device;
    id<MTLComputePipelineState> _across, _down;
    PPFrameTextures *_textures;
    CVPixelBufferPoolRef _pool;
    NSArray *_made;                         // what the tables below were made for
    id<MTLBuffer> _lines[2][2];             // of light and colour, across and down
    int _taps[2][2];
    NSArray<id<MTLTexture>> *_between;
}
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    _device=device;
    _textures=[[PPFrameTextures alloc] initWithDevice:device];
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:@(Kernels) options:nil error:&error];
    id<MTLFunction> across=[library newFunctionWithName:@"across"], down=[library newFunctionWithName:@"down"];
    if (across && down) {
        _across=[device newComputePipelineStateWithFunction:across error:&error];
        _down=[device newComputePipelineStateWithFunction:down error:&error];
    }
#ifdef DEBUG
    if (!_across || !_down) NSLog(@"Smaller pictures: %@",error);
#endif
    return _textures && _across && _down ? self : nil;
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
            sizing::smaller((int)from[way]/2,(int)to[way]/2,step,(first+own*step-own)/2)};
        for (int part=0;part<2;part++) {
            _taps[part][way]=lines[part].taps;
            _lines[part][way]=[_device newBufferWithBytes:lines[part].numbers.data() length:lines[part].numbers.size()*sizeof(float) options:MTLResourceStorageModeShared];
            if (!_lines[part][way]) return NO;
        }
    }
    id<MTLTexture> light=[self between:MTLPixelFormatR32Float width:wide height:h], colour=[self between:MTLPixelFormatRG32Float width:wide/2 height:h/2];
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
        const struct { int32_t taps, across; } line={_taps[part][way],!way};
        [encoder setComputePipelineState:way ? _down : _across];
        [encoder setTexture:way ? _between[part] : films[part] atIndex:0];
        [encoder setTexture:into atIndex:1];
        [encoder setBuffer:_lines[part][way] offset:0 atIndex:0];
        [encoder setBytes:&line length:sizeof(line) atIndex:1];
        [encoder dispatchThreadgroups:MTLSizeMake((into.width+15)/16,(into.height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
    }
    [encoder endEncoding];
    return out;
}
@end
