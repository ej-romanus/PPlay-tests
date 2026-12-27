// Draws one made-up picture with several sets, says how long it takes, and writes what came out.
#import "Engine/Apple/Shaders/SMPVMetalGraph.h"
#import <QuartzCore/QuartzCore.h>
#include <algorithm>
#include <vector>
static double middle(std::vector<double> v) { std::sort(v.begin(),v.end()); return v.empty() ? 0 : v[v.size()/2]; }
static CVPixelBufferRef film(int w,int h,bool ten) {
    CVPixelBufferRef b=NULL;
    CVPixelBufferCreate(NULL,w,h,ten ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,(__bridge CFDictionaryRef)@{(__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES},&b);
    CVBufferSetAttachment(b,kCVImageBufferYCbCrMatrixKey,kCVImageBufferYCbCrMatrix_ITU_R_709_2,kCVAttachmentMode_ShouldPropagate);
    CVBufferSetAttachment(b,kCVImageBufferChromaLocationTopFieldKey,kCVImageBufferChromaLocation_Left,kCVAttachmentMode_ShouldPropagate);
    CVPixelBufferLockBaseAddress(b,0);
    uint32_t seed=1; auto noise=[&]{ seed=seed*1664525+1013904223; return (int)(seed>>28)-8; };
    for (int p=0;p<2;p++) {
        uint8_t *base=(uint8_t *)CVPixelBufferGetBaseAddressOfPlane(b,p); const size_t row=CVPixelBufferGetBytesPerRowOfPlane(b,p);
        const int s=p ? 2 : 1;
        for (int y=0;y<h/s;y++) for (int x=0;x<w/s;x++) for (int c=0;c<=p;c++) {
            const double X=x*s*1920./w, Y=y*s*1080./h, d=hypot(fmod(X,240)-120,fmod(Y,216)-108);
            const int cell=(int)(X/240)*7+(int)(Y/216)*13;
            double v=p ? 128+((cell*(c ? 37 : 53))%80-40)*(d<80) : (d<80 ? 60+cell*29%150 : 110+X/20);
            if (!p && fabs(d-80)<2.5) v=24;
            if (!p && fmod(X+Y*.7,31)<1.6 && d<80) v-=30;
            const int value=(int)(v*4+(p ? 0 : noise()/2));
            if (ten) ((uint16_t *)(base+y*row))[x*s/ (p ? 1 : 1)*(p ? 1 : 1)+(p ? c : 0)+(p ? x*0 : 0)]=(uint16_t)(std::clamp(value,0,1023)<<6);
            else base[y*row+(p ? x*2+c : x)]=(uint8_t)std::clamp(value/4,0,255);
        }
        if (ten && p) for (int y=0;y<h/2;y++) for (int x=0;x<w/2;x++) for (int c=0;c<2;c++) ((uint16_t *)(base+y*row))[x*2+c]=(uint16_t)((512+((x/60+y/40+c)%5-2)*60)<<6);
    }
    CVPixelBufferUnlockBaseAddress(b,0);
    return b;
}
int main(int argc,char **argv) { @autoreleasepool {
    NSString *metal=@(argv[1]), *out=@(argv[2]); const int rounds=atoi(argv[3]); NSString *only=argc>4 ? @(argv[4]) : nil;
    id<MTLDevice> device=MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> queue=[device newCommandQueue];
    printf("device %s\n",device.name.UTF8String);
    NSArray *max=@[@"Anime4K_Clamp_Highlights.glsl",@"Anime4K_Restore_CNN_UL.glsl",@"Anime4K_Upscale_CNN_x2_UL.glsl",@"Anime4K_AutoDownscalePre_x2.glsl",@"Anime4K_AutoDownscalePre_x4.glsl"];
    NSArray *half=@[max[0],max[1],@"Anime4K_Upscale_CNN_x2_VL.glsl",max[3],max[4]], *rest=@[max[0],max[1]], *detail=@[max[0],@"Anime4K_Restore_CNN_VL.glsl",@"Anime4K_Upscale_CNN_x2_VL.glsl",max[3],max[4]];
    NSArray *fast=@[@"Anime4K_Clamp_Highlights.glsl",@"Anime4K_Restore_CNN_M.glsl",@"Anime4K_Upscale_CNN_x2_M.glsl",@"Anime4K_AutoDownscalePre_x2.glsl",@"Anime4K_AutoDownscalePre_x4.glsl",@"Anime4K_Upscale_CNN_x2_S.glsl"];
    NSDictionary *sets=@{@"0plain":@[],@"1max":max,@"1maxhalf":half,@"1rest":rest,@"1detail":detail,@"2fast":fast,@"3fsrcnnx":@[@"FSRCNNX_x2_16-0-4-1.glsl"],@"4artcnn":@[@"ArtCNN_C4F16_DS.glsl",@"CfL_Prediction.glsl"],@"5ssim":@[@"SSimSuperRes.glsl"],
        @"6bands":@[@"Deband light"],@"7chroma":@[@"FSRCNNX_x2_16-0-4-1.glsl",@"ArtCNN_C4F32_Chroma.glsl"],@"8ravu":@[@"ravu-zoom-ar-r3.glsl"],@"9krig":@[@"KrigBilateral.glsl"]};
    struct { int w,h,W,H; bool ten; } sizes[]={{1920,1080,2420,1361,false},{1280,720,2420,1361,true},{832,468,2368,1332,false},{1920,1080,3840,2160,false},{3840,2160,2420,1361,true},{1920,1080,1920,1080,false},{1918,802,2420,1012,false}};
    for (NSString *name in [sets.allKeys sortedArrayUsingSelector:@selector(compare:)]) {
        if (only && ![name isEqual:only]) continue;
        
        SMPVMetalGraph *graph=[[SMPVMetalGraph alloc] initWithDevice:device directory:metal];
        if (![graph prepare:sets[name]]) { printf("FAILED %s: %s\n",name.UTF8String,graph.failure.UTF8String); continue; }
        int n=0;
        if (!graph) { printf("NO GRAPH\n"); }
        for (auto &s:sizes) { @autoreleasepool {
            const bool small=n==0 || n==3;
            if (n>=3 && ![name isEqual:@"0plain"] && ![name isEqual:@"3fsrcnnx"] && ![name isEqual:@"6bands"] && !(n==6)) { n++; continue; }
            CVPixelBufferRef b=film(s.w,s.h,s.ten); CVMetalTextureCacheRef cache; CVMetalTextureCacheCreate(NULL,NULL,device,NULL,&cache); CVMetalTextureRef y,c;
            CVMetalTextureCacheCreateTextureFromImage(NULL,cache,b,NULL,s.ten ? MTLPixelFormatR16Unorm : MTLPixelFormatR8Unorm,s.w,s.h,0,&y);
            CVMetalTextureCacheCreateTextureFromImage(NULL,cache,b,NULL,s.ten ? MTLPixelFormatRG16Unorm : MTLPixelFormatRG8Unorm,s.w/2,s.h/2,1,&c);
            MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA16Float width:s.W height:s.H mipmapped:NO];
            d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite|MTLTextureUsageRenderTarget; d.storageMode=MTLStorageModePrivate;
            id<MTLTexture> shown=[device newTextureWithDescriptor:d]; id<MTLBuffer> dots=[device newBufferWithLength:s.W*s.H*8 options:MTLResourceStorageModeShared];
            std::vector<double> gpu,cpu; const int times=small ? rounds : 3;
            for (int i=0;i<times;i++) { @autoreleasepool {
                id<MTLCommandBuffer> cmd=[queue commandBuffer];
                const double t=CACurrentMediaTime();
                const BOOL ok=[graph encodeVideo:CVMetalTextureGetTexture(y) chroma:CVMetalTextureGetTexture(c) as:SMPVVideoOf(b) to:shown command:cmd];
                if (i) cpu.push_back((CACurrentMediaTime()-t)*1000);
                if (!ok) { printf("FAILED %s %d: %s\n",name.UTF8String,n,graph.failure.UTF8String); break; }
                [cmd commit]; [cmd waitUntilCompleted];
                if (cmd.error) { printf("FAILED %s %d: %s\n",name.UTF8String,n,cmd.error.description.UTF8String); break; }
                if (i>1) gpu.push_back((cmd.GPUEndTime-cmd.GPUStartTime)*1000);
            } }
            id<MTLCommandBuffer> cmd=[queue commandBuffer]; id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
            [blit copyFromTexture:shown sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0) sourceSize:MTLSizeMake(s.W,s.H,1) toBuffer:dots destinationOffset:0 destinationBytesPerRow:s.W*8 destinationBytesPerImage:0];
            [blit endEncoding]; [cmd commit]; [cmd waitUntilCompleted];
            NSString *file=[NSString stringWithFormat:@"%@/%@_%d.half",out,name,n];
            [[NSData dataWithBytesNoCopy:dots.contents length:s.W*s.H*8 freeWhenDone:NO] writeToFile:file atomically:NO];
            printf("%-10s %dx%d>%dx%d passes %lu gpu %.2f ms cpu %.3f ms\n",name.UTF8String,s.w,s.h,s.W,s.H,(unsigned long)graph.executedPasses,middle(gpu),middle(cpu)); fflush(stdout);
            CFRelease(y); CFRelease(c); CFRelease(cache); CVPixelBufferRelease(b); n++;
        } }
    }
} }
