#import "PPTruer.h"
#include <cmath>

// The same as Waves in the kernel. `weak` is how strong a wave has to be to keep about half, squared: rows of eight, from the coarsest wave on.
struct Waves { float weak[64], light[4], least, more, end, none; };
// The chip works with 16 bits here, which end at 65504. So strengths are of waves in 64ths, and no block of ten bits has more than 4096 then.
static constexpr float Part=1/4096.f;

// In steps of ten bits, for waves of up to a tenth, a fifth, a third of the finest that there is, and beyond.
static Waves wavesFor(double strength,bool met) {
    static constexpr double Weak[]={5.6,7,10,21};
    Waves waves={};
    for (int down=0;down<8;down++) for (int across=0;across<8;across++) {
        const double fine=std::sqrt(down*down+across*across), weak=strength*Weak[fine<1.6 ? 0 : fine<3.2 ? 1 : fine<5.2 ? 2 : 3];
        // Never nothing, or an even area would be 0 divided by 0.
        waves.weak[down*8+across]=std::fmax((float)(weak*weak)*Part,1e-4f);
    }
    // Strong ones get a twentieth more. In ordinary films that ends with the edges of white words, which would get a halo. In HDR it doesn't, because
    // sparks and stars are what needs it most.
    waves.least=.1f; waves.more=.045f; waves.end=met ? 1/(160.f*160*Part) : 0;
    return waves;
}

