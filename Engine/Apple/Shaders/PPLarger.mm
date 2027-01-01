#import "PPLarger.h"
#import "PPFollower.h"
#import "PPTruer.h"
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
SIZES(acrossBoth,float) {
    BEGIN(at.x)
    float2 sum=0;
    for (int i=0;i<line.taps;i++) sum+=film.read(uint2(from+i,at.y)).rg*own[1+i];
    out.write(float4(sum,0,0),at);
}
// Blue and red of the network in one, and near the film's own: joinTint in metal-support.metal.
kernel void nearTheFilm(texture2d<float,access::read> made [[texture(0)]], texture2d<float,access::write> out [[texture(1)]], texture2d<ushort,access::read> film [[texture(2)]],
                        constant Line &line [[buffer(1)]], uint2 at [[thread_position_in_grid]]) {
    const uint2 size=uint2(out.get_width(),out.get_height()), dots=uint2(film.get_width(),film.get_height());
    if (at.x>=size.x || at.y>=size.y) return;
    const int2 place=int2(at*dots/size);
    float2 low=INFINITY, high=-INFINITY;
    for (int y=-1;y<=1;y++) for (int x=-1;x<=1;x++) {
        const float2 near=float2(film.read(uint2(clamp(place+int2(x,y),int2(0),int2(dots)-1))).rg);
        low=min(low,near); high=max(high,near);
    }
    low=(low/64-512)/896; high=(high/64-512)/896;
    const float2 room=.5*(high-low)+1/224.f, own=float2(made.read(at).r,made.read(at+uint2(0,uint(line.rows))).r);
    out.write(float4(clamp(own,low-room,high+room),0,0),at);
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
// With six bits more, for colour that follows light after this.
SIZES(downColourFiner,ushort) {
    BEGIN(at.y)
    float2 sum=0;
    for (int i=0;i<line.taps;i++) sum+=film.read(uint2(at.x,from+i)).rg*own[1+i];
    out.write(ushort4(ushort2(clamp(round((sum*896+512)*64),256.f,65216.f)),0,0),at);
}
)metal";

