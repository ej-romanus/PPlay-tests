#import "PPLarger.h"
#import "PPFollower.h"
#import "PPTruer.h"
#import "PPFrameTextures.h"
#import "SMPVMetalGraph.h"
#include "PPSizing.h"
#include "PPStrips.h"
#include <algorithm>
#include <cmath>
#include <vector>

NSString * const PPLargerNetwork=@"Neural engine ArtCNN_C4F16_Film";

static const char *Kernels=R"metal(
// Ten bits in the film's own range: light from 64 to 940, and colour 448 to each side of 512.
ushort4 tenLight(float4 sum) { return ushort4(clamp(round(sum*876+64),4.f,1019.f))<<6; }
ushort4 tenColour(float4 sum) { return ushort4(clamp(round(sum*896+512),4.f,1019.f))<<6; }
// With six bits more, for colour that follows light after this.
ushort4 finerColour(float4 sum) { return ushort4(clamp(round((sum*896+512)*64),256.f,65216.f)); }

// Exact 1:1 when the network already has the screen's size: no resampling passes, no blur or ringing.
kernel void sameLight(texture2d<float,access::read> film [[texture(0)]], texture2d<ushort,access::write> out [[texture(16)]], uint2 at [[thread_position_in_grid]]) {
    const uint2 base=at*2;
    if (base.x>=out.get_width() || base.y>=out.get_height()) return;
    for (uint j=0;j<2;j++) for (uint i=0;i<2;i++) {
        const uint2 p=base+uint2(i,j);
        if (p.x<out.get_width() && p.y<out.get_height())
            out.write(ushort4(ushort(clamp(round(film.read(p).r*876+64),4.f,1019.f))<<6),p);
    }
}

// Four dots in two lines at once (PPStrips.h). When the network's 2x picture gets smaller for the screen, squaring its values keeps fine contrast without
// the dark-edge collapse of full PQ nits.
struct Lit { float4 operator()(float4 value) const { return value*abs(value); } };
STRIP(acrossLight,float,float) {
    if (at.x*4>=out.get_width() || at.y*2>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,line,numbers,at.x,at.y,true,sums);
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) out.write(float4(sums[s][k]),uint2(at.x*4+k,at.y*2+s));
}
STRIP(acrossLightLit,float,float) {
    if (at.x*4>=out.get_width() || at.y*2>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,line,numbers,at.x,at.y,true,sums,Lit{});
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) out.write(float4(sums[s][k]),uint2(at.x*4+k,at.y*2+s));
}
STRIP(downLight,float,ushort) {
    if (at.x*2>=out.get_width() || at.y*4>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,line,numbers,at.y,at.x,false,sums);
    for (uint s=0;s<2;s++) {
        const ushort4 dots=tenLight(sums[s]);
        for (uint k=0;k<4;k++) out.write(ushort4(dots[k]),uint2(at.x*2+s,at.y*4+k));
    }
}
STRIP(downLightLit,float,ushort) {
    if (at.x*2>=out.get_width() || at.y*4>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,line,numbers,at.y,at.x,false,sums);
    for (uint s=0;s<2;s++) {
        const ushort4 dots=tenLight(sign(sums[s])*sqrt(abs(sums[s])));
        for (uint k=0;k<4;k++) out.write(ushort4(dots[k]),uint2(at.x*2+s,at.y*4+k));
    }
}

