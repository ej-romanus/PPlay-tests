#import "PPKeeper.h"

// The same as Fit in the kernels.
struct Weights { float bell[8], wide[8], gain, least, noise, narrow, most, soft, deep, none; };

static const char *Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
struct Fit { float bell[8]; float wide[8]; float gain, least, noise, narrow, most, soft, deep, none; };
constexpr sampler between(coord::normalized,address::clamp_to_edge,filter::linear);

// Which way the picture goes at each dot of the film, looked at over 5x5 of them: how much it changes across, both at once, and up and down.
kernel void lineWays(texture2d<float,access::sample> large [[texture(0)]], texture2d<float,access::write> out [[texture(1)]], uint2 gid [[thread_position_in_grid]]) {
    const float2 size=float2(out.get_width(),out.get_height());
    if (any(float2(gid)>=size)) return;
    float m[5][5];
    for (int j=0;j<5;j++) for (int i=0;i<5;i++) m[j][i]=large.sample(between,clamp(float2(gid)+float2(i-2,j-2)+.5,float2(.5),size-.5)/size).r;
    const float bell[2]={.58098,.20951};         // .7 dots wide
    float3 sum=float3(0);
    for (int j=1;j<4;j++) for (int i=1;i<4;i++) {
        const float x=m[j-1][i+1]+2*m[j][i+1]+m[j+1][i+1]-m[j-1][i-1]-2*m[j][i-1]-m[j+1][i-1];
        const float y=m[j+1][i-1]+2*m[j+1][i]+m[j+1][i+1]-m[j-1][i-1]-2*m[j-1][i]-m[j-1][i+1];
        sum+=bell[abs(i-2)]*bell[abs(j-2)]*float3(x*x,x*y,y*y);
    }
    out.write(float4(sum,0),gid);
}
// The direction across a line there, and how sure that is a line or an edge (0 to 1) and not the film's grain.
static float3 across(float3 way,float noise) {
    const float apart=way.x-way.z, strong=sqrt(apart*apart+4*way.y*way.y), rest=8*(.004+2*noise);
    if (strong<=0) return float3(1,0,0);
    const float turn=apart/strong, x=sqrt(max(0.f,.5f+.5f*turn)), y=sqrt(max(0.f,.5f-.5f*turn));
    return float3(x,way.y<0 ? -y : y,saturate(1.5f*strong/(way.x+way.z+rest*rest)-.25f));
}
// Along a line it is made even: what is left of steps and wobbles goes.
kernel void lineEven(texture2d<float,access::sample> large [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                     texture2d<float,access::sample> ways [[texture(2)]], constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    const float2 size=float2(out.get_width(),out.get_height());
    if (any(float2(gid)>=size)) return;
    const float2 at=(float2(gid)+.5)/size;
    const float3 line=across(ways.sample(between,at).rgb,fit.noise);
    float own=large.sample(between,at).r;
    if (line.z>0) {
        const float2 on=float2(-line.y,line.x)/size;
        const float near=large.sample(between,at+on).r+large.sample(between,at-on).r, next=large.sample(between,at+2*on).r+large.sample(between,at-2*on).r;
        own+=line.z*(.2f*near+.1f*next-.6f*own);
    }
    out.write(float4(own),gid);
}
// Across it the way from the one side to the other is made as short as an evenly drawn edge has it, around the same middle. An edge that is soft on purpose is
// much wider and stays as it is, and so does what is no stronger than the grain.
kernel void lineNarrow(texture2d<float,access::sample> even [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                       texture2d<float,access::sample> ways [[texture(2)]], constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    const float2 size=float2(out.get_width(),out.get_height());
    if (any(float2(gid)>=size)) return;
    const float2 at=(float2(gid)+.5)/size;
    const float3 line=across(ways.sample(between,at).rgb,fit.noise);
    float own=even.sample(between,at).r;
    if (line.z>0) {
        float v[9];
        for (int i=0;i<9;i++) v[i]=i==4 ? own : even.sample(between,at+(.5f*i-2)*line.xy/size).r;
        float low=own, high=own, steep=0;
        // Uphill is where the next half dot is brighter.
        const bool up=v[5]>=v[3];
        for (int i=1;i<=4;i++) { high=max(high,up ? v[4+i] : v[4-i]); low=min(low,up ? v[4-i] : v[4+i]); }
        for (int i=2;i<=6;i++) steep=max(steep,up ? v[i+1]-v[i-1] : v[i-1]-v[i+1]);
        const float far=high-low, wide=far/max(steep,1e-4f);
        const float much=line.z*saturate(far/(3*(.002f+fit.noise))-1)*saturate(fit.soft-wide);
        if (much>0) own+=much*(low+far*saturate(.5f+clamp(wide/fit.narrow,1.f,fit.most)*((own-low)/far-.5f))-own);
    }
    out.write(float4(own),gid);
}

// Four dots of ours are one of the film's: between them lies their mean. As soft as the film to the left and right, the brightest and darkest close by, and as
// soft as the film may be in places.
kernel void keptAcross(texture2d<float,access::sample> large [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                       constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    const float2 size=float2(out.get_width(),out.get_height());
    if (any(float2(gid)>=size)) return;
    const float2 at=(float2(gid)+.5)/size;
    const float first=.5/size.x, last=1-first;      // beyond its edge the picture goes on as it ends
    const float own=large.sample(between,at).r;
    float sum=fit.bell[0]*own, soft=fit.wide[0]*own, low=own, high=own;
    for (int i=1;i<=6;i++) {
        const float a=large.sample(between,float2(max(first,at.x-i/size.x),at.y)).r, b=large.sample(between,float2(min(last,at.x+i/size.x),at.y)).r;
        sum+=fit.bell[i]*(a+b); soft+=fit.wide[i]*(a+b);
        if (i<=2) { low=min(low,min(a,b)); high=max(high,max(a,b)); }
    }
    out.write(float4(sum,low,high,soft),gid);
}
// The same up and down, and then what the film has more than that. Where it is darker, only what it would be as well if it were softer there: lines are dark,
// and the rest is their haze. A line that came out too dark gets paler as before.
kernel void keptDown(texture2d<float,access::read> across [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                     texture2d<float,access::read> film [[texture(2)]], constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    const int last=int(out.get_height())-1;
    float4 own=across.read(gid);
    float sum=fit.bell[0]*own.r, soft=fit.wide[0]*own.a;
    for (int i=1;i<=6;i++) {
        const float4 a=across.read(uint2(gid.x,max(0,int(gid.y)-i))), b=across.read(uint2(gid.x,min(last,int(gid.y)+i)));
        sum+=fit.bell[i]*(a.r+b.r); soft+=fit.wide[i]*(a.a+b.a);
        if (i<=2) own.gb=float2(min(own.g,min(a.g,b.g)),max(own.b,max(a.b,b.b)));
    }
    const float shown=film.read(gid).r;
    out.write(float4(max(0.f,shown-sum)+min(0.f,max(shown-sum,shown-soft)),own.gb,0),gid);
}
// A little softer, and without what is only noise. And how bright it would be without lines: among the brightest close by the darkest, which is what lies
// beside a line on both sides, while the step from a dark place to a bright one stays where it is.
kernel void keptMissing(texture2d<float,access::read> more [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                        constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    const float bell[3]={.53242,.21889,.01522};         // .75 dots wide
    const int2 last=int2(out.get_width(),out.get_height())-1;
    float sum=0, bare=1e9f;
    for (int j=-2;j<=2;j++) for (int i=-2;i<=2;i++) {
        const float4 one=more.read(uint2(clamp(int2(gid)+int2(i,j),int2(0),last)));
        sum+=bell[abs(i)]*bell[abs(j)]*one.r;
        bare=min(bare,one.b);
    }
    const float whole=bell[0]+2*bell[1]+2*bell[2];
    sum/=whole*whole;
    out.write(float4(fit.gain*sign(sum)*max(0.f,abs(sum)-fit.least),more.read(gid).gb,bare),gid);
}
kernel void keptBack(texture2d<float,access::sample> missing [[texture(0)]], texture2d<float,access::write> large [[texture(1)]],
                     texture2d<float,access::read> narrow [[texture(2)]], constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    const float2 size=float2(large.get_width(),large.get_height());
    if (any(float2(gid)>=size)) return;
    const float own=narrow.read(gid).r;
    const float4 more=missing.sample(between,(float2(gid)+.5)/size);
    const float kept=clamp(own+more.r,min(own,more.g-.002f),max(own,more.b+.002f));
    // Lines as deep as the viewer wants them.
    large.write(float4(kept-fit.deep*max(0.f,more.a-kept-.01f)),gid);
}
)metal";

// Of the one device that there is. Read and written under the class.
static NSArray<id<MTLComputePipelineState>> *made;

@implementation PPKeeper {
    id<MTLDevice> _device;
    NSArray<id<MTLComputePipelineState>> *_states;
    id<MTLTexture> _one, _two, _even, _narrow;
}
+ (NSArray<id<MTLComputePipelineState>> *)statesOn:(id<MTLDevice>)device {
    @synchronized(self) { if (made.firstObject.device==device) return made; }
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:@(Kernels) options:nil error:&error];
    NSMutableArray<id<MTLComputePipelineState>> *states=[NSMutableArray array];
    for (NSString *name in @[@"lineWays",@"lineEven",@"lineNarrow",@"keptAcross",@"keptDown",@"keptMissing",@"keptBack"]) {
        id<MTLFunction> function=[library newFunctionWithName:name];
        id<MTLComputePipelineState> state=function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
        if (!state) {
#ifdef DEBUG
            NSLog(@"True to the film: %@",error);
#endif
            return nil;
        }
        [states addObject:state];
    }
    @synchronized(self) { made=states; }
    return states;
}
+ (void)prepare:(id<MTLDevice>)device {
    if (!device) return;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{ (void)[PPKeeper statesOn:device]; });
}
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    _device=device;
    _states=[PPKeeper statesOn:device];
    return _states ? self : nil;
}
- (id<MTLTexture>)like:(id<MTLTexture>)other of:(MTLPixelFormat)format {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:other.width height:other.height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    what.storageMode=MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:what];
}
- (BOOL)keep:(id<MTLTexture>)large to:(id<MTLTexture>)film as:(const kept::Fit &)fit lines:(const kept::Lines &)lines on:(id<MTLCommandBuffer>)command {
    if (!large || !film || !fit.any() || large.width!=film.width*2 || large.height!=film.height*2) return NO;
    if (_one.width!=film.width || _one.height!=film.height) {
        _one=[self like:film of:MTLPixelFormatRGBA16Float]; _two=[self like:film of:MTLPixelFormatRGBA16Float];
        _even=[self like:large of:MTLPixelFormatR16Float]; _narrow=[self like:large of:MTLPixelFormatR16Float];
    }
    if (!_one || !_two || !_even || !_narrow) { _one=_two=_even=_narrow=nil; return NO; }
    Weights by={};
    kept::bell(fit.blur,kept::Reach,by.bell); kept::bell(kept::widest(fit),kept::Reach,by.wide);
    by.gain=1.5f; by.least=.8f*(.002f+fit.noise); by.noise=fit.noise;
    by.narrow=lines.narrow; by.most=lines.most; by.soft=lines.soft; by.deep=lines.deep;
    id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
    if (!encoder) return NO;
    [encoder setBytes:&by length:sizeof(by) atIndex:0];
    // First the lines, then what is missing. Each reads the first of its textures and writes the second. None writes what it reads: not every device can, the
    // simulated iPad that the tests run in among them.
    id<MTLTexture> steps[7][3]={{large,_one},{large,_even,_one},{_even,_narrow,_one},{_narrow,_one},{_one,_two,film},{_two,_one},{_one,large,_narrow}};
    for (int i=0;i<7;i++) {
        [encoder setComputePipelineState:_states[i]];
        for (NSUInteger k=0;k<3;k++) if (steps[i][k]) [encoder setTexture:steps[i][k] atIndex:k];
        [encoder dispatchThreadgroups:MTLSizeMake((steps[i][1].width+7)/8,(steps[i][1].height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    }
    [encoder endEncoding];
    return YES;
}
@end
