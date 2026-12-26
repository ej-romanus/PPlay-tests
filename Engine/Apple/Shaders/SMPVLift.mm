#import "SMPVLift.h"
#import <simd/simd.h>

static const char *lift = R"metal(
struct Lift { float3x3 toScreen; float most, steep, wide, from, vivid, near; };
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
fragment float4 measureLift(Vertex v [[stage_in]], texture2d<float> frame [[texture(0)]], constant Lift &lift [[buffer(2)]]) {
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    const float2 cell=1/float2(64,32);
    float2 sum=0;
    for (int j=0;j<4;j++) for (int i=0;i<4;i++) {
        const float3 c=saturate(frame.sample(s,v.uv+(float2(i,j)-1.5)*.25*cell).rgb);
        sum+=float2(brightest(c,lift),dot(c,float3(.2126,.7152,.0722)));
    }
    return float4(sum/16,0,1);
}
fragment half4 lifted(Vertex v [[stage_in]], texture2d<float> frame [[texture(0)]], texture2d<float> bright [[texture(1)]],
                      constant Colours &by [[buffer(1)]], constant Lift &lift [[buffer(2)]], constant float *light [[buffer(3)]]) {
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    // The same fine pattern as in an ordinary picture.
    const float3 c=saturate(coloured(frame.sample(s,v.uv).rgb,false,by)+(fract(52.9829189*fract(dot(floor(v.pos.xy),float2(.06711056,.00583715))))-.5)/1023);
    // The table holds roots, which are nearly straight between two steps.
    const float3 at=c*256;
    const uint3 step=uint3(min(at,255.));
    const float3 below=float3(light[step.r],light[step.g],light[step.b]), above=float3(light[step.r+1],light[step.g+1],light[step.b+1]);
    const float3 root=mix(below,above,at-float3(step));
    const float2 whole=bright.read(uint2(0),bright.get_num_mip_levels()-1).rg;
    // Lights shine at night. By day and in a white flash there is hardly more than white, and white words on black stay calm.
    const float night=1-smoothstep(.15,.45,whole.g);
    const float share=lift.wide>0 ? (.08+.92*night*night)*mix(.3,1.,smoothstep(.02,.1,whole.g)) : 1-.65*smoothstep(.1,.7,whole.r);
    float much=brightest(c,lift);
    if (lift.near>0) {
        // By what is around a dot, so that grain is as fine as it was. Sparks and edges still go by themselves.
        const float2 one=lift.near/float2(frame.get_width(),frame.get_height());
        float3 around=0;
        for (int j=-1;j<=1;j++) for (int i=-1;i<=1;i++) if (i || j) around+=frame.sample(s,v.uv+float2(i,j)*one).rgb;
        much=clamp(brightest(saturate(coloured(around/8,false,by)),lift),max(0.,much-.15),min(1.,much+.15));
    }
    // The same numbers mean stronger colours in the screen's wider space. Skin and pale tones don't go there.
    const float3 shown=mix(lift.toScreen*(root*root),root*root,lift.wide*strongly(c,lift));
    return half4(half3(shown*(1+(lift.most-1)*share*pow(much,lift.steep))),1);
}
)metal";

struct Lift { simd_float3x3 toScreen; float most, steep, wide, from, vivid, near; };

@implementation SMPVLift {
    id<MTLRenderPipelineState> _measure, _draw;
    id<MTLTexture> _bright;
    simd_float3x3 _toScreen;
    float _light[257], _converted[257];
}
+ (NSString *)source { return @(lift); }
- (instancetype)initWithDevice:(id<MTLDevice>)device library:(id<MTLLibrary>)library {
    if (!(self=[super init])) return nil;
    MTLRenderPipelineDescriptor *desc=[MTLRenderPipelineDescriptor new];
    desc.vertexFunction=[library newFunctionWithName:@"fullscreen"];
    desc.fragmentFunction=[library newFunctionWithName:@"measureLift"];
    desc.colorAttachments[0].pixelFormat=MTLPixelFormatRG16Float;
    if (!desc.vertexFunction || !desc.fragmentFunction) return nil;
    _measure=[device newRenderPipelineStateWithDescriptor:desc error:nil];
    desc.fragmentFunction=[library newFunctionWithName:@"lifted"];
    desc.colorAttachments[0].pixelFormat=MTLPixelFormatRGBA16Float;
    if (!desc.fragmentFunction) return nil;
    _draw=[device newRenderPipelineStateWithDescriptor:desc error:nil];
    // Halved again and again, its last level is the average of all.
    MTLTextureDescriptor *small=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRG16Float width:64 height:32 mipmapped:YES];
    small.usage=MTLTextureUsageShaderRead|MTLTextureUsageRenderTarget; small.storageMode=MTLStorageModePrivate;
    _bright=[device newTextureWithDescriptor:small];
    if (!_measure || !_draw || !_bright) return nil;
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
    // Lights go further in a release, so skin and paper have to be kept out of it more.
    return {_toScreen,original ? 1.f : (float)self.most,_converts ? 5.f : 3.f,_converts && !original ? .5f : 0.f,
        _drawn ? .65f : .75f,_drawn ? 1.f : .5f,_drawn ? 0.f : 1.5f};
}
- (void)measure:(id<MTLTexture>)frame on:(id<MTLCommandBuffer>)command {
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=_bright;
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
    [blit generateMipmapsForTexture:_bright];
    [blit endEncoding];
}
- (void)prepare:(id<MTLRenderCommandEncoder>)encoder original:(BOOL)original {
    const Lift by=[self liftOf:original];
    const float *light=_converts && !original ? _converted : _light;
    [encoder setRenderPipelineState:_draw];
    [encoder setFragmentTexture:_bright atIndex:1];
    [encoder setFragmentBytes:&by length:sizeof(by) atIndex:2];
    [encoder setFragmentBytes:light length:sizeof(_light) atIndex:3];
}
@end
