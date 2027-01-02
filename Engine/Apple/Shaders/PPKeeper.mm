#import "PPKeeper.h"

// The same as Fit in the kernels.
struct Weights { float bell[8], wide[8], gain, least, noise, narrow, most, soft, deep, paint; };

static const char *Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
struct Fit { float bell[8]; float wide[8]; float gain, least, noise, narrow, most, soft, deep, paint; };
constexpr sampler between(coord::normalized,address::clamp_to_edge,filter::linear);

static float ramp(float v,float from,float to) { return saturate((v-from)/(to-from)); }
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
// The way on which a line goes on, calmer than its wobbles: looked at over seven times as many dots, at half the film's size. Written as the turn (twice the
// angle, which is the same seen from both ends) and how sure it is that one line goes there and not several.
static float3 calm(texture2d<float,access::sample> in,float2 at,float2 step) {
    const float2 size=float2(in.get_width(),in.get_height());
    float3 sum=.33335f*in.sample(between,at/size).rgb;
    sum+=.31868f*(in.sample(between,(at+1.26086f*step)/size).rgb+in.sample(between,(at-1.26086f*step)/size).rgb);
    return sum+.01464f*(in.sample(between,(at+3*step)/size).rgb+in.sample(between,(at-3*step)/size).rgb);
}
kernel void lineCalm(texture2d<float,access::sample> ways [[texture(0)]], texture2d<float,access::write> out [[texture(1)]], uint2 gid [[thread_position_in_grid]]) {
    const float2 size=float2(out.get_width(),out.get_height());
    if (any(float2(gid)>=size)) return;
    // Four dots of the film are one here.
    float3 sum=0;
    const float part[4]={.33335f,.23555f,.08313f,.01464f};
    for (int i=-3;i<=3;i++) sum+=part[abs(i)]*ways.sample(between,(float2(gid)+.5+float2(i,0))/size).rgb;
    out.write(float4(sum,0),gid);
}
kernel void lineTurn(texture2d<float,access::sample> ways [[texture(0)]], texture2d<float,access::write> out [[texture(1)]], constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    const float3 way=calm(ways,float2(gid)+.5,float2(0,1));
    const float apart=way.x-way.z, strong=sqrt(apart*apart+4*way.y*way.y), rest=8*(.004+2*fit.noise);
    out.write(strong>0 ? float4(apart/strong,2*way.y/strong,ramp(strong/(way.x+way.z+rest*rest),.55f,.85f),0) : float4(0),gid);
}
// Along a line it is made even: steps and wobbles go. The line is followed for 24 dots both ways, and it may bend. Where it ends, splits or changes, that stops.
kernel void lineEven(texture2d<float,access::sample> large [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                     texture2d<float,access::sample> turns [[texture(2)]], uint2 gid [[thread_position_in_grid]]) {
    const float2 size=float2(out.get_width(),out.get_height()), from=float2(gid)+.5;
    if (any(float2(gid)>=size)) return;
    const float own=large.sample(between,from/size).r;
    const float3 first=turns.sample(between,from/size).rgb;
    const float one=length(first.xy), sure=first.z*ramp(one,.5f,.9f);
    if (sure<=0) { out.write(float4(own),gid); return; }
    const float2 side=float2(sqrt(max(0.f,.5f+.5f*first.x/one)),(first.y<0 ? -1 : 1)*sqrt(max(0.f,.5f-.5f*first.x/one)));
    const float left=large.sample(between,(from-3*side)/size).r, right=large.sample(between,(from+3*side)/size).r,
        a=large.sample(between,(from-side)/size).r, b=large.sample(between,(from+side)/size).r;
    const float range=max(max(max(left,right),max(a,b)),own)-min(min(min(left,right),min(a,b)),own);
    if (range<.02f) { out.write(float4(own),gid); return; }         // nothing is drawn across here
    float sum=own, all=1;
    for (int way=-1;way<=1;way+=2) {
        float2 at=from, on=way*float2(-side.y,side.x);
        float still=sure;
        for (int i=1;i<=7 && still>.01f;i++) {
            at+=3.5f*on;
            const float3 turn=turns.sample(between,at/size).rgb;
            const float much=max(length(turn.xy),1e-6f);
            float2 next=float2(sqrt(max(0.f,.5f+.5f*turn.x/much)),(turn.y<0 ? -1 : 1)*sqrt(max(0.f,.5f-.5f*turn.x/much)));
            if (dot(float2(-next.y,next.x),on)*way<0) next=-next;        // not back the way it came
            const float2 ahead=way*float2(-next.y,next.x);
            const float middle=large.sample(between,at/size).r;
            const float other=max(max(abs(large.sample(between,(at-3*next)/size).r-left),abs(large.sample(between,(at+3*next)/size).r-right)),.7f*abs(middle-own))/(.35f*range);
            still*=turn.z*ramp(much,.5f,.9f)*ramp(dot(ahead,on),.9f,.97f)*exp(-other*other*other*other);
            const float weight=still*exp(-.5f*(i*3.5f/12)*(i*3.5f/12));
            sum+=weight*middle; all+=weight;
            on=ahead;
        }
    }
    out.write(float4(sum/all),gid);
}
// Across it the way from the one side to the other is made as short as an evenly drawn edge has it, around the same middle. An edge that is soft on purpose is
// much wider and stays as it is, and so does what is no stronger than the grain.
kernel void lineNarrow(texture2d<float,access::sample> even [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                       texture2d<float,access::sample> ways [[texture(2)]], texture2d<float,access::sample> large [[texture(3)]],
                       constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    const float2 size=float2(out.get_width(),out.get_height());
    if (any(float2(gid)>=size)) return;
    const float2 at=(float2(gid)+.5)/size;
    const float3 line=across(ways.sample(between,at).rgb,fit.noise);
    float own=even.sample(between,at).r;
    if (line.z>0) {
        float v[9];
        for (int i=0;i<9;i++) v[i]=i==4 ? own : even.sample(between,at+(.5f*i-2)*line.xy/size).r;
        float low=own, high=own, steep=0, dark=1e9f, light=-1e9f;
        // Uphill is where the next half dot is brighter. In the middle of a line that is neither way, and a hair's breadth would decide it: there both sides
        // count, each ever less the more surely it goes the other way.
        const float up=saturate(.5f+50*(v[5]-v[3])), down=1-up, one=min(1.f,2*up), other=min(1.f,2*down);
        for (int i=1;i<=4;i++) {
            high=max(high,own+max(one*(v[4+i]-own),other*(v[4-i]-own))); low=min(low,own+min(one*(v[4-i]-own),other*(v[4+i]-own)));
        }
        for (int i=2;i<=6;i++) steep=max(steep,max(one*(v[i+1]-v[i-1]),other*(v[i-1]-v[i+1])));
        const float far=high-low, wide=far/max(steep,1e-4f);
        // Made even along it, a line got a little paler: it stays nearly as dark, and a gap as light, as the network drew them.
        const float drawn=large.sample(between,at).r;
        dark=light=drawn;
        for (int i=1;i<=2;i++) {
            const float a=large.sample(between,at-i*line.xy/size).r-drawn, b=large.sample(between,at+i*line.xy/size).r-drawn;
            dark=min(dark,drawn+min(one*a,other*b)); light=max(light,drawn+max(one*b,other*a));
        }
        dark=mix(low,dark,.7f); light=mix(high,light,.7f);
        const float part=(own-low)/max(far,1e-4f);
        own+=line.z*(dark+(light-dark)*saturate(part)-own);
        const float much=line.z*saturate(far/(3*(.002f+fit.noise))-1)*saturate(fit.soft-wide);
        if (much>0) own+=much*(dark+(light-dark)*saturate(.5f+clamp(wide/fit.narrow,1.f,fit.most)*(part-.5f))-own);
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
    out.write(float4(max(0.f,shown-sum)+min(0.f,max(shown-sum,shown-soft)),own.gb,shown-sum),gid);
}
// What a film has painted (ground, leaves, clouds, paper) a network for lines cuts out into many small lines. There the film itself is closer to what was
// painted. A second small network, which sees the film and what was made of it, says two things for 4x4 of the film's dots at once (SMPVFrameStage.mm): how
// surely that place is painted, and how surely the film is better there. The next four also ask how well ours explains the film: made as small and as soft as
// the film, a drawn line gives the film's line again, but chips made of paint give something else. Over 8x8 dots, where paint may be: how far ours is from the
// film, how much fine detail ours has, and how much of it may be paint.
constexpr sampler nearby(coord::pixel,address::clamp_to_edge,filter::linear);
// The first or the second thing that the small network says. It is the same in each of 4x4 dots.
static float told(texture2d<float,access::read> paint,int2 at,int which) {
    const int high=paint.get_height()/2;
    return paint.read(uint2(clamp(at,int2(0),int2(paint.get_width(),high)/4-1)*4+int2(0,which*high))).r;
}
kernel void paintUnlike(texture2d<float,access::sample> missing [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                        texture2d<float,access::sample> film [[texture(2)]], texture2d<float,access::read> paint [[texture(3)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    float m[6][6];
    float apart=0, fine=0, much=0;
    for (int j=0;j<6;j++) for (int i=0;i<6;i++) {
        const float2 at=float2(gid)*8+float2(i,j)*2-1;       // between four dots lies their mean
        const float one=missing.sample(nearby,at).a;
        m[j][i]=film.sample(nearby,at).r-one;
        if (i>0 && i<5 && j>0 && j<5) apart+=one*one;
    }
    for (int j=1;j<5;j++) for (int i=1;i<5;i++) {
        const float one=m[j][i]-(m[j-1][i-1]+m[j-1][i]+m[j-1][i+1]+m[j][i-1]+m[j][i]+m[j][i+1]+m[j+1][i-1]+m[j+1][i]+m[j+1][i+1])/9;
        fine+=one*one;
    }
    for (int i=0;i<4;i++) much+=ramp(told(paint,int2(gid)*2+int2(i&1,i>>1),0),0.f,1.73f);
    much=much/4+.02f;
    out.write(float4(4096*much*apart/16,4096*much*fine/16,much,0),gid);
}
// Looked at far around, for a mark alone says little: a bell 30 of the film's dots wide, across and then down, two places at a look.
static float4 around(texture2d<float,access::sample> in,float2 at,float2 step) {
    const float part[6]={0.10692f,0.19593f,0.13817f,0.07368f,0.02971f,0.00906f}, away[6]={0.00000f,1.47336f,3.43810f,5.40345f,7.36974f,9.33725f};
    float4 sum=part[0]*in.sample(nearby,at);
    for (int i=1;i<6;i++) sum+=part[i]*(in.sample(nearby,at+away[i]*step)+in.sample(nearby,at-away[i]*step));
    return sum;
}
kernel void paintAcross(texture2d<float,access::sample> unlike [[texture(0)]], texture2d<float,access::write> out [[texture(1)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    out.write(around(unlike,float2(gid)+.5,float2(1,0)),gid);
}
kernel void paintDown(texture2d<float,access::sample> across [[texture(0)]], texture2d<float,access::write> out [[texture(1)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    const float4 all=around(across,float2(gid)+.5,float2(0,1));
    out.write(float4(log(all.x/(all.y+.004096f*all.z)+.001f)),gid);
}
// How much of the film itself is shown, for 4x4 of its dots at once. The weights come from what judges preferred at 594 places in 54
// titles, without knowing which picture was which.
kernel void paintMuch(texture2d<float,access::sample> far [[texture(0)]], texture2d<float,access::write> out [[texture(1)]],
                      texture2d<float,access::read> paint [[texture(2)]], constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    out.write(float4(fit.paint*ramp(told(paint,int2(gid),1)+.63f*far.sample(nearby,(float2(gid)+.5)/2).r+.52f,-.8f,.8f)),gid);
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
// Between its dots the film goes as a curve through the nearest four each way. A dot of ours lies a quarter of the way from one of the film's to the next.
static float enlarged(texture2d<float,access::sample> film,uint2 gid) {
    const float4 near={-.10546875,.87890625,.26171875,-.03515625}, x=gid.x&1 ? near : near.wzyx, y=gid.y&1 ? near : near.wzyx;
    const float2 from=float2((gid+1)/2)-1;          // where the first four of the sixteen meet
    const float4 a=film.gather(nearby,from), b=film.gather(nearby,from+float2(2,0)), c=film.gather(nearby,from+float2(0,2)), d=film.gather(nearby,from+float2(2,2));
    return y.x*dot(x,float4(a.wz,b.wz))+y.y*dot(x,float4(a.xy,b.xy))+y.z*dot(x,float4(c.wz,d.wz))+y.w*dot(x,float4(c.xy,d.xy));
}
kernel void keptBack(texture2d<float,access::sample> missing [[texture(0)]], texture2d<float,access::write> large [[texture(1)]],
                     texture2d<float,access::read> narrow [[texture(2)]], texture2d<float,access::sample> film [[texture(3)]],
                     texture2d<float,access::sample> paint [[texture(4)]],
                     constant Fit &fit [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    const float2 size=float2(large.get_width(),large.get_height());
    if (any(float2(gid)>=size)) return;
    const float own=narrow.read(gid).r;
    const float4 more=missing.sample(between,(float2(gid)+.5)/size);
    const float kept=clamp(own+more.r,min(own,more.g-.002f),max(own,more.b+.002f));
    // Lines as deep as the viewer wants them.
    float made=kept-fit.deep*max(0.f,more.a-kept-.01f);
    // And paint stays paint.
    if (fit.paint>0) {
        const float much=paint.sample(nearby,(float2(gid)+.5)/8).r;
        if (much>0) made=mix(made,enlarged(film,gid),much);
    }
    large.write(float4(made),gid);
}
)metal";

// Of the one device that there is. Read and written under the class.
static NSArray<id<MTLComputePipelineState>> *made;

@implementation PPKeeper {
    id<MTLDevice> _device;
    NSArray<id<MTLComputePipelineState>> *_states;
    id<MTLTexture> _one, _two, _even, _narrow, _calm, _turn, _unlike, _across, _far, _much;
}
+ (NSArray<id<MTLComputePipelineState>> *)statesOn:(id<MTLDevice>)device {
    @synchronized(self) { if (made.firstObject.device==device) return made; }
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:@(Kernels) options:nil error:&error];
    NSMutableArray<id<MTLComputePipelineState>> *states=[NSMutableArray array];
    for (NSString *name in @[@"lineWays",@"lineCalm",@"lineTurn",@"lineEven",@"lineNarrow",@"keptAcross",@"keptDown",@"keptMissing",@"paintUnlike",@"paintAcross",@"paintDown",@"paintMuch",@"keptBack"]) {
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
- (id<MTLTexture>)like:(id<MTLTexture>)other of:(MTLPixelFormat)format { return [self like:other of:format part:1]; }
- (id<MTLTexture>)like:(id<MTLTexture>)other of:(MTLPixelFormat)format part:(NSUInteger)part {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:(other.width+part-1)/part height:(other.height+part-1)/part mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    what.storageMode=MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:what];
}
- (BOOL)keep:(id<MTLTexture>)large to:(id<MTLTexture>)film paint:(id<MTLTexture>)paint as:(const kept::Fit &)fit lines:(const kept::Lines &)lines on:(id<MTLCommandBuffer>)command {
    if (!large || !film || !fit.any() || large.width!=film.width*2 || large.height!=film.height*2) return NO;
    if (_one.width!=film.width || _one.height!=film.height) {
        _one=[self like:film of:MTLPixelFormatRGBA16Float]; _two=[self like:film of:MTLPixelFormatRGBA16Float];
        _even=[self like:large of:MTLPixelFormatR16Float]; _narrow=[self like:large of:MTLPixelFormatR16Float];
        _calm=[self like:film of:MTLPixelFormatRGBA16Float part:2]; _turn=[self like:film of:MTLPixelFormatRGBA16Float part:2];
        _unlike=[self like:film of:MTLPixelFormatRGBA16Float part:8]; _across=[self like:film of:MTLPixelFormatRGBA16Float part:8]; _far=[self like:film of:MTLPixelFormatR16Float part:8]; _much=[self like:film of:MTLPixelFormatR16Float part:4];
    }
    if (!_one || !_two || !_even || !_narrow || !_calm || !_turn || !_unlike || !_across || !_far || !_much) { _one=nil; return NO; }
    Weights by={};
    kept::bell(fit.blur,kept::Reach,by.bell); kept::bell(kept::widest(fit),kept::Reach,by.wide);
    by.gain=1.5f; by.least=.8f*(.002f+fit.noise); by.noise=fit.noise;
    by.narrow=lines.narrow; by.most=lines.most; by.soft=lines.soft; by.deep=lines.deep;
    // Two halves above one another, one for each thing that the small network says. Without them nothing is taken for paint.
    const BOOL knows=paint.width==film.width && paint.height==film.height*2;
    by.paint=knows ? .9f : 0;
    id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
    if (!encoder) return NO;
    [encoder setBytes:&by length:sizeof(by) atIndex:0];
    // First the lines, then what is missing, then where paint is. Each reads the first of its textures and writes the second. None writes what it reads: not
    // every device can, the simulated iPad that the tests run in among them.
    id<MTLTexture> steps[13][5]={{large,_one},{_one,_calm},{_calm,_turn},{large,_even,_turn},{_even,_narrow,_one,large},{_narrow,_one},{_one,_two,film},{_two,_one},
        {_two,_unlike,film,paint},{_unlike,_across},{_across,_far},{_far,_much,paint},{_one,large,_narrow,film,_much}};
    for (int i=0;i<13;i++) {
        if (!knows && i>=8 && i<12) continue;
        [encoder setComputePipelineState:_states[i]];
        for (NSUInteger k=0;k<5;k++) if (steps[i][k]) [encoder setTexture:steps[i][k] atIndex:k];
        [encoder dispatchThreadgroups:MTLSizeMake((steps[i][1].width+7)/8,(steps[i][1].height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    }
    [encoder endEncoding];
    return YES;
}
@end
