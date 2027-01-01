#import "PPRighter.h"

static const char *Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
struct Video { float2 y, c; float4 mix; float2 place, rest; };
struct Aside { float2 red, blue; };

// Between dots, with the Catmull-Rom curve.
static float4 curve(float t) {
    return float4(((-.5*t+1)*t-.5)*t,(1.5*t-2.5)*t*t+1,((-1.5*t+2)*t+.5)*t,(.5*t-.5)*t*t);
}
static float between(texture2d<float,access::read> light,float2 at) {
    const float2 base=floor(at);
    const float4 across=curve(at.x-base.x), down=curve(at.y-base.y);
    const int2 last=int2(light.get_width(),light.get_height())-1, from=int2(base);
    float sum=0;
    for (int j=0;j<4;j++) for (int i=0;i<4;i++) sum+=light.read(uint2(clamp(from+int2(i-1,j-1),int2(0),last))).r*across[i]*down[j];
    return sum;
}
// How much red and blue change at each dot when they are taken from where they lie.
kernel void rightApart(texture2d<float,access::read> light [[texture(0)]], texture2d<float,access::sample> colour [[texture(1)]],
                       texture2d<float,access::write> out [[texture(2)]], constant Video &v [[buffer(0)]], constant Aside &aside [[buffer(1)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    constexpr sampler s(coord::pixel,address::clamp_to_edge,filter::linear);
    const float2 at=float2(gid);
    const float y=light.read(gid).r;
    const float2 c=colour.sample(s,at*.5-v.place+.5).rg;
    const float red=(between(light,at+aside.red)-y)*v.y.x+(colour.sample(s,(at+aside.red)*.5-v.place+.5).g-c.g)*v.c.x*v.mix.x;
    const float blue=(between(light,at+aside.blue)-y)*v.y.x+(colour.sample(s,(at+aside.blue)*.5-v.place+.5).r-c.r)*v.c.x*v.mix.w;
    out.write(float4(red,blue,0,0),gid);
}
// The weights of red and blue in brightness follow from the matrix.
kernel void rightLight(texture2d<float,access::read> light [[texture(0)]], texture2d<float,access::read> apart [[texture(1)]],
                       texture2d<float,access::write> out [[texture(2)]], constant Video &v [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    const float2 more=apart.read(gid).rg;
    out.write(float4(saturate(light.read(gid).r+((1-v.mix.x/2)*more.r+(1-v.mix.w/2)*more.g)/v.y.x)),gid);
}
kernel void rightColour(texture2d<float,access::read> colour [[texture(0)]], texture2d<float,access::read> apart [[texture(1)]],
                        texture2d<float,access::write> out [[texture(2)]], constant Video &v [[buffer(0)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=out.get_width() || gid.y>=out.get_height()) return;
    // Where this one lies among the dots of brightness, and those around it, the nearer the more.
    const float2 at=2*float2(gid)+2*v.place, from=floor(at);
    const int2 last=int2(apart.get_width(),apart.get_height())-1;
    float2 sum=0; float whole=0;
    for (int j=-1;j<=2;j++) for (int i=-1;i<=2;i++) {
        const float2 near=from+float2(i,j), far=abs(near-at);
        const float weight=max(0.f,1-far.x/2)*max(0.f,1-far.y/2);
        sum+=weight*apart.read(uint2(clamp(int2(near),int2(0),last))).rg; whole+=weight;
    }
    sum/=whole;
    const float light=(1-v.mix.x/2)*sum.r+(1-v.mix.w/2)*sum.g;
    out.write(float4(saturate(colour.read(gid).rg+(sum.gr-light)/v.mix.wx/v.c.x),0,0),gid);
}
)metal";

static NSString * const Aside=@"PPAside";
void PPSetAside(CVPixelBufferRef frame,const aside::Shift &shift) {
    // The system uses the store of a picture again, so what an earlier one said is taken away.
    if (!shift.any()) { CVBufferRemoveAttachment(frame,(__bridge CFStringRef)Aside); return; }
    NSData *about=[NSData dataWithBytes:&shift length:sizeof(shift)];
    CVBufferSetAttachment(frame,(__bridge CFStringRef)Aside,(__bridge CFTypeRef)about,kCVAttachmentMode_ShouldNotPropagate);
}
aside::Shift PPAsideOf(CVPixelBufferRef frame) {
    aside::Shift shift;
    NSData *about=frame ? CFBridgingRelease(CVBufferCopyAttachment(frame,(__bridge CFStringRef)Aside,NULL)) : nil;
    if (about.length==sizeof(shift)) [about getBytes:&shift length:sizeof(shift)];
    return shift;
}
BOOL PPMeasureAside(CVPixelBufferRef frame,aside::Shift &shift) {
    const OSType format=CVPixelBufferGetPixelFormatType(frame);
    const BOOL ten=format==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
    if ((!ten && format!=kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange) || CVPixelBufferLockBaseAddress(frame,kCVPixelBufferLock_ReadOnly)) return NO;
    // The numbers as they are stored, instead of from 0 to 1.
    const SMPVVideo video=SMPVVideoOf(frame);
    const float whole=ten ? 65535 : 255;
    const aside::Colours colours={{video.y[0]/whole,video.y[1]},{video.c[0]/whole,video.c[1]},{video.mix[0],video.mix[1],video.mix[2],video.mix[3]}};
    const void *light=CVPixelBufferGetBaseAddressOfPlane(frame,0), *colour=CVPixelBufferGetBaseAddressOfPlane(frame,1);
    const size_t rows[]={CVPixelBufferGetBytesPerRowOfPlane(frame,0),CVPixelBufferGetBytesPerRowOfPlane(frame,1)};
    const int w=(int)CVPixelBufferGetWidth(frame), h=(int)CVPixelBufferGetHeight(frame);
    const BOOL found=light && colour && (ten ? aside::measure((const uint16_t *)light,rows[0]/2,(const uint16_t *)colour,rows[1]/2,w,h,colours,shift) :
        aside::measure((const uint8_t *)light,rows[0],(const uint8_t *)colour,rows[1],w,h,colours,shift));
    CVPixelBufferUnlockBaseAddress(frame,kCVPixelBufferLock_ReadOnly);
    return found;
}

// Of the one device that there is. Read and written under the class.
static NSArray<id<MTLComputePipelineState>> *made;

@implementation PPRighter {
    id<MTLDevice> _device;
    NSArray<id<MTLComputePipelineState>> *_states;
    id<MTLTexture> _apart;
}
+ (NSArray<id<MTLComputePipelineState>> *)statesOn:(id<MTLDevice>)device {
    @synchronized(self) { if (made.firstObject.device==device) return made; }
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:@(Kernels) options:nil error:&error];
    NSMutableArray<id<MTLComputePipelineState>> *states=[NSMutableArray array];
    for (NSString *name in @[@"rightApart",@"rightLight",@"rightColour"]) {
        id<MTLFunction> function=[library newFunctionWithName:name];
        id<MTLComputePipelineState> state=function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
        if (!state) {
#ifdef DEBUG
            NSLog(@"Colours back in their place: %@",error);
#endif
            return nil;
        }
        [states addObject:state];
    }
    @synchronized(self) { made=states; }
    return states;
}
+ (void)prepare:(id<MTLDevice>)device {
    if (!device || self.ready) return;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{ (void)[PPRighter statesOn:device]; });
}
+ (BOOL)ready { @synchronized(self) { return made!=nil; } }
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    _device=device;
    _states=[PPRighter statesOn:device];
    return _states ? self : nil;
}
- (id<MTLTexture>)texture:(MTLPixelFormat)format like:(id<MTLTexture>)film {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:film.width height:film.height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    what.storageMode=MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:what];
}
- (BOOL)right:(id<MTLTexture>)light colour:(id<MTLTexture>)colour as:(const SMPVVideo &)video by:(const aside::Shift &)shift on:(id<MTLCommandBuffer>)command {
    if (!light || !colour) return NO;
    if (_light.width!=light.width || _light.height!=light.height || _colour.width!=colour.width || _colour.height!=colour.height) {
        _light=[self texture:MTLPixelFormatR16Unorm like:light]; _colour=[self texture:MTLPixelFormatRG16Unorm like:colour]; _apart=[self texture:MTLPixelFormatRG16Float like:light];
    }
    if (!_light || !_colour || !_apart) { _light=_colour=nil; return NO; }
    id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
    if (!encoder) return NO;
    [encoder setBytes:&video length:sizeof(video) atIndex:0];
    [encoder setBytes:&shift length:sizeof(shift) atIndex:1];
    id<MTLTexture> steps[3][3]={{light,colour,_apart},{light,_apart,_light},{colour,_apart,_colour}};
    for (int i=0;i<3;i++) {
        [encoder setComputePipelineState:_states[i]];
        for (NSUInteger k=0;k<3;k++) [encoder setTexture:steps[i][k] atIndex:k];
        [encoder dispatchThreadgroups:MTLSizeMake((steps[i][2].width+7)/8,(steps[i][2].height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    }
    [encoder endEncoding];
    return YES;
}
@end
