#import "PPSmaller.h"
#import "PPFollower.h"
#import "PPTruer.h"
#import "PPFrameTextures.h"
#include "PPSizing.h"
#include "PPStrips.h"

static const char *Kernels=R"metal(
ACROSS(acrossNumbers,acrossColour,ushort)
// Ten bits, as the film has them.
ushort4 ten(float4 sum) { return ushort4(clamp(round(sum),0.f,1023.f))<<6; }
// Which light each of the film's 1024 numbers stands for.
struct Lit { constant float *lights; float4 operator()(float4 value) const { const uint4 at=uint4(value)>>6; return float4(lights[at.x],lights[at.y],lights[at.z],lights[at.w]); } };
struct Lit8 { constant float *lights; float4 operator()(float4 value) const { const uint4 at=min(uint4(value)<<2,1023u); return float4(lights[at.x],lights[at.y],lights[at.z],lights[at.w]); } };
kernel void acrossLight(texture2d<ushort> film [[texture(0)]], texture2d<float,access::write> out [[texture(16)]], constant short4 *numbers [[buffer(1)]],
                        constant Strip &line [[buffer(2)]], constant float *lights [[buffer(3)]], uint2 at [[thread_position_in_grid]]) {
    if (at.x*4>=out.get_width() || at.y*2>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,line,numbers,at.x,at.y,true,sums,Lit{lights});
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) out.write(float4(sums[s][k]),uint2(at.x*4+k,at.y*2+s));
}
kernel void acrossLight8(texture2d<ushort> film [[texture(0)]], texture2d<float,access::write> out [[texture(16)]], constant short4 *numbers [[buffer(1)]],
                         constant Strip &line [[buffer(2)]], constant float *lights [[buffer(3)]], uint2 at [[thread_position_in_grid]]) {
    if (at.x*4>=out.get_width() || at.y*2>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,line,numbers,at.x,at.y,true,sums,Lit8{lights});
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) out.write(float4(sums[s][k]),uint2(at.x*4+k,at.y*2+s));
}
// The way back (0 PQ, 1 HLG, 2 SDR gamma 2.2), and what a number is worth below black.
struct Back { int kind; float least; };
float4 stored(float4 light,constant Back &back) {
    float4 value;
    if (back.kind==2) {
        value=select(pow(max(light,0.f)*1e-3f,1/2.2f),float4(0.f),light<=0.f);
    } else if (back.kind==1) {
        const float4 scene=pow(max(light,0.f)/1000,1/1.2f);
        value=select(.17883277f*log(max(12*scene-.28466892f,1e-6f))+.55991073f,sqrt(3*scene),scene<=1/12.f);
    } else {
        const float4 part=pow(max(light,0.f)/10000,.1593017578125f);
        value=pow((.8359375f+18.8515625f*part)/(1+18.6875f*part),78.84375f);
    }
    return select(value*876,light/back.least,light<0)+64;
}
kernel void downLight(texture2d<float> film [[texture(0)]], texture2d<ushort,access::write> out [[texture(16)]], constant short4 *numbers [[buffer(1)]],
                      constant Strip &line [[buffer(2)]], constant Back &back [[buffer(3)]], uint2 at [[thread_position_in_grid]]) {
    if (at.x*2>=out.get_width() || at.y*4>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,line,numbers,at.y,at.x,false,sums);
    for (uint s=0;s<2;s++) {
        const ushort4 dots=ten(stored(sums[s],back));
        for (uint k=0;k<4;k++) out.write(ushort4(dots[k]),uint2(at.x*2+s,at.y*4+k));
    }
}
// Brightness kept in the film's own values, for films that get larger: adding PQ as light rings bright edges and blurs them.
STRIP(downNumbers,float,ushort) {
    if (at.x*2>=out.get_width() || at.y*4>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,line,numbers,at.y,at.x,false,sums);
    for (uint s=0;s<2;s++) {
        const ushort4 dots=ten(sums[s]);
        for (uint k=0;k<4;k++) out.write(ushort4(dots[k]),uint2(at.x*2+s,at.y*4+k));
    }
}
// Six bits more, for colour that follows light after this.
ushort4 finer(float4 sum) { return ushort4(clamp(round(sum*64),0.f,65535.f)); }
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
DOWNCOLOUR(downColour,ten)
DOWNCOLOUR(downColourFiner,finer)
)metal";

