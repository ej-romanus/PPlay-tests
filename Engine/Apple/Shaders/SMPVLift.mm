#import "SMPVLift.h"
#import "SMPVEnhancedHDR.h"
#import <simd/simd.h>

static const char *lift = R"metal(
struct Lift { float3x3 toScreen; float most, steep, wide, from, vivid, near, step, rich; };
// From 0 for what stays to 1 for the brightest. White and pale tones count by how bright they look. Fire, lamps and magic are
// drawn in strong colours, which look darker than they are meant, so those also count by their strongest part.
float strongly(float3 c, constant Lift &lift) {
    const float high=max(c.r,max(c.g,c.b)), low=min(c.r,min(c.g,c.b));
    return lift.vivid*smoothstep(lift.near>0 ? .6 : .45,.9,(high-low)/max(high,.001));
}
float brightest(float3 c, constant Lift &lift) {
    const float y=dot(c,float3(.2126,.7152,.0722));
    return saturate((y+(max(c.r,max(c.g,c.b))-y)*.8*strongly(c,lift)-lift.from)/(1-lift.from));
}
// The same for the way of releases, where every tone counts.
float levelOf(float3 c, constant Lift &lift) {
    const float y=dot(c,float3(.2126,.7152,.0722));
    return y+(max(c.r,max(c.g,c.b))-y)*.4*strongly(c,lift);
}
fragment float4 measureLift(Vertex v [[stage_in]], texture2d<float> frame [[texture(0)]], constant Lift &lift [[buffer(2)]]) {
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    const float2 cell=1/float2(64,32);
    float2 sum=0;
    for (int j=0;j<4;j++) for (int i=0;i<4;i++) {
        const float3 c=saturate(frame.sample(s,v.uv+(float2(i,j)-1.5)*.25*cell).rgb);
        const float level=dot(c,float3(.2126,.7152,.0722));
        sum+=float2(lift.wide>0 ? step(.8,level) : brightest(c,lift),level);
    }
    return float4(sum/16,0,1);
}
// What was measured, but steady for as long as a scene lasts, so that nothing in it gets brighter or darker because something else
// comes into the picture. A cut counts at once. Only what gets bright is followed quickly, or a flash would dazzle.
fragment float4 settleLift(Vertex v [[stage_in]], texture2d<float> now [[texture(0)]], texture2d<float> before [[texture(1)]],
                           texture2d<float> last [[texture(2)]], constant float2 &pace [[buffer(0)]]) {
    const float2 seen=now.read(uint2(0),now.get_num_mip_levels()-1).rg;
    if (pace.x>=1) return float4(seen,0,1);
    float apart=0;
    for (uint j=0;j<4;j++) for (uint i=0;i<8;i++) apart+=abs(now.read(uint2(i,j),3).g-before.read(uint2(i,j),3).g);
    if (apart/32>.07) return float4(seen,0,1);
    const float2 was=last.read(uint2(0)).rg;
    return float4(was+(seen-was)*float2(seen.r>was.r ? pace.y : pace.x,pace.x),0,1);
}
// A film in eight bits goes from one brightness to the next in steps, and lifting makes those larger. A dot that is almost the
// average of four somewhere around it becomes that average, so a sky has no edges in it and everything else stays as it is.
float3 unstepped(texture2d<float> frame, sampler s, float2 uv, float2 place, float most) {
    const float3 c=frame.sample(s,uv).rgb;
    if (most<=0) return c;
    const float angle=6.2831853*fract(52.9829189*fract(dot(place,float2(.06711056,.00583715)))), far=fract(52.9829189*fract(dot(place+47,float2(.00583715,.06711056))));
    const float2 size=float2(frame.get_width(),frame.get_height()), o=float2(cos(angle),sin(angle))*far*size.x/120;
    const float3 around=(frame.sample(s,uv+o/size).rgb+frame.sample(s,uv-o/size).rgb+frame.sample(s,uv+float2(-o.y,o.x)/size).rgb+frame.sample(s,uv+float2(o.y,-o.x)/size).rgb)/4;
    return select(c,around,abs(c-around)<most);
}
fragment half4 lifted(Vertex v [[stage_in]], texture2d<float> frame [[texture(0)]], texture2d<float> bright [[texture(1)]],
                      constant Colours &by [[buffer(1)]], constant Lift &lift [[buffer(2)]], constant float *light [[buffer(3)]]) {
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    // The same fine pattern as in an ordinary picture.
    const float3 c=saturate(coloured(unstepped(frame,s,v.uv,floor(v.pos.xy),lift.step),false,by)+(fract(52.9829189*fract(dot(floor(v.pos.xy),float2(.06711056,.00583715))))-.5)/1023);
    // The table holds roots, which are nearly straight between two steps.
    const float3 at=c*256;
    const uint3 step=uint3(min(at,255.));
    const float3 below=float3(light[step.r],light[step.g],light[step.b]), above=float3(light[step.r+1],light[step.g+1],light[step.b+1]);
    const float3 root=mix(below,above,at-float3(step));
    const float2 whole=bright.read(uint2(0)).rg;
    float3 near=c;
    if (lift.near>0) {
        // By what is around a dot, so that grain is as fine as it was. Sparks and edges still go by themselves.
        const float2 one=lift.near/float2(frame.get_width(),frame.get_height());
        float3 around=0;
        for (int j=-1;j<=1;j++) for (int i=-1;i<=1;i++) if (i || j) around+=frame.sample(s,v.uv+float2(i,j)*one).rgb;
        near=saturate(coloured(around/8,false,by));
    }
    float times;
    if (lift.wide>0) {
        // Found by comparing five films that exist in both ways. Middle tones are about 2.3 times as bright in HDR, and the brightest
        // up to ten times. Pictures that are white all over and white words on black get less of that.
        const float own=levelOf(c,lift), v=lift.near>0 ? clamp(levelOf(near,lift),own-.04,own+.04) : own;
        const float share=(1-.7*smoothstep(.35,.85,whole.r))*mix(.15,1.,smoothstep(.004,.03,whole.g));
        times=2+.15/(v+.02)+(lift.most-2-.15/1.02)*share*pow(saturate(v),6.);
    } else {
        const float own=brightest(c,lift), much=lift.near>0 ? clamp(brightest(near,lift),max(0.,own-.15),min(1.,own+.15)) : own;
        times=1+(lift.most-1)*(1-.65*smoothstep(.1,.7,whole.r))*pow(much,lift.steep);
    }
    // The same numbers mean stronger colours in the screen's wider space. Skin and pale tones don't go there.
    float3 shown=mix(lift.toScreen*(root*root),root*root,lift.wide*strongly(c,lift));
    if (lift.rich>0) {
        // Drawn films have a little more colour in their HDR versions, from middle tones on.
        const float grey=dot(shown,float3(.2290,.6917,.0793));
        shown=max(float3(0),grey+(shown-grey)*(1+lift.rich*smoothstep(.1,.5,levelOf(c,lift))));
    }
    return half4(half3(shown*times),1);
}
)metal";

