#import "PPCleaner.h"
#include <algorithm>
#include <cmath>

// The same as Beside in the kernels.
struct Beside { float dot[2], last[2], range[2], place[2], given[2], near[2]; float grain, alike, much, none; };

static const char *const Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
// `dot` is one dot of light in its texture, `last` the middle of the last one that is the film's, and `given` what makes light from 0 to 1 of it. `grain` is
// what light does without an edge. `alike` and `near` say how soon others count less, the further their light or their colour is away, and `much` how much
// is done at all.
struct Beside { float2 dot, last, range, place, given, near; float grain, alike, much, none; };
constexpr sampler between(coord::normalized,address::clamp_to_edge,filter::linear);
static float at(texture2d<float,access::sample> light,constant Beside &by,float2 place) { return light.sample(between,min(place,by.last)*by.dot).r*by.given.x+by.given.y; }

// For every dot of colour: its blue and red, the light that went into it, and how far it can be trusted, which is little beside a strong edge.
kernel void colourBeside(texture2d<float,access::read> colour [[texture(0)]], texture2d<float,access::write> out [[texture(1)]], texture2d<float,access::sample> light [[texture(2)]],
                         constant Beside &by [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    // Every look is the mean of two by two dots of light: six across and seven down, two apart.
    const float2 middle=4*(float2(gid)+by.place)+1;
    float mean=0, square=0, whole=0;
    for (int j=-3;j<=3;j++) for (int i=-3;i<3;i++) {
        const float2 off=float2(2*i+1,2*j);
        const float v=at(light,by,middle+off), share=exp(-dot(off,off)/24.5f);      // 3.5 dots wide
        mean+=share*v; square+=share*v*v; whole+=share;
    }
    mean/=whole;
    // Light as the film stores colour: three of its dots across and two down.
    float stored=0;
    for (int i=-1;i<=1;i++) stored+=(i ? .125f : .25f)*(at(light,by,middle+float2(2*i,-1))+at(light,by,middle+float2(2*i,1)));
    const float edge=max(0.f,sqrt(max(0.f,square/whole-mean*mean))-by.grain)/.045f;
    out.write(float4(colour.read(gid).rg*by.range.x+by.range.y,stored,exp(-edge*edge)),gid);
}
kernel void colourCleaned(texture2d<float,access::read> beside [[texture(0)]], texture2d<float,access::write> out [[texture(1)]], texture2d<float,access::sample> light [[texture(2)]],
                          texture2d<float,access::read> colour [[texture(3)]], texture2d<float,access::sample> changes [[texture(4)]], constant Beside &by [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    const int2 here=int2(gid), last=int2(out.get_width(),out.get_height())-1;
    const float4 own=beside.read(gid);
    // The stripes reach further than the edge does.
    const float bell[3]={.375,.25,.0625};
    float doubt=0;
    for (int j=-2;j<=2;j++) for (int i=-2;i<=2;i++) doubt+=bell[abs(i)]*bell[abs(j)]*(1-beside.read(uint2(clamp(here+int2(i,j),int2(0),last))).w);
    const float much=by.much*max(1-own.w,saturate(2.5f*doubt));
    const float4 film=colour.read(gid);
    if (much<.004f) { out.write(film,gid); return; }
    // A dot of colour was made from three by two of light's. Each of these looks for its own, as both sides of an edge can lie in one dot of colour.
    const float2 middle=4*(float2(gid)+by.place)+1;
    float3 above, below;
    for (int i=0;i<3;i++) {
        above[i]=at(light,by,middle+float2(2*i-2,-1));
        below[i]=at(light,by,middle+float2(2*i-2,1));
    }
    // What goes along with light is left out of what others differ by: a red line on skin has the colour it should have, and is no haze.
    const float2 along=changes.sample(between,(float2(gid)*.5f+.25f)/float2(changes.get_width(),changes.get_height())).rg*(876/896.f);
    float3 blueA=0, redA=0, allA=.5f, blueB=0, redB=0, allB=.5f;
    float far=0;
    float2 next[16];
    for (int j=-3;j<=3;j++) for (int i=-3;i<=3;i++) {
        const float4 other=beside.read(uint2(clamp(here+2*int2(i,j),int2(0),last)));
        const float2 off=other.xy-own.xy-along*(other.z-own.z);
        far=max(far,dot(off,off));
        if (max(abs(i),abs(j))==1) next[i<0 ? j+1 : i>0 ? j+4 : j<0 ? 6 : 7]=off;
        const float counts=max(other.w,.02f)*exp(-by.near.x*float(i*i+j*j)-by.near.y*dot(off,off));
        const float3 a=above-other.z, b=below-other.z, wa=counts*exp(-by.alike*a*a), wb=counts*exp(-by.alike*b*b);
        allA+=wa; blueA+=wa*off.x; redA+=wa*off.y; allB+=wb; blueB+=wb*off.x; redB+=wb*off.y;
    }
    const float3 share=float3(.125,.25,.125);
    float2 clean=float2(dot(share,blueA/allA)+dot(share,blueB/allB),dot(share,redA/allA)+dot(share,redB/allB));
    // Haze lies between two colours. A dot whose colour is further from what it would get than any close by is a thin thing of a colour of its own, a golden
    // cord on a blue coat, and keeps it, if the two differ by more than a film's ringing. That is some 4 to 8 of 255, also where all around is grey and it is
    // the only colour.
    const float size=sqrt(dot(clean,clean));
    if (size>0) {
        for (int k=0;k<8;k++) {
            const int2 by1=k<3 ? int2(-1,k-1) : k<6 ? int2(1,k-4) : int2(0,k<7 ? -1 : 1);
            const float4 other=beside.read(uint2(clamp(here+by1,int2(0),last)));
            next[8+k]=other.xy-own.xy-along*(other.z-own.z);
        }
        float more=0;
        for (int k=0;k<16;k++) more=max(more,-dot(next[k],clean)/size);
        const float thin=saturate(5*size/max(sqrt(far),1e-5f)-1)*saturate((size-.025f)*100);
        clean*=1-thin*(1-saturate(2*more/size));
    }
    out.write(float4(saturate(film.rg+much*clean/by.range.x),0,0),gid);
}
)metal";

// Of the one device that there is. Read and written under the class.
static NSArray<id<MTLComputePipelineState>> *made;

@implementation PPCleaner {
    id<MTLDevice> _device;
    NSArray<id<MTLComputePipelineState>> *_states;
    id<MTLTexture> _beside, _out;
}
+ (NSArray<id<MTLComputePipelineState>> *)statesOn:(id<MTLDevice>)device {
    @synchronized(self) {
        if (made.firstObject.device==device) return made;
        NSError *error=nil;
        id<MTLLibrary> library=[device newLibraryWithSource:@(Kernels) options:nil error:&error];
        NSMutableArray<id<MTLComputePipelineState>> *states=[NSMutableArray array];
        for (NSString *name in @[@"colourBeside",@"colourCleaned"]) {
            id<MTLFunction> function=[library newFunctionWithName:name];
            id<MTLComputePipelineState> state=function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
            if (!state || state.maxTotalThreadsPerThreadgroup<64) {
#ifdef DEBUG
                NSLog(@"Colour beside lines: %@",error);
#endif
                return nil;
            }
            [states addObject:state];
        }
        return made=states;
    }
}
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    _device=device;
    _states=[PPCleaner statesOn:device];
    return _states ? self : nil;
}
- (id<MTLTexture>)like:(id<MTLTexture>)other of:(MTLPixelFormat)format {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:other.width height:other.height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    what.storageMode=MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:what];
}
- (id<MTLTexture>)placeFor:(id<MTLTexture>)colour {
    if (_out.width!=colour.width || _out.height!=colour.height) { _beside=[self like:colour of:MTLPixelFormatRGBA16Float]; _out=[self like:colour of:MTLPixelFormatRG16Unorm]; }
    if (!_beside) _out=nil;
    return _out;
}
- (void)clean:(id<MTLTexture>)colour into:(id<MTLTexture>)out light:(id<MTLTexture>)light given:(const float *)given changes:(id<MTLTexture>)changes size:(MTLSize)size
        range:(const float *)range place:(const float *)place noise:(float)noise on:(id<MTLComputeCommandEncoder>)encoder {
    // Ours has three fifths of the film's finest grain at most.
    const float grain=.6f*noise, alike=.015f+2*grain;
    // In very strong grain the haze can't be told from it.
    const float much=std::clamp((.018f-noise)/.008f,0.f,1.f);
    const Beside by={{1.f/light.width,1.f/light.height},{2.f*size.width-.5f,2.f*size.height-.5f},{range[0],range[1]},{place[0],place[1]},{given[0],given[1]},
        {64/(2*14.f*14.f),.5f/(.05f*.05f)},1.5f*grain,.5f/(alike*alike),much,0};
    [encoder setBytes:&by length:sizeof(by) atIndex:0];
    [encoder setTexture:light atIndex:2];
    [encoder setTexture:colour atIndex:3];
    [encoder setTexture:changes atIndex:4];
    id<MTLTexture> steps[2][2]={{colour,_beside},{_beside,out}};
    for (int i=0;i<2;i++) {
        [encoder setComputePipelineState:_states[i]];
        for (NSUInteger k=0;k<2;k++) [encoder setTexture:steps[i][k] atIndex:k];
        [encoder dispatchThreadgroups:MTLSizeMake((out.width+7)/8,(out.height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    }
}
@end