// Colour needs less than light, which has twice as many dots in a film. In full this keeps 92% of its fine detail and 84% of the finest.
static const double ColourReach=4;

// The light in nits (PQ/HLG) or normalized linear light (SDR gamma 2.2) that each of a film's numbers stands for, from 64 for black.
// Below black it goes on as a line, so that what a film has there comes back as it was.
enum Transfer : int32_t { TransferPQ=0, TransferHLG=1, TransferSDR=2 };
static std::vector<float> lightsOf(Transfer kind) {
    std::vector<float> lights(1024);
    for (int at=65;at<1024;at++) {
        const double value=(at-64)/876.;
        if (kind==TransferSDR) lights[at]=(float)(1000*std::pow(value,2.2));
        else if (kind==TransferHLG) lights[at]=(float)(1000*std::pow(value<=.5 ? value*value/3 : (std::exp((value-.55991073)/.17883277)+.28466892)/12,1.2));
        else {
            const double part=std::pow(value,1/78.84375);
            lights[at]=(float)(10000*std::pow(std::max(part-.8359375,0.)/(18.8515625-18.6875*part),1/.1593017578125));
        }
    }
    for (int at=0;at<64;at++) lights[at]=lights[65]*(at-64);
    return lights;
}
struct Back { int32_t kind; float least; };