struct TintRows { uint rows; };
static void filmBounds(texture2d<ushort,access::read> film,int2 place,int2 dots,thread float2 &low,thread float2 &high) {
    float2 lo=INFINITY, hi=-INFINITY;
    for (int y=-1;y<=1;y++) for (int x=-1;x<=1;x++) {
        const float2 near=float2(film.read(uint2(clamp(place+int2(x,y),int2(0),dots-1))).rg);
        lo=min(lo,near); hi=max(hi,near);
    }
    low=(lo/64-512)/896; high=(hi/64-512)/896;
}
// Blue and red of the network in one, and near the film's own: joinTint in metal-support.metal.
// In 4:2:0 every two by two dots share the film's colour dot, so its nine neighbours are read once.
kernel void nearTheFilm(texture2d<float,access::read> made [[texture(0)]], texture2d<float,access::write> out [[texture(16)]], texture2d<ushort,access::read> film [[texture(2)]],
                        constant TintRows &info [[buffer(2)]], uint2 at [[thread_position_in_grid]]) {
    const uint2 size=uint2(out.get_width(),out.get_height()), dots=uint2(film.get_width(),film.get_height()), base=at*2;
    if (base.x>=size.x || base.y>=size.y) return;
    const bool shared=dots.x*2==size.x && dots.y*2==size.y;
    float2 low=0, high=0;
    if (shared) filmBounds(film,int2(at),int2(dots),low,high);
    for (uint j=0;j<2;j++) for (uint i=0;i<2;i++) {
        const uint2 p=base+uint2(i,j);
        if (p.x>=size.x || p.y>=size.y) continue;
        if (!shared) filmBounds(film,int2(p*dots/size),int2(dots),low,high);
        const float2 room=.5*(high-low)+1/224.f, own=float2(made.read(p).r,made.read(p+uint2(0,info.rows)).r);
        out.write(float4(clamp(own,low-room,high+room),0,0),p);
    }
}
STRIP(acrossBoth,float,float) {
    if (at.x*4>=out.get_width() || at.y*2>=out.get_height()) return;
    float4 sums[4];
    strip<2>(film,line,numbers,at.x,at.y,true,sums);
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) out.write(float4(sums[s][k],sums[2+s][k],0,0),uint2(at.x*4+k,at.y*2+s));
}
// Fallback when the film's own colour isn't there: blue above red in one texture.
kernel void acrossColour(texture2d<float,access::read> film [[texture(0)]], texture2d<float,access::write> out [[texture(16)]],
                         constant short4 *numbers [[buffer(1)]], constant Strip &line [[buffer(2)]], constant TintRows &info [[buffer(3)]],
                         uint2 at [[thread_position_in_grid]]) {
    if (at.x*4>=out.get_width() || at.y>=out.get_height()) return;
    constant short4 *own=numbers+at.x*uint(line.span+3);
    const int first=own[0].x, last=int(film.get_width())-1;
    const short4 left=own[1], right=own[2];
    float4 sumB=0, sumR=0, loB=Far, hiB=-Far, loR=Far, hiR=-Far;
    for (int i=0;i<line.span;i++) {
        const uint x=uint(clamp(first+i,0,last));
        const float b=film.read(uint2(x,at.y)).r, r=film.read(uint2(x,at.y+info.rows)).r;
        const float4 w=float4(own[3+i]);
        sumB+=b*w; sumR+=r*w;
        if (i>=line.from && i<=line.to) {
            const bool4 inside=short(i)>=left && short(i)<=right;
            loB=min(loB,select(float4(Far),float4(b),inside)); hiB=max(hiB,select(float4(-Far),float4(b),inside));
            loR=min(loR,select(float4(Far),float4(r),inside)); hiR=max(hiR,select(float4(-Far),float4(r),inside));
        }
    }
    const float4 sb=sumB*(1/16384.f), sr=sumR*(1/16384.f);
    const float4 cb=mix(sb,clamp(sb,loB,hiB),line.held), cr=mix(sr,clamp(sr,loR,hiR),line.held);
    for (uint k=0;k<4;k++) if (at.x*4+k<out.get_width()) out.write(float4(cb[k],cr[k],0,0),uint2(at.x*4+k,at.y));
}
#define DOWNCOLOUR(name,bits) \
STRIP(name,float,ushort) { \
    if (at.x*2>=out.get_width() || at.y*4>=out.get_height()) return; \
    float4 sums[4]; \
    strip<2>(film,line,numbers,at.y,at.x,false,sums); \
    for (uint s=0;s<2;s++) { \
        const ushort4 blue=bits(sums[s]), red=bits(sums[2+s]); \
        for (uint k=0;k<4;k++) out.write(ushort4(blue[k],red[k],0,0),uint2(at.x*2+s,at.y*4+k)); \
    } \
}
DOWNCOLOUR(downColour,tenColour)
DOWNCOLOUR(downColourFiner,finerColour)
)metal";