static const char *const Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
struct Waves { float4 weak[16]; float4 light; float least, more, end, none; };
// An ordinary film comes here once light and colour have met, as red, green and blue. HDR has light by itself, as numbers of ten bits.
constant bool Met [[function_constant(0)]];
constant bool Apart=!Met;
// A group makes Tile by Tile dots. They lie in 8 by 8 overlapping blocks, one for each thread, from four dots before the first one on.
constant int Tile=28, Wide=Tile+8;
// All in 16 bits. With 32 a block doesn't fit into what the chip has at hand for a thread, and all of this took three times as long (31 December).
// Eight numbers, each of which is four columns, into waves and back.
void intoWaves(thread half4 *x) {
    const half4 s0=x[0]+x[7], s1=x[1]+x[6], s2=x[2]+x[5], s3=x[3]+x[4], d0=x[0]-x[7], d1=x[1]-x[6], d2=x[2]-x[5], d3=x[3]-x[4];
    const half4 a=s0+s3, b=s1+s2, c=s0-s3, d=s1-s2;
    x[0]=(a+b)*.35355339h; x[4]=(a-b)*.35355339h;
    x[2]=c*.46193977h+d*.19134172h; x[6]=c*.19134172h-d*.46193977h;
    x[1]=d0*.49039264h+d1*.41573481h+d2*.27778512h+d3*.09754516h;
    x[3]=d0*.41573481h-d1*.09754516h-d2*.49039264h-d3*.27778512h;
    x[5]=d0*.27778512h-d1*.49039264h+d2*.09754516h+d3*.41573481h;
    x[7]=d0*.09754516h-d1*.27778512h+d2*.41573481h-d3*.49039264h;
}
void outOfWaves(thread half4 *x) {
    const half4 a=(x[0]+x[4])*.35355339h, b=(x[0]-x[4])*.35355339h, c=x[2]*.46193977h+x[6]*.19134172h, d=x[2]*.19134172h-x[6]*.46193977h;
    const half4 e0=a+c, e1=b+d, e2=b-d, e3=a-c;
    const half4 o0=x[1]*.49039264h+x[3]*.41573481h+x[5]*.27778512h+x[7]*.09754516h, o1=x[1]*.41573481h-x[3]*.09754516h-x[5]*.49039264h-x[7]*.27778512h;
    const half4 o2=x[1]*.27778512h-x[3]*.49039264h+x[5]*.09754516h+x[7]*.41573481h, o3=x[1]*.09754516h-x[3]*.27778512h+x[5]*.41573481h-x[7]*.49039264h;
    x[0]=e0+o0; x[7]=e0-o0; x[1]=e1+o1; x[6]=e1-o1; x[2]=e2+o2; x[5]=e2-o2; x[3]=e3+o3; x[4]=e3-o3;
}
// Rows become columns. The first eight are the left half of the block, and the others the right one.
void turn(thread half4 *x) {
    const half4x4 a=transpose(half4x4(x[0],x[1],x[2],x[3])), b=transpose(half4x4(x[4],x[5],x[6],x[7])), c=transpose(half4x4(x[8],x[9],x[10],x[11])), d=transpose(half4x4(x[12],x[13],x[14],x[15]));
    for (int i=0;i<4;i++) { x[i]=a[i]; x[4+i]=c[i]; x[8+i]=b[i]; x[12+i]=d[i]; }
}
// How strong the waves of a row are, each with half of those beside it.
struct Row { half4 left, right; };
Row strengths(half4 a,half4 b) {
    a*=1/64.h; b*=1/64.h; a*=a; b*=b;
    Row row={.5h*a+.25h*(half4(0,a.xyz)+half4(a.yzw,b.x)),.5h*b+.25h*(half4(a.w,b.xyz)+half4(b.yzw,0))};
    row.left.x*=4/3.h; row.right.w*=4/3.h;
    return row;
}
kernel void heldBack(texture2d<ushort,access::read> light [[texture(0),function_constant(Apart)]],texture2d<float,access::read> film [[texture(1),function_constant(Met)]],
                     texture2d<ushort,access::write> out [[texture(2),function_constant(Apart)]],texture2d<float,access::write> shown [[texture(3),function_constant(Met)]],
                     constant Waves &by [[buffer(0)]],uint2 group [[threadgroup_position_in_grid]],uint thread_ [[thread_index_in_threadgroup]],
                     threadgroup half *own [[threadgroup(0)]],threadgroup half4 *made [[threadgroup(1)]]) {
    const int2 size=Met ? int2(shown.get_width(),shown.get_height()) : int2(out.get_width(),out.get_height()), first=int2(group)*Tile;
    const int me=int(thread_);
    // Light of the whole tile and four dots around it, in steps of ten bits. Beyond the picture its edge goes on.
    for (int k=me;k<Wide*Wide/16;k+=64) {
        const int2 cell=int2(k%(Wide/4),k/(Wide/4))*4;
        for (int y=0;y<4;y++) for (int x=0;x<4;x++) {
            const int2 in=cell+int2(x,y);
            const uint2 at=uint2(clamp(first+in-4,int2(0),size-1));
            own[in.y*Wide+in.x]=half((Met ? dot(film.read(at).xyz,by.light.xyz)*876 : float(light.read(at).x>>6))-512);
        }
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    // One block for each thread. x has its left half and then its right one, row by row, all from its middle on, because small numbers are more exact.
    const int2 block=int2(me%8,me/8)*4;
    const half middle=own[(block.y+4)*Wide+block.x+4];
    half4 x[16];
    for (int y=0;y<8;y++) for (int side=0;side<2;side++) {
        const int at=(block.y+y)*Wide+block.x+side*4;
        x[side*8+y]=half4(own[at],own[at+1],own[at+2],own[at+3])-middle;
    }
    intoWaves(x); intoWaves(x+8); turn(x); intoWaves(x); intoWaves(x+8);
    // The mean of the block is no wave.
    x[0].x=0;
    Row before={half4(0),half4(0)}, here=strengths(x[0],x[8]);
    for (int y=0;y<8;y++) {
        Row after={half4(0),half4(0)};
        if (y<7) after=strengths(x[y+1],x[y+9]);
        const half edge=y==0 || y==7 ? 4/3.h : 1.h;
        for (int side=0;side<2;side++) {
            const half4 all=(side ? .5h*here.right+.25h*(before.right+after.right) : .5h*here.left+.25h*(before.left+after.left))*edge, weak=half4(by.weak[y*2+side]);
            half4 more=half(by.more);
            if (by.end>0) { const half4 far=min(all*half(by.end),16.h); more/=1.h+far*far; }
            // What changes, and not what is left.
            x[side*8+y]*=(more*all-half(1-by.least)*weak)/(all+weak);
        }
        before=here; here=after;
    }
    outOfWaves(x); outOfWaves(x+8); turn(x); outOfWaves(x); outOfWaves(x+8);
    for (int i=0;i<16;i++) made[me*16+i]=x[i];
    threadgroup_barrier(mem_flags::mem_threadgroup);
    // Four by four dots for each of the first 49 threads. Each lies in four blocks: in the right lower quarter of one, and so on.
    if (me>=49) return;
    const int2 cell=int2(me%7,me/7);
    const int2 dot_=first+cell*4;
    if (any(dot_>=size)) return;
    for (int y=0;y<4;y++) {
        half4 sum=0;
        for (int j=0;j<2;j++) for (int i=0;i<2;i++) sum+=made[((cell.y+j)*8+cell.x+i)*16+(i ? 0 : 8)+(j ? 0 : 4)+y];
        const float4 change=float4(sum)/4;
        for (int i=0;i<4;i++) {
            const int2 to=dot_+int2(i,y);
            if (any(to>=size)) continue;
            if (Met) { const float4 is=film.read(uint2(to)); shown.write(float4(is.xyz+change[i]/876,is.w),uint2(to)); }
            else out.write(ushort4(ushort(clamp(round(float(own[(cell.y*4+y+4)*Wide+cell.x*4+i+4])+512+change[i]),0.f,1023.f))<<6,0,0,0),uint2(to));
        }
    }
}
)metal";

