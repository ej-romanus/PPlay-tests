// Checks how weak waves of light are held back (PPTruer.h) against the same sums written down plainly, and times it. See truer.sh.
#import "PPTruer.h"
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>
typedef std::vector<float> Light;
// What it should come to, dot by dot. `x` is light in steps of ten bits.
static Light plain(const Light &x,int width,int height,double strength,bool met) {
    double wave[8][8]; const double weakest[]={5.6,7,10,21};
    for (int u=0;u<8;u++) for (int i=0;i<8;i++) wave[u][i]=.5*std::cos(M_PI*(i+.5)*u/8)*(u ? 1 : std::sqrt(.5));
    std::vector<double> sum(x.size(),0);
    for (int top=-4;top<height;top+=4) for (int left=-4;left<width;left+=4) {
        double part[8][8], strong[8][8], back[8][8]={};
        for (int v=0;v<8;v++) for (int u=0;u<8;u++) {
            double all=0;
            for (int j=0;j<8;j++) for (int i=0;i<8;i++) all+=wave[v][j]*wave[u][i]*x[(size_t)std::clamp(top+j,0,height-1)*width+std::clamp(left+i,0,width-1)];
            part[v][u]=all;
        }
        for (int v=0;v<8;v++) for (int u=0;u<8;u++) {
            double all=0, of=0;
            for (int j=-1;j<=1;j++) for (int i=-1;i<=1;i++) {
                if (v+j<0 || v+j>7 || u+i<0 || u+i>7) continue;
                const double share=(j ? 1 : 2)*(i ? 1 : 2);
                of+=share; if (v+j || u+i) all+=share*part[v+j][u+i]*part[v+j][u+i];
            }
            const double fine=std::sqrt(u*u+v*v), weak=strength*weakest[fine<1.6 ? 0 : fine<3.2 ? 1 : fine<5.2 ? 2 : 3], e=all/of+1e-3;
            const double far=met ? e/(160.*160) : 0;
            strong[v][u]=u || v ? part[v][u]*(.1+(.9+.045/(1+far*far))*e/(e+weak*weak)-1) : 0;
        }
        for (int v=0;v<8;v++) for (int u=0;u<8;u++) for (int j=0;j<8;j++) for (int i=0;i<8;i++) back[j][i]+=wave[v][j]*wave[u][i]*strong[v][u];
        for (int j=0;j<8;j++) for (int i=0;i<8;i++) if (top+j>=0 && top+j<height && left+i>=0 && left+i<width) sum[(size_t)(top+j)*width+left+i]+=back[j][i]/4;
    }
    Light out(x.size());
    for (size_t i=0;i<x.size();i++) out[i]=(float)(x[i]+sum[i]);
    return out;
}
static double noise(int x,int y) { const double v=std::sin(x*12.9898+y*78.233)*43758.5453; return v-std::floor(v)-.5; }
static id<MTLTexture> texture(id<MTLDevice> device,MTLPixelFormat format,int width,int height) {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite; what.storageMode=MTLStorageModePrivate;
    return [device newTextureWithDescriptor:what];
}
static bool one(id<MTLDevice> device,BOOL met,int width,int height,double strength,bool check) {
    const float mix[]={1.5748f,.1873f,.4681f,1.8556f};
    PPTruer *truer=[[PPTruer alloc] initWithDevice:device met:met];
    if (!truer) { printf("The shader doesn't build\n"); return false; }
    id<MTLCommandQueue> queue=[device newCommandQueue];
    Light x((size_t)width*height);
    for (int j=0;j<height;j++) for (int i=0;i<width;i++) x[(size_t)j*width+i]=(float)std::round(std::clamp(420+220*std::sin(i*.05)*std::cos(j*.037)+((i/37+j/23)%5==0 ? 160 : 0)+14*noise(i,j)+30*std::sin((i+j)*1.1)*((i/90)%2),64.,940.));
    const NSUInteger each=met ? 8 : 2;
    id<MTLBuffer> in=[device newBufferWithLength:x.size()*each options:MTLResourceStorageModeShared], back=[device newBufferWithLength:x.size()*each options:MTLResourceStorageModeShared];
    // Red, green and blue whose light is that, with a colour that changes from place to place.
    for (size_t i=0;i<x.size();i++) {
        if (!met) { ((uint16_t *)in.contents)[i]=(uint16_t)((int)x[i]<<6); continue; }
        const float y=x[i]/876, cb=.05f*std::sin(i*.001f), cr=-.04f*std::cos(i*.002f);
        __fp16 *to=(__fp16 *)in.contents+i*4;
        to[0]=y+mix[0]*cr; to[1]=y-mix[1]*cb-mix[2]*cr; to[2]=y+mix[3]*cb; to[3]=1;
    }
    id<MTLTexture> from=[truer placeFor:width height:height], to=texture(device,met ? MTLPixelFormatRGBA16Float : MTLPixelFormatR16Uint,width,height);
    const MTLSize size=MTLSizeMake(width,height,1);
    auto copy=[&](id<MTLBuffer> buffer,id<MTLTexture> picture,bool into) {
        id<MTLCommandBuffer> command=[queue commandBuffer];
        id<MTLBlitCommandEncoder> e=[command blitCommandEncoder];
        if (into) [e copyFromBuffer:buffer sourceOffset:0 sourceBytesPerRow:width*each sourceBytesPerImage:0 sourceSize:size toTexture:picture destinationSlice:0 destinationLevel:0 destinationOrigin:MTLOriginMake(0,0,0)];
        else [e copyFromTexture:picture sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0) sourceSize:size toBuffer:buffer destinationOffset:0 destinationBytesPerRow:width*each destinationBytesPerImage:0];
        [e endEncoding]; [command commit]; [command waitUntilCompleted];
    };
    copy(in,from,true);
    std::vector<double> times;
    for (int i=0;i<(check ? 1 : 80);i++) {
        id<MTLCommandBuffer> command=[queue commandBuffer];
        id<MTLComputeCommandEncoder> e=[command computeCommandEncoder];
        [truer cleanInto:to strength:strength mix:met ? mix : NULL on:e];
        [e endEncoding]; [command commit]; [command waitUntilCompleted];
        if (command.error) { printf("%s\n",command.error.localizedDescription.UTF8String); return false; }
        times.push_back((command.GPUEndTime-command.GPUStartTime)*1000);
    }
    std::sort(times.begin(),times.end());
    if (!check) { printf("%s %d x %d: %.2f ms (middle), %.2f at best\n",met ? "ordinary" : "HDR",width,height,times[times.size()/2],times[0]); return true; }
    copy(back,to,false);
    const Light should=plain(x,width,height,strength,met);
    double most=0, sum=0, changed=0, tint=0;
    for (size_t i=0;i<x.size();i++) {
        double is;
        if (met) {
            const __fp16 *a=(const __fp16 *)in.contents+i*4, *b=(const __fp16 *)back.contents+i*4;
            is=x[i]+(b[1]-a[1])*876.; tint=std::max(tint,(double)std::fabs((b[0]-a[0])-(b[1]-a[1]))*876);
        } else is=((const uint16_t *)back.contents)[i]>>6;
        const double off=std::fabs(is-should[i]);
        most=std::max(most,off); sum+=off; changed+=std::fabs(should[i]-x[i]);
    }
    const bool right=most<(met ? 1.5 : 1.01) && changed/x.size()>.5;
    printf("%s %d x %d: off by %.3f steps of ten bits at most, %.4f on average, where %.2f change. %.2f between red and green. %s\n",met ? "ordinary" : "HDR",width,height,most,sum/x.size(),changed/x.size(),tint,right ? "Right" : "WRONG");
    return right;
}
int main() {
    @autoreleasepool {
        id<MTLDevice> device=MTLCreateSystemDefaultDevice();
        bool right=true;
        for (BOOL met : {NO,YES}) { right&=one(device,met,250,141,.7,true); right&=one(device,met,197,113,1.2,true); }
        for (BOOL met : {NO,YES}) { one(device,met,2420,1361,.7,false); one(device,met,3456,1944,.7,false); }
        return right ? 0 : 1;
    }
}