@implementation PPLarger {
    id<MTLDevice> _device;
    id<MTLComputePipelineState> _sizing[2][2];      // of light and colour, across and down
    id<MTLComputePipelineState> _lit[2];            // light across and down in squared values (when shrinking 2x -> screen)
    id<MTLComputePipelineState> _same;              // exact 1:1 light conversion
    PPFrameTextures *_textures;
    CVPixelBufferPoolRef _pool;
    NSArray *_made;                                 // what the tables below were made for
    id<MTLBuffer> _lines[2][2];
    sizing::Strip _strips[2][2];
    BOOL _sameLight, _litLight;
    id<MTLTexture> _lightBetween, _colourBetween, _nearBetween;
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
    id<MTLLibrary> library=[device newLibraryWithSource:[@(sizing::StripKernels) stringByAppendingString:@(Kernels)] options:nil error:&error];
    auto make=[&](NSString *name) -> id<MTLComputePipelineState> {
        id<MTLFunction> function=[library newFunctionWithName:name];
        return function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
    };
    NSString *names[2][2]={{@"acrossLight",@"downLight"},{@"acrossColour",@"downColour"}}, *lits[]={@"acrossLightLit",@"downLightLit"};
    BOOL all=_textures!=nil;
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        _sizing[part][way]=make(names[part][way]);
        all=all && _sizing[part][way];
    }
    for (int way=0;way<2;way++) { _lit[way]=make(lits[way]); all=all && _lit[way]; }
    _same=make(@"sameLight");
    all=all && _same;
    _finer=make(@"downColourFiner");
    _near=make(@"nearTheFilm");
    _both=make(@"acrossBoth");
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
    // The network was taught with colour on the left dot and between two rows, as ordinary films have it. Where a film has it on the upper row or in
    // the middle, what comes out lies a quarter of a dot aside.
    NSString *place=CFBridgingRelease(CVBufferCopyAttachment(film,kCVImageBufferChromaLocationTopFieldKey,NULL));
    const double aside[]={[place isEqual:(__bridge id)kCVImageBufferChromaLocation_Center] ? -.25 : 0,PPColourIsAbove(film) ? .25 : 0};
    NSArray *now=@[@(w),@(h),@(wide),@(high),@(step),@(_down),@(times),@(aside[0]),@(aside[1])];
    if ([_made isEqual:now]) return YES;
    _made=nil;
    if (_pool) { CFRelease(_pool); _pool=NULL; }
    NSDictionary *all=@{(__bridge id)kCVPixelBufferWidthKey:@(wide),(__bridge id)kCVPixelBufferHeightKey:@(high),
        (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange),
        (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES};
    if (CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)all,&_pool)) return NO;
    const double stepDown=_down>0 ? _down : step;
    _sameLight=larger.width==wide && larger.height==high && std::fabs(step*times-1)<1e-6 && std::fabs(stepDown*times-1)<1e-6;
    _litLight=!_sameLight && step*times>1 && stepDown*times>1;
    const size_t from[2][2]={{larger.width,larger.height},{w,h}}, to[]={wide,high};
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        if (!part && _sameLight) { _lines[0][way]=nil; _strips[0][way]={}; continue; }
        const double each=(way ? stepDown : step)*(part ? 1 : times), off=part ? aside[way] : 0;
        const double first=from[part][way]/2.-.5-(to[way]/2.-.5)*each+off;
        const bool isSame=from[part][way]==to[way] && std::fabs(each-1)<1e-9 && std::fabs(off)<1e-9;
        const sizing::Line line=isSame ? sizing::same((int)from[part][way])
            : each>1 ? sizing::smaller((int)from[part][way],(int)to[way],each,first,!part && _litLight ? sizing::LightReach : 3,true)
                     : sizing::larger((int)from[part][way],(int)to[way],each,first);
        sizing::Strip &strip=_strips[part][way];
        strip={};
        strip.held=each<=1 && !isSame ? sizing::LargerHeld : sizing::Held;
        strip.under=!part && _litLight ? 1 : 0;
        const auto numbers=sizing::strips(line.numbers.data(),line.taps,(int)to[way],strip);
        _lines[part][way]=[_device newBufferWithBytes:numbers.data() length:numbers.size()*sizeof(int16_t) options:MTLResourceStorageModeShared];
        if (!_lines[part][way]) return NO;
    }
    _lightBetween=_sameLight ? nil : [self between:MTLPixelFormatR16Float width:wide height:larger.height];
    _colourBetween=[self between:MTLPixelFormatRG16Float width:wide height:h];
    if ((!_sameLight && !_lightBetween) || !_colourBetween) return NO;
    _nearBetween=_near && _both ? [self between:MTLPixelFormatRG16Float width:w height:h] : nil;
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
    const uint32_t start[]={0,0}, rows=(uint32_t)larger.tintRows;
    [encoder setBytes:start length:sizeof(start) atIndex:4];
    const BOOL near=own[1] && _nearBetween;
    if (near) {
        [encoder setComputePipelineState:_near];
        [encoder setTexture:larger.tint atIndex:0];
        [encoder setTexture:_nearBetween atIndex:16];
        [encoder setTexture:own[1] atIndex:2];
        [encoder setBytes:&rows length:sizeof(rows) atIndex:2];
        const NSUInteger wide=(_nearBetween.width+1)/2, high=(_nearBetween.height+1)/2;
        [encoder dispatchThreadgroups:MTLSizeMake((wide+15)/16,(high+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
        films[1]=_nearBetween;
    }
    id<MTLTexture> mid[]={_lightBetween,_colourBetween};
    for (int part=0;part<2;part++) {
        if (!part && _sameLight) {
            id<MTLTexture> into=cleaned ?: outs[0];
            [encoder setComputePipelineState:_same];
            [encoder setTexture:films[0] atIndex:0];
            [encoder setTexture:into atIndex:16];
            const NSUInteger wide=(into.width+1)/2, high=(into.height+1)/2;
            [encoder dispatchThreadgroups:MTLSizeMake((wide+15)/16,(high+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
            continue;
        }
        for (int way=0;way<2;way++) {
            const BOOL finer=before && part && way, fallback=part && !way && !near;
            id<MTLTexture> into=finer ? before : cleaned && !part && way ? cleaned : way ? outs[part] : mid[part];
            id<MTLComputePipelineState> state=finer ? _finer : !part && _litLight ? _lit[way] : near && part && !way ? _both : _sizing[part][way];
            [encoder setComputePipelineState:state];
            [encoder setTexture:way ? mid[part] : films[part] atIndex:0];
            [encoder setTexture:into atIndex:16];
            [encoder setBuffer:_lines[part][way] offset:0 atIndex:1];
            [encoder setBytes:&_strips[part][way] length:sizeof(sizing::Strip) atIndex:2];
            if (fallback) [encoder setBytes:&rows length:sizeof(rows) atIndex:3];
            const NSUInteger wide=way ? (into.width+1)/2 : (into.width+3)/4, high=way ? (into.height+3)/4 : fallback ? into.height : (into.height+1)/2;
            [encoder dispatchThreadgroups:MTLSizeMake((wide+15)/16,(high+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
        }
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