@implementation PPSmaller {
    id<MTLDevice> _device;
    id<MTLComputePipelineState> _sizing[2][2], _acrossLight8;  // of light and colour, across and down
    id<MTLComputePipelineState> _numbers[2];                   // brightness in the film's own values, for enlarging
    PPFrameTextures *_textures;
    CVPixelBufferPoolRef _pool;
    NSArray *_made;                         // what the tables below were made for
    id<MTLBuffer> _lines[2][2];                     // the same
    id<MTLBuffer> _lights;
    Back _back;
    BOOL _eight, _lit;                              // whether input is 8-bit, and whether brightness goes through light (when shrinking)
    sizing::Strip _strips[2][2];
    NSArray<id<MTLTexture>> *_between;
    float _aside[2];                                // where the film's first dot of colour is, across and down, in dots of light
    PPFollower *_follower;                          // not there when its shaders don't build, and then colour is as the film has it
    PPTruer *_truer;                                // the same for light
    id<MTLComputePipelineState> _finer;             // colour down, for it
}
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    _device=device; _full=YES; _follows=YES;
    _textures=[[PPFrameTextures alloc] initWithDevice:device];
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:[@(sizing::StripKernels) stringByAppendingString:@(Kernels)] options:nil error:&error];
    NSString *names[2][2]={{@"acrossLight",@"downLight"},{@"acrossColour",@"downColour"}}, *direct[]={@"acrossNumbers",@"downNumbers"};
    BOOL all=_textures!=nil;
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        id<MTLFunction> function=[library newFunctionWithName:names[part][way]];
        _sizing[part][way]=function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
        all=all && _sizing[part][way];
    }
    for (int way=0;way<2;way++) {
        id<MTLFunction> function=[library newFunctionWithName:direct[way]];
        _numbers[way]=function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
        all=all && _numbers[way];
    }
    id<MTLFunction> light8=[library newFunctionWithName:@"acrossLight8"];
    _acrossLight8=light8 ? [device newComputePipelineStateWithFunction:light8 error:&error] : nil;
    all=all && _acrossLight8;
    id<MTLFunction> finer=[library newFunctionWithName:@"downColourFiner"];
    _finer=finer ? [device newComputePipelineStateWithFunction:finer error:&error] : nil;
    if (_finer) _follower=[[PPFollower alloc] initWithDevice:device];
    if (_follower) _truer=[[PPTruer alloc] initWithDevice:device met:NO];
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
    const BOOL top=PPColourIsAbove(film), centre=[place isEqual:(__bridge id)kCVImageBufferChromaLocation_Center];
    // Dolby Vision's own colours don't always say so, and are PQ as well. Ordinary films (BT.709/601/sRGB) use gamma 2.2.
    NSString *curve=CFBridgingRelease(CVBufferCopyAttachment(film,kCVImageBufferTransferFunctionKey,NULL));
    NSString *matrix=CFBridgingRelease(CVBufferCopyAttachment(film,kCVImageBufferYCbCrMatrixKey,NULL));
    NSData *rpu=CFBridgingRelease(CVBufferCopyAttachment(film,CFSTR("DolbyVisionRPUData"),NULL));
    const BOOL eight=CVPixelBufferGetPixelFormatType(film)==kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange;
    Transfer kind=TransferPQ;
    if ([curve isEqual:(__bridge id)kCVImageBufferTransferFunction_ITU_R_2100_HLG]) kind=TransferHLG;
    else if ([curve isEqual:(__bridge id)kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ] || rpu.length) kind=TransferPQ;
    else if (eight || curve || [matrix isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_ITU_R_709_2] || [matrix isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_ITU_R_601_4]) kind=TransferSDR;
    NSArray *now=@[@(w),@(h),@(wide),@(high),@(step),@(_down),@(top),@(centre),@(_full),@(kind),@(eight)];
    if ([_made isEqual:now]) return YES;
    _made=nil;
    _eight=eight;
    const size_t half=_full ? 1 : 2;
    if (_pool) { CFRelease(_pool); _pool=NULL; }
    NSDictionary *all=@{(__bridge id)kCVPixelBufferWidthKey:@(wide),(__bridge id)kCVPixelBufferHeightKey:@(high),
        (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(_full ? kCVPixelFormatType_444YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
        (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES};
    if (CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)all,&_pool)) return NO;
    const double from[]={(double)w,(double)h}, to[]={(double)wide,(double)high}, aside[]={centre ? .5 : 0,top ? 0 : .5};
    // Only films that get smaller go through light; enlarging in PQ linear light doubles ringing and loses up to 1 dB.
    _lit=step>1 || (_down>0 && _down>1);
    for (int way=0;way<2;way++) _aside[way]=(float)aside[way];
    for (int way=0;way<2;way++) {
        // Around the middle of both.
        const double each=way && _down>0 ? _down : step, first=from[way]/2-.5-(to[way]/2-.5)*each, own=aside[way];
        const double chromaStep=_full ? each/2 : each;
        const bool isSame=from[way]==to[way] && std::fabs(each-1)<1e-9, growsColour=!_lit && chromaStep<=1;
        const sizing::Line lines[]={isSame ? sizing::same((int)from[way])
                                           : _lit ? sizing::smaller((int)from[way],(int)to[way],each,first,sizing::LightReach,true)
                                                  : sizing::larger((int)from[way],(int)to[way],each,first),
            growsColour ? (_full ? sizing::larger((int)from[way]/2,(int)to[way],each/2,(first-own)/2)
                                 : sizing::larger((int)from[way]/2,(int)to[way]/2,each,(first+own*each-own)/2))
                        : (_full ? sizing::smaller((int)from[way]/2,(int)to[way],each/2,(first-own)/2,ColourReach)
                                 : sizing::smaller((int)from[way]/2,(int)to[way]/2,each,(first+own*each-own)/2,ColourReach))};
        for (int part=0;part<2;part++) {
            sizing::Strip &strip=_strips[part][way];
            strip={};
            const bool asLight=!part && _lit;
            strip.held=(!part && !_lit) || (part && growsColour) ? sizing::LargerHeld : sizing::Held;
            strip.under=asLight ? 1 : 0;
            // Colour and enlarged brightness go from sixteen (or eight) bits to what is between, and from there to ten. Shrunk light stays light on the way.
            if (!asLight) { strip.scale=way ? 2*65535/64.f : (eight ? 256 : 1)/65535.f; strip.offset=way ? -.5f*65535/64 : 0; }
            const auto numbers=sizing::strips(lines[part].numbers.data(),lines[part].taps,(int)to[way]/(part && !_full ? 2 : 1),strip);
            _lines[part][way]=[_device newBufferWithBytes:numbers.data() length:numbers.size()*sizeof(int16_t) options:MTLResourceStorageModeShared];
            if (!_lines[part][way]) return NO;
        }
    }
    if (_lit) {
        const auto lights=lightsOf(kind);
        _back={kind,lights[65]};
        _lights=[_device newBufferWithBytes:lights.data() length:lights.size()*sizeof(float) options:MTLResourceStorageModeShared];
    } else {
        _back={kind,0};
        _lights=nil;
    }
    id<MTLTexture> light=[self between:_lit ? MTLPixelFormatR16Float : MTLPixelFormatR16Unorm width:wide height:h], colour=[self between:MTLPixelFormatRG16Unorm width:wide/half height:h/2];
    if (!light || !colour || (_lit && !_lights)) return NO;
    _between=@[light,colour];
    _made=now;
    return YES;
}
- (BOOL)drawn { return _follower.drawn; }
- (void)setDrawn:(BOOL)drawn { _follower.drawn=drawn; }
- (double)sharper { return _follower ? _follower.sharper : 1; }
- (void)setSharper:(double)sharper { _follower.sharper=sharper; }
- (CVPixelBufferRef)encode:(id<MTLTexture>)light colour:(id<MTLTexture>)colour like:(CVPixelBufferRef)film to:(CGSize)dots step:(double)step
                        on:(id<MTLCommandBuffer>)command keep:(NSMutableArray *)held result:(CVReturn *)result {
    *result=kCVReturnInvalidArgument;
    CVPixelBufferRef out=[self make:light colour:colour like:film to:dots step:step on:command keep:held result:result];
    if (out || !_full || *result==kCVReturnWouldExceedAllocationThreshold) return out;
    _full=NO;
    return [self make:light colour:colour like:film to:dots step:step on:command keep:held result:result];
}
- (CVPixelBufferRef)make:(id<MTLTexture>)light colour:(id<MTLTexture>)colour like:(CVPixelBufferRef)film to:(CGSize)dots step:(double)step
                      on:(id<MTLCommandBuffer>)command keep:(NSMutableArray *)held result:(CVReturn *)result CF_RETURNS_RETAINED {
    *result=kCVReturnInvalidArgument;
    if (dots.width<16 || dots.height<16 || !(step>0) || light.width!=CVPixelBufferGetWidth(film) || light.height!=CVPixelBufferGetHeight(film) ||
        colour.width!=light.width/2 || colour.height!=light.height/2 || ![self prepare:film to:dots step:step]) return NULL;
    CVPixelBufferRef out=NULL;
    // For a large screen each takes 50 to 90 MB, and eight are enough while nothing is late.
    NSDictionary *limit=@{(__bridge id)kCVPixelBufferPoolAllocationThresholdKey:dots.width*dots.height>6e6 ? @8 : @12};
    if ((*result=CVPixelBufferPoolCreatePixelBufferWithAuxAttributes(NULL,_pool,(__bridge CFDictionaryRef)limit,&out))) return NULL;
    // All that the film says about its colours, its brightness and each scene. Only what it says about its size isn't true any more.
    CVBufferRemoveAllAttachments(out);
    CVBufferPropagateAttachments(film,out);
    CVBufferRemoveAttachment(out,kCVImageBufferCleanApertureKey);
    CVBufferRemoveAttachment(out,kCVImageBufferDisplayDimensionsKey);
    if (_full) {
        // Each dot has its own colour now.
        CVBufferRemoveAttachment(out,kCVImageBufferChromaLocationTopFieldKey);
        CVBufferRemoveAttachment(out,kCVImageBufferChromaLocationBottomFieldKey);
    } else if (PPColourIsAbove(film)) CVBufferSetAttachment(out,kCVImageBufferChromaLocationTopFieldKey,kCVImageBufferChromaLocation_TopLeft,kCVAttachmentMode_ShouldPropagate);
    id<MTLTexture> outs[]={[_textures textureOf:out plane:0 format:MTLPixelFormatR16Uint usage:MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite keep:held],
        [_textures textureOf:out plane:1 format:MTLPixelFormatRG16Uint usage:MTLTextureUsageShaderWrite keep:held]}, films[]={light,colour};
    id<MTLComputeCommandEncoder> encoder=outs[0] && outs[1] ? [command computeCommandEncoder] : nil;
    if (!encoder) { CVPixelBufferRelease(out); *result=kCVReturnError; return NULL; }
    id<MTLTexture> before=_follows && _full ? [_follower placeFor:outs[1].width height:outs[1].height film:colour] : nil;
    // Light loses what compression left behind once it has its size. Drawn films don't gain by it, and one with as many dots as the screen stays as it is.
    const BOOL cleans=before && !_follower.drawn && (outs[0].width!=light.width || outs[0].height!=light.height);
    id<MTLTexture> cleaned=cleans ? [_truer placeFor:outs[0].width height:outs[0].height] : nil;
    const uint32_t start[]={0,0};
    [encoder setBytes:start length:sizeof(start) atIndex:4];
    for (int part=0;part<2;part++) for (int way=0;way<2;way++) {
        const BOOL finer=before && part && way;
        id<MTLTexture> into=finer ? before : cleaned && !part && way ? cleaned : way ? outs[part] : _between[part];
        [encoder setComputePipelineState:finer ? _finer : !part && !_lit ? _numbers[way] : (!part && !way && _eight) ? _acrossLight8 : _sizing[part][way]];
        [encoder setTexture:way ? _between[part] : films[part] atIndex:0];
        [encoder setTexture:into atIndex:16];
        [encoder setBuffer:_lines[part][way] offset:0 atIndex:1];
        [encoder setBytes:&_strips[part][way] length:sizeof(sizing::Strip) atIndex:2];
        if (!part && _lit && way) [encoder setBytes:&_back length:sizeof(_back) atIndex:3];
        else if (!part && _lit) [encoder setBuffer:_lights offset:0 atIndex:3];
        // Each thread makes four dots in two lines.
        const NSUInteger wide=way ? (into.width+1)/2 : (into.width+3)/4, high=way ? (into.height+3)/4 : (into.height+1)/2;
        [encoder dispatchThreadgroups:MTLSizeMake((wide+15)/16,(high+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
    }
    const BOOL isSDR=_back.kind==TransferSDR;
    if (cleaned) {
        _truer.standard=isSDR;
        [_truer cleanInto:outs[0] strength:isSDR ? .6*PPTruerShare(_follower.sharper,3) : .7*PPTruerShare(_follower.sharper,2.3) mix:nil on:encoder];
    }
    if (before) {
        _follower.standard=isSDR;
        const float scale=_eight ? 4.f : 1/64.f;
        [_follower follow:outs[0] into:outs[1] film:{light,colour,{step,_down>0 ? _down : step},{_aside[0]/2,_aside[1]/2},{scale,scale},step<1 || (_down>0 && _down<1)} on:encoder];
    }
    [encoder endEncoding];
    return out;
}
@end