// The curves are those of ordinary films: Kaiser's window of three dots for light, and Catmull-Rom for colour, which gets more dots.
// `aside` says how many dots further on what is wanted lies.
static std::vector<float> line(int length,int count,double step,bool light,int *taps,double aside=0) {
    const double wide=std::max(1.,step), most=light ? 3 : 2, reach=most*wide;
    *taps=std::min((int)std::floor(2*reach)+1,length);
    const int row=*taps+1, last=length-1;
    std::vector<float> all((size_t)count*row);
    for (int at=0;at<count;at++) {
        const double centre=length/2.-.5+(at-(count/2.-.5))*step+aside;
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
    PPFollower *_follower;                          // not there when its shaders don't build, and then colour is as the network makes it
    PPTruer *_truer;                                // the same for light
    id<MTLComputePipelineState> _finer;             // colour down, for it
    id<MTLComputePipelineState> _near, _both;       // the network's colour near the film's own, and then across
}
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    _device=device; _follows=YES;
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
    id<MTLFunction> finer=[library newFunctionWithName:@"downColourFiner"];
    _finer=finer ? [device newComputePipelineStateWithFunction:finer error:&error] : nil;
    id<MTLFunction> near=[library newFunctionWithName:@"nearTheFilm"], both=[library newFunctionWithName:@"acrossBoth"];
    _near=near ? [device newComputePipelineStateWithFunction:near error:&error] : nil;
    _both=both ? [device newComputePipelineStateWithFunction:both error:&error] : nil;
    if (_finer) _follower=[[PPFollower alloc] initWithDevice:device];
    if (_follower) _truer=[[PPTruer alloc] initWithDevice:device met:NO];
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
    // The network was taught with colour that lies between two rows, as ordinary films have it. In HDR it mostly lies on the upper one, and then what
    // comes out lies a quarter of a dot higher as well.
    const double aside=PPColourIsAbove(film) ? .25 : 0;
    NSArray *now=@[@(w),@(h),@(wide),@(high),@(step),@(_down),@(times),@(aside)];
    if ([_made isEqual:now]) return YES;
    _made=nil;
    if (_pool) { CFRelease(_pool); _pool=NULL; }
    NSDictionary *all=@{(__bridge id)kCVPixelBufferWidthKey:@(wide),(__bridge id)kCVPixelBufferHeightKey:@(high),
        (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange),
        (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES};
    if (CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)all,&_pool)) return NO;
    const size_t from[2][2]={{larger.width,larger.height},{w,h}}, to[]={wide,high};
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        const double each=way && _down>0 ? _down : step;
        const std::vector<float> numbers=line((int)from[part][way],(int)to[way],part ? each : each*times,!part,&_taps[part][way],part && way ? aside : 0);
        _lines[part][way]=[_device newBufferWithBytes:numbers.data() length:numbers.size()*sizeof(float) options:MTLResourceStorageModeShared];
        if (!_lines[part][way]) return NO;
    }
    id<MTLTexture> light=[self between:MTLPixelFormatR16Float width:wide height:larger.height], colour=[self between:MTLPixelFormatRG16Float width:wide height:h];
    if (!light || !colour) return NO;
    id<MTLTexture> near=_near && _both ? [self between:MTLPixelFormatRG16Float width:w height:h] : nil;
    _between=near ? @[light,colour,near] : @[light,colour];
    _made=now;
    return YES;
}
- (BOOL)drawn { return _follower.drawn; }
- (void)setDrawn:(BOOL)drawn { _follower.drawn=drawn; }
- (double)sharper { return _follower ? _follower.sharper : 1; }
- (void)setSharper:(double)sharper { _follower.sharper=sharper; }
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
    id<MTLTexture> outs[]={[_textures textureOf:out plane:0 format:MTLPixelFormatR16Uint usage:MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite keep:held],
        [_textures textureOf:out plane:1 format:MTLPixelFormatRG16Uint usage:MTLTextureUsageShaderWrite keep:held]}, films[]={larger.luma,larger.tint};
    id<MTLComputeCommandEncoder> encoder=outs[0] && outs[1] ? [command computeCommandEncoder] : nil;
    if (!encoder) { CVPixelBufferRelease(out); *result=kCVReturnError; return NULL; }
    [held addObject:larger];
    // How light and colour go together is read from the film itself, which has only what the network was given.
    id<MTLTexture> own[2]={};
    if (CVPixelBufferGetPixelFormatType(film)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange)
        for (int part=0;part<2;part++) own[part]=[_textures textureOf:film plane:part format:part ? MTLPixelFormatRG16Uint : MTLPixelFormatR16Uint usage:MTLTextureUsageShaderRead keep:held];
    id<MTLTexture> before=_follows && own[0] && own[1] ? [_follower placeFor:outs[1].width height:outs[1].height film:own[1]] : nil;
    // Light loses what compression left behind once it has its size. Drawn films don't gain by it.
    id<MTLTexture> cleaned=before && !_follower.drawn ? [_truer placeFor:outs[0].width height:outs[0].height] : nil;
    const BOOL near=own[1] && _between.count>2;
    if (near) {
        const int32_t about[]={0,(int32_t)larger.tintRows};
        [encoder setComputePipelineState:_near];
        [encoder setTexture:larger.tint atIndex:0];
        [encoder setTexture:_between[2] atIndex:1];
        [encoder setTexture:own[1] atIndex:2];
        [encoder setBytes:about length:sizeof(about) atIndex:1];
        [encoder dispatchThreadgroups:MTLSizeMake((_between[2].width+15)/16,(_between[2].height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
        films[1]=_between[2];
    }
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        const BOOL finer=before && part && way;
        id<MTLTexture> into=finer ? before : cleaned && !part && way ? cleaned : way ? outs[part] : _between[part];
        const int32_t about[]={_taps[part][way],(int32_t)larger.tintRows};
        [encoder setComputePipelineState:finer ? _finer : near && part && !way ? _both : _sizing[part][way]];
        [encoder setTexture:way ? _between[part] : films[part] atIndex:0];
        [encoder setTexture:into atIndex:1];
        [encoder setBuffer:_lines[part][way] offset:0 atIndex:0];
        [encoder setBytes:about length:sizeof(about) atIndex:1];
        [encoder dispatchThreadgroups:MTLSizeMake((into.width+15)/16,(into.height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
    }
    if (cleaned) [_truer cleanInto:outs[0] strength:.7*PPTruerShare(_follower.sharper,2.3) mix:nil on:encoder];
    if (before) {
        const BOOL centre=[CFBridgingRelease(CVBufferCopyAttachment(film,kCVImageBufferChromaLocationTopFieldKey,NULL)) isEqual:(__bridge id)kCVImageBufferChromaLocation_Center];
        [_follower follow:outs[0] into:outs[1] film:{own[0],own[1],{step,_down>0 ? _down : step},{centre ? .25f : 0,PPColourIsAbove(film) ? 0 : .25f},{1/64.f,1/64.f},YES} on:encoder];
    }
    [encoder endEncoding];
    return out;
}
@end
