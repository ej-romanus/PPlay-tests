// Runs plans (lists of kernels, textures and weights, made by plans.py) over one picture and says how long each takes.
//   speed <folder> <rounds> [each]
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <algorithm>
#include <vector>
#include <map>
#include <string>
#include <cmath>
static double middle(std::vector<double> v) { std::sort(v.begin(),v.end()); return v.empty() ? 0 : v[v.size()/2]; }
static double least(const std::vector<double> &v) { return v.empty() ? 0 : *std::min_element(v.begin(),v.end()); }
struct Step { id<MTLComputePipelineState> state; std::vector<id<MTLTexture>> from,to; NSUInteger offset; MTLSize groups,threads; std::string name; NSUInteger memory; };
struct Plan { std::string name; std::vector<Step> steps; id<MTLBuffer> weights; id<MTLTexture> result; std::vector<double> times; std::vector<std::vector<double>> each; bool ok=true; };
int main(int argc,char **argv) { @autoreleasepool {
    setvbuf(stdout,NULL,_IOLBF,0);
    NSString *folder=@(argv[1]); const int rounds=atoi(argv[2]); const bool single=argc>3 && !strcmp(argv[3],"each");
    id<MTLDevice> device=MTLCreateSystemDefaultDevice(); id<MTLCommandQueue> queue=[device newCommandQueue];
    printf("device %s, threadgroup memory %lu, rounds %d\n",device.name.UTF8String,(unsigned long)device.maxThreadgroupMemoryLength,rounds);
    for (int f=1001;f<1012;f++) if ([device supportsFamily:(MTLGPUFamily)f]) printf("apple%d ",f-1000);
    printf("\n");
    NSDictionary *all=[NSJSONSerialization JSONObjectWithData:[NSData dataWithContentsOfFile:[folder stringByAppendingPathComponent:@"plans.json"]] options:0 error:nil];
    const NSUInteger W=[all[@"width"] unsignedIntegerValue], H=[all[@"height"] unsignedIntegerValue];
    auto make=[&](NSUInteger w,NSUInteger h,MTLPixelFormat f) {
        MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:f width:w height:h mipmapped:NO];
        d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite; d.storageMode=MTLStorageModePrivate; return [device newTextureWithDescriptor:d]; };
    id<MTLTexture> film=make(W,H,MTLPixelFormatRGBA16Float);
    {
        NSMutableData *dots=[NSMutableData dataWithLength:W*H*8]; __fp16 *p=(__fp16 *)dots.mutableBytes;
        uint32_t seed=1; auto noise=[&]{ seed=seed*1664525+1013904223; return ((int)(seed>>24)-128)/128.; };
        for (NSUInteger y=0;y<H;y++) for (NSUInteger x=0;x<W;x++) {
            const double d=hypot(fmod(x,240.)-120,fmod(y,216.)-108); const int cell=(int)(x/240)*7+(int)(y/216)*13;
            for (int c=0;c<3;c++) { double v=d<80 ? (60+cell*(29+c*11)%150)/255. : (110+x/20.+c*9)/255.; if (fabs(d-80)<2.5) v=.05; if (fmod(x+y*.7,31)<1.6 && d<80) v-=.12; p[(y*W+x)*4+c]=(__fp16)(v+noise()*.012); }
            p[(y*W+x)*4+3]=1;
        }
        id<MTLBuffer> b=[device newBufferWithBytes:dots.bytes length:dots.length options:0]; id<MTLCommandBuffer> c=[queue commandBuffer]; id<MTLBlitCommandEncoder> e=[c blitCommandEncoder];
        [e copyFromBuffer:b sourceOffset:0 sourceBytesPerRow:W*8 sourceBytesPerImage:0 sourceSize:MTLSizeMake(W,H,1) toTexture:film destinationSlice:0 destinationLevel:0 destinationOrigin:MTLOriginMake(0,0,0)]; [e endEncoding]; [c commit]; [c waitUntilCompleted];
    }
    std::map<std::string,id<MTLTexture>> pool;
    NSMutableDictionary *libraries=[NSMutableDictionary dictionary];
    std::vector<Plan> plans;
    for (NSDictionary *p in all[@"plans"]) {
        Plan plan; plan.name=[p[@"name"] UTF8String];
        NSData *w=[NSData dataWithContentsOfFile:[folder stringByAppendingPathComponent:p[@"weights"]]];
        plan.weights=[device newBufferWithBytes:w.bytes length:w.length options:0];
        for (NSDictionary *s in p[@"steps"]) {
            NSString *file=s[@"file"];
            if (!libraries[file]) {
                NSError *error=nil; const double t=CFAbsoluteTimeGetCurrent();
                id<MTLLibrary> l=[device newLibraryWithSource:[NSString stringWithContentsOfFile:[folder stringByAppendingPathComponent:file] encoding:NSUTF8StringEncoding error:nil] options:nil error:&error];
                if (!l) { printf("COMPILE %s: %s\n",file.UTF8String,[error.localizedDescription substringToIndex:MIN((NSUInteger)3500,error.localizedDescription.length)].UTF8String); libraries[file]=NSNull.null; }
                else { libraries[file]=l; printf("%s compiled in %.1f s\n",file.UTF8String,CFAbsoluteTimeGetCurrent()-t); }
            }
            if (libraries[file]==NSNull.null) { plan.ok=false; break; }
            Step step; NSError *error=nil; step.name=[s[@"kernel"] UTF8String];
            id<MTLFunction> f=[libraries[file] newFunctionWithName:s[@"kernel"]];
            step.state=f ? [device newComputePipelineStateWithFunction:f error:&error] : nil;
            if (!step.state) { printf("KERNEL %s: %s\n",step.name.c_str(),error ? error.localizedDescription.UTF8String : "missing"); plan.ok=false; break; }
            auto find=[&](NSString *name) -> id<MTLTexture> {
                if ([name isEqual:@"film"]) return film;
                const bool large=[name hasSuffix:@"@2"], one=[name containsString:@"!r"]; const std::string key=name.UTF8String;
                if (!pool[key]) pool[key]=make(W*(large ? 2 : 1),H*(large ? 2 : 1),one ? MTLPixelFormatR32Float : MTLPixelFormatRGBA16Float);
                return pool[key]; };
            for (NSString *n in s[@"in"]) step.from.push_back(find(n));
            for (NSString *n in s[@"out"]) step.to.push_back(find(n));
            step.offset=[s[@"offset"] unsignedIntegerValue];
            const NSUInteger bx=[s[@"block"][0] unsignedIntegerValue], by=[s[@"block"][1] unsignedIntegerValue], tx=[s[@"block"][2] unsignedIntegerValue], ty=[s[@"block"][3] unsignedIntegerValue];
            const NSUInteger w2=s[@"grid"] ? [s[@"grid"][0] unsignedIntegerValue] : step.to[0].width, h2=s[@"grid"] ? [s[@"grid"][1] unsignedIntegerValue] : step.to[0].height;
            step.groups=MTLSizeMake((w2+bx-1)/bx,(h2+by-1)/by,1); step.threads=MTLSizeMake(tx,ty,1);
            if (tx*ty>step.state.maxTotalThreadsPerThreadgroup) { printf("KERNEL %s allows only %lu threads\n",step.name.c_str(),(unsigned long)step.state.maxTotalThreadsPerThreadgroup); plan.ok=false; break; }
            step.memory=step.state.staticThreadgroupMemoryLength;
            plan.result=step.to[0]; plan.steps.push_back(step);
        }
        plan.each.resize(plan.steps.size());
        if (plan.ok) plans.push_back(plan); else printf("LEFT OUT %s\n",plan.name.c_str());
    }
    auto put=[&](id<MTLComputeCommandEncoder> e,Plan &p,const Step &s) {
        [e setComputePipelineState:s.state]; [e setBuffer:p.weights offset:s.offset atIndex:1];
        for (size_t i=0;i<s.from.size();i++) [e setTexture:s.from[i] atIndex:i];
        for (size_t i=0;i<s.to.size();i++) [e setTexture:s.to[i] atIndex:16+i];
        [e dispatchThreadgroups:s.groups threadsPerThreadgroup:s.threads];
    };
    std::vector<std::vector<float>> drawn;
    for (int r=0;r<rounds+1;r++) for (auto &p:plans) @autoreleasepool {
        for (int again=0;again<2;again++) {   // the first wakes the chip up and fills its caches
        id<MTLCommandBuffer> c=[queue commandBuffer]; id<MTLComputeCommandEncoder> e=[c computeCommandEncoder];
        for (auto &s:p.steps) put(e,p,s);
        [e endEncoding]; [c commit]; [c waitUntilCompleted];
        if (c.error && p.ok) { printf("FAILED %s: %s\n",p.name.c_str(),c.error.description.UTF8String); p.ok=false; }
        if (r && again) p.times.push_back((c.GPUEndTime-c.GPUStartTime)*1000);
        }
        if (!r) {
            id<MTLBuffer> b=[device newBufferWithLength:p.result.width*p.result.height*8 options:0]; id<MTLCommandBuffer> c2=[queue commandBuffer]; id<MTLBlitCommandEncoder> blit=[c2 blitCommandEncoder];
            [blit copyFromTexture:p.result sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0) sourceSize:MTLSizeMake(p.result.width,p.result.height,1) toBuffer:b destinationOffset:0 destinationBytesPerRow:p.result.width*8 destinationBytesPerImage:0]; [blit endEncoding]; [c2 commit]; [c2 waitUntilCompleted];
            const size_t n=p.result.width*p.result.height; std::vector<float> v(n*3); const __fp16 *q=(const __fp16 *)b.contents;
            for (size_t i=0;i<n;i++) for (int k=0;k<3;k++) v[i*3+k]=q[i*4+k];
            drawn.push_back(v);
        }
        if (single && r) for (size_t i=0;i<p.steps.size();i++) @autoreleasepool {
            id<MTLCommandBuffer> c=[queue commandBuffer]; id<MTLComputeCommandEncoder> e=[c computeCommandEncoder]; put(e,p,p.steps[i]); [e endEncoding]; [c commit]; [c waitUntilCompleted];
            p.each[i].push_back((c.GPUEndTime-c.GPUStartTime)*1000);
        }
    }
    for (size_t i=0;i<plans.size();i++) {
        auto &p=plans[i]; size_t other=0; NSString *like=nil;
        for (NSDictionary *d in all[@"plans"]) if (p.name==[d[@"name"] UTF8String]) like=d[@"like"];
        for (size_t k=0;k<plans.size();k++) if (like && plans[k].name==like.UTF8String) other=k;
        double sum=0,most=0; size_t bad=0,over=0; const auto &a=drawn[i], &b=drawn[other];
        const bool same=a.size()==b.size();
        if (same) for (size_t k=0;k<a.size();k++) { const double d=fabs(a[k]-b[k])*255; if (!std::isfinite(d)) { bad++; continue; } sum+=d; most=std::max(most,d); over+=d>1; }
        printf("%-26s %7.2f ms (least %.2f)  apart from %s: mean %.4f most %.3f over1 %zu%s%s  threads %lu\n",p.name.c_str(),middle(p.times),least(p.times),plans[other].name.c_str(),same ? sum/a.size() : -1,most,over,bad ? " NOT FINITE" : "",p.ok ? "" : " FAILED",(unsigned long)[&]{ NSUInteger l=4096; for (auto &s:p.steps) l=std::min(l,s.state.maxTotalThreadsPerThreadgroup); return l; }());
        if (single) for (size_t k=0;k<p.steps.size();k++) printf("    %-22s %6.2f ms  (threads %lu, wide %lu, memory %lu)\n",p.steps[k].name.c_str(),middle(p.each[k]),(unsigned long)p.steps[k].state.maxTotalThreadsPerThreadgroup,(unsigned long)p.steps[k].state.threadExecutionWidth,(unsigned long)p.steps[k].memory);
    }
} }