struct Lift { simd_float3x3 toScreen; float most, steep, wide, from, vivid, near, step, rich; };

@implementation SMPVLift {
    id<MTLRenderPipelineState> _measure, _settle, _draw;
    id<MTLTexture> _bright[2], _settled[2];     // of this picture and of the one before
    int _turn;
    BOOL _started;
    simd_float3x3 _toScreen;
    float _light[257], _converted[257];
}
+ (NSString *)source { return @(lift); }
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    _measure=[SMPVEnhancedHDR drawing:@"measureLift" as:MTLPixelFormatRG16Float on:device];
    _settle=[SMPVEnhancedHDR drawing:@"settleLift" as:MTLPixelFormatRG16Float on:device];
    _draw=[SMPVEnhancedHDR drawing:@"lifted" as:MTLPixelFormatRGBA16Float on:device];
    // Halved again and again, its last level is the average of all.
    MTLTextureDescriptor *small=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRG16Float width:64 height:32 mipmapped:YES];
    small.usage=MTLTextureUsageShaderRead|MTLTextureUsageRenderTarget; small.storageMode=MTLStorageModePrivate;
    for (int i=0;i<2;i++) _bright[i]=[device newTextureWithDescriptor:small];
    small.width=small.height=small.mipmapLevelCount=1;
    for (int i=0;i<2;i++) _settled[i]=[device newTextureWithDescriptor:small];
    if (!_measure || !_settle || !_draw || !_bright[0] || !_bright[1] || !_settled[0] || !_settled[1]) return nil;
    _pace=1/24.;
    _peak=_room=1;
    // The curve of the screens that ordinary video is made on (BT.1886). Devices show it lighter in the dark.
    for (int i=0;i<=256;i++) _converted[i]=powf(i/256.f,1.2f);
    CGColorSpaceRef usual=CGColorSpaceCreateWithName(kCGColorSpaceITUR_709);
    [self useColoursOf:usual];
    CGColorSpaceRelease(usual);
    return self;
}
- (double)most { return MAX(1.,_converts ? _peak : MIN(_peak,_room)); }
// Asked of the system, so that everything that isn't lifted looks as it does in a layer with the film's own colours.
- (void)useColoursOf:(CGColorSpaceRef)space {
    if (!space || CGColorSpaceGetNumberOfComponents(space)!=3) return;
    CGColorSpaceRef screen=CGColorSpaceCreateWithName(kCGColorSpaceExtendedLinearDisplayP3);
    BOOL (^convert)(CGFloat,CGFloat,CGFloat,simd_float3 *)=^BOOL(CGFloat r,CGFloat g,CGFloat b,simd_float3 *to) {
        const CGFloat parts[]={r,g,b,1};
        CGColorRef from=CGColorCreate(space,parts), made=from ? CGColorCreateCopyByMatchingToColorSpace(screen,kCGRenderingIntentRelativeColorimetric,from,NULL) : NULL;
        const BOOL good=made && CGColorGetNumberOfComponents(made)==4;
        if (good) { const CGFloat *c=CGColorGetComponents(made); *to=simd_make_float3((float)c[0],(float)c[1],(float)c[2]); }
        CGColorRelease(from); CGColorRelease(made);
        return good;
    };
    simd_float3 grey, columns[3];
    float light[257];
    BOOL good=YES;
    for (int i=0;i<=256 && good;i++) { good=convert(i/256.,i/256.,i/256.,&grey); light[i]=sqrtf(MAX(0.f,grey.y)); }
    good=good && convert(1,0,0,&columns[0]) && convert(0,1,0,&columns[1]) && convert(0,0,1,&columns[2]);
    CGColorSpaceRelease(screen);
    if (!good) return;
    memcpy(_light,light,sizeof(light));
    _toScreen=simd_matrix(columns[0],columns[1],columns[2]);
}
- (Lift)liftOf:(BOOL)original {
    return {_toScreen,original ? 1.f : (float)self.most,3.f,_converts && !original ? .5f : 0.f,
        _drawn ? .65f : .75f,_drawn ? 1.f : .5f,_drawn ? 0.f : 1.5f,_eightBits && !original ? 1.5f/255 : 0.f,_converts && _drawn && !original ? .12f : 0.f};
}
- (void)measure:(id<MTLTexture>)frame on:(id<MTLCommandBuffer>)command {
    _turn=1-_turn;
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=_bright[_turn];
    pass.colorAttachments[0].loadAction=MTLLoadActionDontCare;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> encoder=[command renderCommandEncoderWithDescriptor:pass];
    const Lift by=[self liftOf:NO];
    [encoder setRenderPipelineState:_measure];
    [encoder setFragmentBytes:&by length:sizeof(by) atIndex:2];
    [encoder setFragmentTexture:frame atIndex:0];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [encoder endEncoding];
    id<MTLBlitCommandEncoder> blit=[command blitCommandEncoder];
    [blit generateMipmapsForTexture:_bright[_turn]];
    [blit endEncoding];
    // A second to get used to a picture with fewer lights, and a fifth of that to one with more.
    const simd_float2 pace=_started ? simd_make_float2(1-exp(-_pace),1-exp(-_pace*5)) : simd_make_float2(1,1);
    _started=YES;
    pass.colorAttachments[0].texture=_settled[_turn];
    encoder=[command renderCommandEncoderWithDescriptor:pass];
    [encoder setRenderPipelineState:_settle];
    [encoder setFragmentBytes:&pace length:sizeof(pace) atIndex:0];
    [encoder setFragmentTexture:_bright[_turn] atIndex:0];
    [encoder setFragmentTexture:_bright[1-_turn] atIndex:1];
    [encoder setFragmentTexture:_settled[1-_turn] atIndex:2];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [encoder endEncoding];
}
- (void)prepare:(id<MTLRenderCommandEncoder>)encoder original:(BOOL)original {
    const Lift by=[self liftOf:original];
    const float *light=_converts && !original ? _converted : _light;
    [encoder setRenderPipelineState:_draw];
    [encoder setFragmentTexture:_settled[_turn] atIndex:1];
    [encoder setFragmentBytes:&by length:sizeof(by) atIndex:2];
    [encoder setFragmentBytes:light length:sizeof(_light) atIndex:3];
}
@end
