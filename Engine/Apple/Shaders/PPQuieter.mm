#import "PPQuieter.h"
#include "PPQuiet.h"

enum { Across, Cells, Curve, Share, Spread, Down, Ten, Kinds };
enum { Rows, Parts, Bands, Shares, Out, Textures };

@implementation PPQuieter {
    id<MTLDevice> _device;
    id<MTLComputePipelineState> _states[2][Kinds];      // of light and colour
    id<MTLTexture> _own[2][Textures], _whole[2];
}
- (instancetype)initWithDevice:(id<MTLDevice>)device {
    if (!(self=[super init])) return nil;
    _device=device;
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:@(quiet::Kernels) options:nil error:&error];
    NSString *names[2][Kinds]={{@"quietAcross",@"quietCells",@"quietCurve",@"quietShare",@"quietSpread",@"quietSpreadDown",@"quietTen"},
        {@"quietAcrossTint",@"quietCellsTint",@"quietCurve",@"quietShareTint",@"quietSpread",@"quietSpreadDown",@"quietTenTint"}};
    BOOL all=library!=nil;
    for (int part=0;part<2;part++) for (int kind=0;kind<Kinds;kind++) {
        id<MTLFunction> function=[library newFunctionWithName:names[part][kind]];
        _states[part][kind]=function ? [device newComputePipelineStateWithFunction:function error:&error] : nil;
        all=all && _states[part][kind];
    }
#ifdef DEBUG
    if (!all) NSLog(@"Less noise: %@",error);
#endif
    return all ? self : nil;
}
- (id<MTLTexture>)light { return _whole[0]; }
- (id<MTLTexture>)colour { return _whole[1]; }
- (id<MTLTexture>)texture:(MTLPixelFormat)format width:(NSUInteger)width height:(NSUInteger)height {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite|MTLTextureUsagePixelFormatView;
    what.storageMode=MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:what];
}
- (BOOL)prepare:(int)part for:(id<MTLTexture>)film {
    id<MTLTexture> __strong *own=_own[part];
    if (own[Out].width==film.width && own[Out].height==film.height) return YES;
    const MTLPixelFormat between=part ? MTLPixelFormatRGBA16Float : MTLPixelFormatRG16Float;
    own[Rows]=[self texture:between width:(film.width+1)/2 height:(film.height+1)/2];
    own[Shares]=[self texture:between width:(film.width+1)/2 height:(film.height+1)/2];
    own[Parts]=[self texture:MTLPixelFormatRG16Float width:64 height:36];
    own[Bands]=[self texture:MTLPixelFormatR16Float width:8 height:1];
    own[Out]=[self texture:part ? MTLPixelFormatRG16Unorm : MTLPixelFormatR16Unorm width:film.width height:film.height];
    _whole[part]=[own[Out] newTextureViewWithPixelFormat:part ? MTLPixelFormatRG16Uint : MTLPixelFormatR16Uint];
    for (int i=0;i<Textures;i++) if (!own[i] || !_whole[part]) { own[Out]=nil; return NO; }
    return YES;
}
- (BOOL)quiet:(id<MTLTexture>)light colour:(id<MTLTexture>)colour on:(id<MTLCommandBuffer>)command {
    id<MTLTexture> films[]={light,colour};
    if (!light || !colour || ![self prepare:0 for:light] || ![self prepare:1 for:colour]) return NO;
    id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
    if (!encoder) return NO;
    for (int part=0;part<2;part++) {
        id<MTLTexture> __strong *own=_own[part];
        // Which kernel, what it reads, what it fills, and how many dots a thread makes each way.
        const struct { int kind; id<MTLTexture> __unsafe_unretained from[2], into; NSUInteger wide, high; } steps[]={
            {Across,{films[part],nil},own[Rows],4,1},{Cells,{own[Rows],nil},own[Parts],1,1},{Curve,{own[Parts],nil},own[Bands],1,1},
            {Share,{own[Rows],own[Bands]},own[Shares],1,4},{Spread,{own[Shares],nil},own[Rows],4,1},{Down,{own[Rows],nil},own[Shares],1,4},{Ten,{own[Shares],films[part]},own[Out],1,1}};
        for (const auto &step:steps) {
            [encoder setComputePipelineState:_states[part][step.kind]];
            for (NSUInteger i=0;i<2;i++) if (step.from[i]) [encoder setTexture:step.from[i] atIndex:i];
            [encoder setTexture:step.into atIndex:16];
            const NSUInteger across=8*step.wide, down=8*step.high;
            [encoder dispatchThreadgroups:MTLSizeMake((step.into.width+across-1)/across,(step.into.height+down-1)/down,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
        }
    }
    [encoder endEncoding];
    return YES;
}
@end