static id<MTLComputePipelineState> makeStep(id<MTLDevice> device,BOOL met) {
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:@(Kernels) options:nil error:&error];
    MTLFunctionConstantValues *how=[MTLFunctionConstantValues new];
    const bool value=met;
    [how setConstantValue:&value type:MTLDataTypeBool atIndex:0];
    id<MTLFunction> function=[library newFunctionWithName:@"heldBack" constantValues:how error:&error];
    id<MTLComputePipelineState> step=function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
#ifdef DEBUG
    if (step.maxTotalThreadsPerThreadgroup<64) NSLog(@"Weak waves of light: %@",error);
#endif
    return step.maxTotalThreadsPerThreadgroup<64 ? nil : step;
}
// The same step for every film. It is made once, and who asks for it meanwhile waits.
static id<MTLComputePipelineState> stepOn(id<MTLDevice> device,BOOL met) {
    static NSMutableDictionary<NSNumber *,id<MTLComputePipelineState>> *known;
    static dispatch_once_t once;
    dispatch_once(&once,^{ known=[NSMutableDictionary dictionary]; });
    @synchronized (known) {
        NSNumber *key=@(device.registryID<<1|(met ? 1 : 0));
        if (!known[key]) known[key]=makeStep(device,met);
        return known[key];
    }
}

@implementation PPTruer {
    id<MTLDevice> _device;
    BOOL _met;
    id<MTLComputePipelineState> _step;
    id<MTLTexture> _before;
}
- (instancetype)initWithDevice:(id<MTLDevice>)device met:(BOOL)met {
    if (!(self=[super init])) return nil;
    _device=device; _met=met; _step=stepOn(device,met);
    return _step ? self : nil;
}
- (id<MTLTexture>)placeFor:(NSUInteger)width height:(NSUInteger)height {
    if (_before.width==width && _before.height==height) return _before;
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:_met ? MTLPixelFormatRGBA16Float : MTLPixelFormatR16Uint width:width height:height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    what.storageMode=MTLStorageModePrivate;
    return _before=[_device newTextureWithDescriptor:what];
}
- (void)cleanInto:(id<MTLTexture>)out strength:(double)strength mix:(const float *)mix on:(id<MTLComputeCommandEncoder>)encoder {
    Waves waves=wavesFor(strength,_met || _standard);
    if (mix) {
        // From how colour goes into the three to how much of each is light.
        const float green=1/(1+mix[2]/mix[0]+mix[1]/mix[3]);
        waves.light[0]=green*mix[2]/mix[0]; waves.light[1]=green; waves.light[2]=green*mix[1]/mix[3];
    }
    [encoder setComputePipelineState:_step];
    [encoder setTexture:_before atIndex:_met ? 1 : 0];
    [encoder setTexture:out atIndex:_met ? 3 : 2];
    [encoder setBytes:&waves length:sizeof(waves) atIndex:0];
    [encoder setThreadgroupMemoryLength:36*36*sizeof(uint16_t) atIndex:0];
    [encoder setThreadgroupMemoryLength:64*16*4*sizeof(uint16_t) atIndex:1];
    [encoder dispatchThreadgroups:MTLSizeMake((out.width+27)/28,(out.height+27)/28,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
}
@end
