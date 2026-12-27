#import "SMPVMetalGraph.h"
#import <CommonCrypto/CommonDigest.h>
#import "ShaderReader.h"
#include <cmath>
#include <vector>

using Texture = id<MTLTexture>;
using Pipeline = id<MTLComputePipelineState>;
typedef NSMutableDictionary<NSString *,Texture> TextureMap;
static NSString *const TooLarge=@"These shaders need more memory than there is";

static double evaluate(NSString *expression, TextureMap *images, Texture target, double fallback) {
    if (!expression.length) return fallback;
    std::vector<double> stack;
    for (NSString *token in [expression componentsSeparatedByCharactersInSet:NSCharacterSet.whitespaceCharacterSet]) {
        if (!token.length) continue;
        if ([token hasSuffix:@".w"] || [token hasSuffix:@".h"]) {
            NSString *key=[token substringToIndex:token.length-2];
            Texture image=[key isEqualToString:@"OUTPUT"] ? target : images[key];
            if (!image) return NAN;
            stack.push_back([token hasSuffix:@".w"] ? image.width : image.height);
        } else if ([token isEqual:@"!"]) {
            if (stack.empty()) return NAN;
            stack.back()=stack.back()==0;
        } else if (token.length==1 && [@"+-*/%><=" containsString:token]) {
            if (stack.size()<2) return NAN;
            double b=stack.back(); stack.pop_back();
            double &a=stack.back();
            switch ([token characterAtIndex:0]) {
                case '+': a+=b; break;
                case '-': a-=b; break;
                case '=': a=a==b; break;
                case '*': a*=b; break;
                case '/': if (b==0) return NAN; a/=b; break;
                case '%': if (b==0) return NAN; a=fmod(a,b); break;
                case '>': a=a>b; break;
                case '<': a=a<b; break;
            }
        } else {
            double v;
            if (![[NSScanner scannerWithString:token] scanDouble:&v]) return NAN;
            stack.push_back(v);
        }
    }
    return stack.size()==1 ? stack[0] : NAN;
}

static NSArray *helpers(void) {
    return @[@"resample",@"luminance",@"chrominance",@"combinePlanes",@"packEDR",@"restoreEDR",@"debandEDR",@"fromVideo",@"lumaPlane",@"chromaPlane",@"joinPlanes",@"bothPlanes",@"joinColours",@"sizeAcross",@"sizeDown",@"sizeAcrossCrisp",@"sizeDownCrisp",@"toLight",@"fromLight",@"toSigmoid",@"fromSigmoid",@"shift"];
}

SMPVVideo SMPVVideoOf(CVPixelBufferRef frame) {
    const OSType format=CVPixelBufferGetPixelFormatType(frame);
    const BOOL ten=format==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
    NSDictionary *tags=CFBridgingRelease(CVBufferCopyAttachments(frame,kCVAttachmentMode_ShouldPropagate));
    NSString *matrix=tags[(__bridge id)kCVImageBufferYCbCrMatrixKey], *place=tags[(__bridge id)kCVImageBufferChromaLocationTopFieldKey];
    double red=.2126, blue=.0722;
    // Without a word on it, old television sizes are taken to be in old television colours, as mpv does.
    const BOOL small=!matrix && CVPixelBufferGetWidth(frame)<1280 && CVPixelBufferGetHeight(frame)<=576;
    if (small || [matrix isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_ITU_R_601_4]) { red=.299; blue=.114; }
    else if ([matrix isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_ITU_R_2020]) { red=.2627; blue=.0593; }
    else if ([matrix isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_SMPTE_240M_1995]) { red=.212; blue=.087; }
    const double green=1-red-blue, unit=ten ? 65535./64 : 255, step=ten ? 4 : 1;
    const BOOL centre=[place isEqual:(__bridge id)kCVImageBufferChromaLocation_Center] || [place isEqual:(__bridge id)kCVImageBufferChromaLocation_Top];
    const BOOL top=[place isEqual:(__bridge id)kCVImageBufferChromaLocation_TopLeft] || [place isEqual:(__bridge id)kCVImageBufferChromaLocation_Top];
    return {{(float)(unit/(219*step)),-16/219.f},{(float)(unit/(224*step)),-128/224.f},
        {(float)(2-2*red),(float)((2-2*blue)*blue/green),(float)((2-2*red)*red/green),(float)(2-2*blue)},{centre ? .25f : 0,top ? 0 : .25f}};
}

// Compiled once and kept for the next film. The system lets go of them when memory runs short.
static NSCache<NSString *,Pipeline> *compiled(void) {
    static NSCache *cache;
    static dispatch_once_t once;
    dispatch_once(&once,^{ cache=[NSCache new]; });
    return cache;
}

@implementation SMPVLarger
@end

@implementation SMPVMetalGraph {
    id<MTLDevice> _device;
    id<MTLCommandQueue> _queue;
    id<MTLSamplerState> _sampler;
    NSString *_dir;
    NSDictionary *_manifest;
    NSArray<NSArray *> *_programs;
    NSArray<TextureMap *> *_tables;         // what some shaders look up, for each program
    NSMutableIndexSet *_networks;           // those that enlarge brightness, which may have been done already
    NSUInteger _restores;                   // the program whose work the neural engine can do
    NSDictionary<NSString *,Pipeline> *_states;
    id<MTLBuffer> _weights;
    NSMutableArray<Texture> *_pool;
    NSMapTable<Texture,id<MTLSamplerState>> *_samplers;    // for tables that aren't read as pictures are
    NSUInteger _bytes;
    BOOL _planes, _bands, _colour, _halves;
    BOOL _crisp;                            // whether what a network enlarged is sized without softening it
    SMPVVideo _video;
    struct { float rounds, limit, reach, frame; } _smooth;
    NSUInteger _formatKey;
    struct { float input[2], target[2], random; int frame; } _dimensions;   // what every shader can ask for
    NSSet<NSString *> *_stages;
}

- (instancetype)initWithDevice:(id<MTLDevice>)device directory:(NSString *)directory {
    if (!(self=[super init])) return nil;
    _device=device;
    _dir=[directory copy];
    _queue=[device newCommandQueue];
    MTLSamplerDescriptor *s=[MTLSamplerDescriptor new];
    s.minFilter=s.magFilter=MTLSamplerMinMagFilterLinear;
    s.sAddressMode=s.tAddressMode=MTLSamplerAddressModeClampToEdge;
    _sampler=[device newSamplerStateWithDescriptor:s];
    _pool=[NSMutableArray array];
    _samplers=[NSMapTable strongToStrongObjectsMapTable];
    _manifest=[SMPVMetalGraph manifest:directory];
    if (!_manifest.count || !_queue || !_sampler) return nil;
    _states=[self compile:helpers()];
    return _states ? self : nil;
}

+ (NSDictionary *)manifest:(NSString *)directory {
    static NSMutableDictionary *read;
    @synchronized(self) {
        if (!read) read=[NSMutableDictionary dictionary];
        if (!read[directory]) {
            NSData *data=[NSData dataWithContentsOfFile:[directory stringByAppendingPathComponent:@"passes.json"]];
            read[directory]=(data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil) ?: @{};
        }
        return read[directory];
    }
}

// Where the translations of the viewer's own files are kept, and what each is called there. By what is in the file, so an
// edited one gets a new translation.
static NSString *ownFolder(void) {
    return [NSSearchPathForDirectoriesInDomains(NSCachesDirectory,NSUserDomainMask,YES).firstObject stringByAppendingPathComponent:@"Shaders"];
}
static NSString *ownName(NSData *data) {
    unsigned char hash[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(data.bytes,(CC_LONG)data.length,hash);
    // The number goes up whenever ShaderReader writes something else than before.
    NSMutableString *name=[NSMutableString stringWithString:@"own1x"];
    for (int i=0;i<10;i++) [name appendFormat:@"%02x",hash[i]];
    return name;
}
static NSDictionary *listed(const std::string &hook,const shaders::Pass &pass,NSString *kernel) {
    NSMutableArray *binds=[NSMutableArray array];
    for (auto &name:pass.binds) [binds addObject:@(name.c_str()) ?: @""];
    NSMutableDictionary *p=[@{@"hook":@(hook.c_str()),@"bind":binds,@"kernel":kernel,@"block":@[@(pass.block[0]),@(pass.block[1]),@(pass.block[2]),@(pass.block[3])],@"own":@YES} mutableCopy];
    auto put=[&](NSString *key,const std::string &value) { if (!value.empty()) p[key]=@(value.c_str()); };
    put(@"save",pass.save); put(@"desc",pass.about); put(@"when",pass.when); put(@"width",pass.width); put(@"height",pass.height);
    if (pass.components>0) p[@"components"]=@(pass.components);
    if (pass.shift[0]!=0 || pass.shift[1]!=0) p[@"shift"]=@[@(pass.shift[0]),@(pass.shift[1])];
    return p;
}
// Reads and translates a file, or finds what was made of it before.
+ (NSDictionary *)own:(NSString *)path {
    static NSMutableDictionary<NSString *,NSDictionary *> *read;
    static dispatch_queue_t line;
    static dispatch_once_t once;
    dispatch_once(&once,^{ read=[NSMutableDictionary dictionary]; line=dispatch_queue_create("app.pplay.shaders.own",DISPATCH_QUEUE_SERIAL); });
    NSData *data=[NSData dataWithContentsOfFile:path];
    if (!data.length) return @{@"problem":@"The file is gone."};
    NSString *name=ownName(data);
    __block NSDictionary *entry=nil;
    dispatch_sync(line,^{
        if ((entry=read[name])) return;
        NSString *folder=[ownFolder() stringByAppendingPathComponent:name], *list=[folder stringByAppendingPathComponent:@"passes.json"];
        NSData *kept=[NSData dataWithContentsOfFile:list];
        entry=kept ? [NSJSONSerialization JSONObjectWithData:kept options:0 error:nil] : nil;
        if (!entry) entry=[self translate:data as:name into:folder];
        read[name]=entry;
    });
    return entry;
}
+ (NSDictionary *)translate:(NSData *)data as:(NSString *)name into:(NSString *)folder {
    shaders::File file=shaders::read(std::string((const char *)data.bytes,data.length));
    shaders::translate(file,name.UTF8String);
    if (!file.problem.empty()) return @{@"problem":@(file.problem.c_str()),@"mpv":@(file.alwaysNeedsMPV)};
    NSFileManager *files=NSFileManager.defaultManager;
    [files createDirectoryAtPath:folder withIntermediateDirectories:YES attributes:nil error:nil];
    NSMutableArray *passes=[NSMutableArray array];
    BOOL kept=YES;
    for (size_t i=0;i<file.passes.size();i++) {
        auto &pass=file.passes[i];
        NSString *kernel=[NSString stringWithFormat:@"%@_%zu",name,i];
        for (auto &hook:pass.hooks) [passes addObject:listed(hook,pass,kernel)];
        kept=kept && [@(pass.metal.c_str()) writeToFile:[folder stringByAppendingPathComponent:[kernel stringByAppendingPathExtension:@"metal"]] atomically:YES encoding:NSUTF8StringEncoding error:nil];
    }
    NSMutableDictionary *tables=[NSMutableDictionary dictionary];
    for (size_t i=0;i<file.tables.size();i++) {
        auto &table=file.tables[i];
        NSString *stored=[NSString stringWithFormat:@"%@_t%zu",name,i];
        tables[@(table.name.c_str())]=@{@"file":stored,@"size":@[@(table.size[0]),@(table.size[1]),@(table.size[2])],@"sides":@(table.sides),@"nearest":@(table.nearest),@"repeats":@(table.repeats)};
        kept=kept && [[NSData dataWithBytes:table.halves.data() length:table.halves.size()] writeToFile:[folder stringByAppendingPathComponent:[stored stringByAppendingPathExtension:@"bin"]] atomically:YES];
    }
    NSDictionary *entry=@{@"passes":passes,@"tables":tables,@"folder":name};
    // Last, so that a list means that all of it is there.
    kept=kept && [[NSJSONSerialization dataWithJSONObject:entry options:0 error:nil] writeToFile:[folder stringByAppendingPathComponent:@"passes.json"] atomically:YES];
    return kept ? entry : @{@"problem":@"There is no room to prepare it."};
}
+ (NSString *)problemWith:(NSString *)path directory:(NSString *)directory needsMPV:(BOOL *)needsMPV {
    if ([self knows:path directory:directory]) return nil;
    NSDictionary *entry=[self own:path];
    if (needsMPV) *needsMPV=[entry[@"mpv"] boolValue];
    return entry[@"problem"];
}
+ (NSString *)quickProblemWith:(NSString *)path directory:(NSString *)directory needsMPV:(BOOL *)needsMPV {
    if ([self knows:path directory:directory]) return nil;
    static NSCache<NSString *,NSArray *> *read;
    static dispatch_once_t once;
    dispatch_once(&once,^{ read=[NSCache new]; });
    NSDictionary *about=[NSFileManager.defaultManager attributesOfItemAtPath:path error:nil];
    if (!about) return @"The file is gone.";
    NSString *key=[NSString stringWithFormat:@"%@ %@ %llu",path,about.fileModificationDate,about.fileSize];
    NSArray *known=[read objectForKey:key];
    if (!known) {
        NSData *data=[NSData dataWithContentsOfFile:path];
        const shaders::File file=shaders::read(std::string((const char *)data.bytes,data.length));
        known=@[@(file.problem.c_str()) ?: @"",@(file.alwaysNeedsMPV)];
        [read setObject:known forKey:key];
    }
    if (needsMPV) *needsMPV=[known[1] boolValue];
    return [known[0] length] ? known[0] : nil;
}
static NSString *viewers;
+ (NSString *)shaderDirectory { return viewers; }
+ (void)setShaderDirectory:(NSString *)folder { viewers=[folder copy]; }
// The passes of a shader: the app's translation, or for the viewer's own files and edited copies the one made here.
- (NSDictionary *)entryFor:(NSString *)name {
    NSString *path=viewers ? [viewers stringByAppendingPathComponent:name] : nil;
    if (!path || ![NSFileManager.defaultManager fileExistsAtPath:path] || [SMPVMetalGraph knows:path directory:_dir]) return _manifest[name];
    return [SMPVMetalGraph own:path];
}

// The viewer can edit the copies in Files. Only those that came with the app were translated.
+ (BOOL)knows:(NSString *)path directory:(NSString *)directory {
    static NSMutableDictionary<NSString *,NSNumber *> *checked;
    NSString *name=path.lastPathComponent, *original=[self manifest:directory][name][@"sha256"];
    if (!original) return NO;
    NSDictionary *file=[NSFileManager.defaultManager attributesOfItemAtPath:path error:nil];
    if (!file) return NO;
    NSString *key=[NSString stringWithFormat:@"%@ %llu %f",path,file.fileSize,file.fileModificationDate.timeIntervalSince1970];
    @synchronized(self) {
        if (!checked) checked=[NSMutableDictionary dictionary];
        if (checked[key]) return checked[key].boolValue;
    }
    // The same downloads may have Windows line endings or trailing blanks.
    NSData *data=[NSData dataWithContentsOfFile:path];
    NSString *text=data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : nil;
    if (text) {
        text=[text stringByReplacingOccurrencesOfString:@"^[\\s]+|[\\s]+$" withString:@"" options:NSRegularExpressionSearch range:NSMakeRange(0,text.length)];
        text=[text stringByReplacingOccurrencesOfString:@"[ \\t\\r]+\\n" withString:@"\n" options:NSRegularExpressionSearch range:NSMakeRange(0,text.length)];
        data=[[text stringByAppendingString:@"\n"] dataUsingEncoding:NSUTF8StringEncoding];
    }
    unsigned char hash[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(data.bytes,(CC_LONG)data.length,hash);
    NSMutableString *digest=[NSMutableString string];
    for (unsigned char v : hash) [digest appendFormat:@"%02x",v];
    const BOOL same=[digest isEqual:original];
    @synchronized(self) { checked[key]=@(same); }
    return same;
}

+ (void)warm:(NSArray<NSString *> *)names directory:(NSString *)directory {
    id<MTLDevice> device=MTLCreateSystemDefaultDevice();
    if (device) [[[SMPVMetalGraph alloc] initWithDevice:device directory:directory] prepare:names];
}

- (NSString *)source:(NSString *)name {
    // The viewer's own are in a folder that has the first part of the kernel's name.
    NSString *folder=[name hasPrefix:@"own1x"] ? [ownFolder() stringByAppendingPathComponent:[name componentsSeparatedByString:@"_"][0]] : _dir;
    NSString *file=[folder stringByAppendingPathComponent:[name stringByAppendingPathExtension:@"metal"]];
    return [NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:nil];
}

// The file that holds a kernel. Only the translated shaders have one each.
- (NSString *)fileFor:(NSString *)kernel {
    if ([helpers() containsObject:kernel]) return @"../metal-support";
    return [kernel hasPrefix:@"smpv_"] || [kernel hasPrefix:@"own1x"] ? kernel : @"../metal-networks";
}

- (NSDictionary<NSString *,Pipeline> *)compile:(NSArray<NSString *> *)kernels {
    NSMutableDictionary *states=[NSMutableDictionary dictionary];
    NSMutableDictionary<NSString *,NSMutableArray *> *files=[NSMutableDictionary dictionary];
    for (NSString *kernel in kernels) {
        Pipeline ready=[compiled() objectForKey:kernel];
        if (ready) { states[kernel]=ready; continue; }
        NSString *file=[self fileFor:kernel];
        if (!files[file]) files[file]=[NSMutableArray array];
        if (![files[file] containsObject:kernel]) [files[file] addObject:kernel];
    }
    __block NSString *failure=nil;
    // Side by side: the compiler uses one core for each.
    void (^each)(NSArray *,void (^)(id))=^(NSArray *items,void (^work)(id)) {
        dispatch_apply(items.count,dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^(size_t i){ @autoreleasepool { work(items[i]); } });
    };
    each(files.allKeys,^(NSString *file){
        NSError *error=nil;
        NSString *code=[self source:file];
        id<MTLLibrary> library=code ? [self->_device newLibraryWithSource:code options:nil error:&error] : nil;
        each(files[file],^(NSString *kernel){
            NSError *problem=error;
            id<MTLFunction> function=[library newFunctionWithName:kernel];
            Pipeline state=function ? [self->_device newComputePipelineStateWithFunction:function error:&problem] : nil;
            @synchronized(states) {
                if (state) { states[kernel]=state; [compiled() setObject:state forKey:kernel]; }
                else failure=problem.localizedDescription ?: kernel;
            }
        });
    });
    if (failure) { _failure=failure; return nil; }
    return states;
}

// The shaders that make brightness twice as large, or as large as the screen.
+ (BOOL)enlarges:(NSString *)name {
    if ([name containsString:@"Chroma"]) return NO;
    for (NSString *start in @[@"ArtCNN",@"FSRCNNX",@"CuNNy",@"nnedi3",@"ravu"]) if ([name hasPrefix:start]) return YES;
    return NO;
}

+ (NSUInteger)restoresIn:(NSArray<NSString *> *)names {
    for (NSUInteger i=0;i<names.count;i++) {
        NSString *name=names[i], *start=@"Anime4K_Restore_CNN_";
        if (![name hasPrefix:start]) {
            // This one only looks at the picture, for later.
            if ([@[@"In-between frames",@"Anime4K_Clamp_Highlights.glsl"] containsObject:name]) continue;
            return NSNotFound;
        }
        NSString *size=[[name substringFromIndex:start.length] stringByReplacingOccurrencesOfString:@"Soft_" withString:@""];
        if (![@[@"VL.glsl",@"UL.glsl"] containsObject:size]) return NSNotFound;
        // Others of Anime4K take the picture from there. A shader for brightness or colour would have come first.
        for (NSString *later in [names subarrayWithRange:NSMakeRange(i+1,names.count-i-1)]) if (![later hasPrefix:@"Anime4K_"]) return NSNotFound;
        return i;
    }
    return NSNotFound;
}

- (Texture)table:(NSString *)name size:(NSArray<NSNumber *> *)size {
    NSData *data=[NSData dataWithContentsOfFile:[_dir stringByAppendingPathComponent:[name stringByAppendingPathExtension:@"bin"]]];
    const NSUInteger w=size[0].unsignedIntegerValue, h=size[1].unsignedIntegerValue;
    if (!w || data.length!=w*h*8) { _failure=@"A table that a shader needs is missing"; return nil; }
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA16Float width:w height:h mipmapped:NO];
    d.usage=MTLTextureUsageShaderRead;
    d.storageMode=MTLStorageModeShared;
    Texture table=[_device newTextureWithDescriptor:d];
    [table replaceRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0 withBytes:data.bytes bytesPerRow:w*8];
    return table;
}

- (Texture)ownTable:(NSDictionary *)about folder:(NSString *)folder {
    NSString *file=[[[ownFolder() stringByAppendingPathComponent:folder] stringByAppendingPathComponent:about[@"file"]] stringByAppendingPathExtension:@"bin"];
    NSData *data=[NSData dataWithContentsOfFile:file];
    const NSUInteger w=[about[@"size"][0] unsignedIntegerValue], h=[about[@"size"][1] unsignedIntegerValue], deep=[about[@"size"][2] unsignedIntegerValue];
    if (!w || !h || !deep || data.length!=w*h*deep*8 || (deep>1 && MAX(w,MAX(h,deep))>2048)) { _failure=@"A table that a shader needs is missing"; return nil; }
    MTLTextureDescriptor *d=[MTLTextureDescriptor new];
    d.textureType=[about[@"sides"] intValue]==3 ? MTLTextureType3D : [about[@"sides"] intValue]==1 ? MTLTextureType1D : MTLTextureType2D;
    d.pixelFormat=MTLPixelFormatRGBA16Float; d.width=w; d.height=h; d.depth=deep;
    d.usage=MTLTextureUsageShaderRead; d.storageMode=MTLStorageModeShared;
    Texture table=[_device newTextureWithDescriptor:d];
    [table replaceRegion:MTLRegionMake3D(0,0,0,w,h,deep) mipmapLevel:0 slice:0 withBytes:data.bytes bytesPerRow:w*8 bytesPerImage:w*h*8];
    MTLSamplerDescriptor *s=[MTLSamplerDescriptor new];
    s.minFilter=s.magFilter=[about[@"nearest"] boolValue] ? MTLSamplerMinMagFilterNearest : MTLSamplerMinMagFilterLinear;
    s.sAddressMode=s.tAddressMode=s.rAddressMode=[about[@"repeats"] boolValue] ? MTLSamplerAddressModeRepeat : MTLSamplerAddressModeClampToEdge;
    [_samplers setObject:[_device newSamplerStateWithDescriptor:s] forKey:table];
    return table;
}

- (BOOL)prepare:(NSArray<NSString *> *)names {
    NSMutableArray *programs=[NSMutableArray array];
    NSMutableArray *kernels=[helpers() mutableCopy];
    _failure=nil;
    NSMutableArray<TextureMap *> *tables=[NSMutableArray array];
    NSMutableSet *stages=[NSMutableSet set];
    [_samplers removeAllObjects];
    BOOL planes=NO, colour=NO, halves=NO, crisp=NO;
    float bands[3]={0,0,0};
    _networks=[NSMutableIndexSet indexSet];
    _restores=NSNotFound;
    const NSUInteger restores=[SMPVMetalGraph restoresIn:names];
    for (NSString *name in names) {
        // As strong as mpv with one round at 32, two at 40 and three at 48.
        NSArray *strength=@{@"Deband light":@[@1,@32,@16],@"Deband":@[@2,@40,@18],@"Deband strong":@[@3,@48,@20]}[name];
        if (strength) { bands[0]=[strength[0] floatValue]; bands[1]=[strength[1] floatValue]/16384; bands[2]=[strength[2] floatValue]; continue; }
        // Someone else's work, before or after these.
        if ([@[@"Apple upscaler",@"MetalFX",@"In-between frames"] containsObject:name] || [name hasPrefix:@"Neural model"]) continue;
        NSDictionary *entry=[self entryFor:name];
        NSArray *passes=entry[@"passes"];
        if (!passes.count) { _failure=entry[@"problem"] ?: [@"No Metal translation for " stringByAppendingString:name]; return NO; }
        if (restores!=NSNotFound && [name isEqual:names[restores]] && _restores==NSNotFound) _restores=programs.count;
        if ([SMPVMetalGraph enlarges:name]) {
            [_networks addIndex:programs.count];
            // The ones that sharpen as well (DS) are closer with the softer way of sizing.
            crisp=![name.stringByDeletingPathExtension hasSuffix:@"DS"];
        }
        TextureMap *known=[NSMutableDictionary dictionary];
        NSString *folder=entry[@"folder"];
        for (NSString *table in entry[@"tables"])
            if (!(known[table]=folder ? [self ownTable:entry[@"tables"][table] folder:folder] : [self table:table size:entry[@"tables"][table]])) return NO;
        [tables addObject:known];
        [programs addObject:passes];
        for (NSDictionary *pass in passes) {
            [kernels addObject:pass[@"kernel"]];
            [stages addObject:pass[@"hook"]];
            if ([@[@"LUMA",@"CHROMA",@"NATIVE"] containsObject:pass[@"hook"]]) planes=YES;
            if ([pass[@"hook"] isEqual:@"NATIVE"]) colour=YES;
            if ([pass[@"hook"] isEqual:@"CHROMA"]) halves=YES;
            if (pass[@"weights"] && !_weights) {
                NSData *data=[NSData dataWithContentsOfFile:[_dir stringByAppendingPathComponent:@"networks.bin"]];
                _weights=data.length ? [_device newBufferWithBytes:data.bytes length:data.length options:MTLResourceStorageModeShared] : nil;
                if (!_weights) { _failure=@"The network weights are missing"; return NO; }
            }
        }
    }
    NSDictionary *states=[self compile:kernels];
    if (!states) return NO;
    _states=states; _stages=stages;
    _planes=planes; _colour=colour; _halves=halves; _crisp=crisp; _bands=bands[0]>0;
    _smooth={bands[0],bands[1],bands[2],0};
    _programs=programs; _tables=tables;
    [_pool removeAllObjects];
    _bytes=0;
    return YES;
}

// A texture may be reused once no live hook references it. The passes run in order,
// and Metal tracks the reads and writes between them.
- (Texture)textureW:(NSUInteger)w h:(NSUInteger)h parts:(NSUInteger)parts live:(NSSet *)live {
    if (!w || !h || w>16384 || h>16384) return nil;
    const MTLPixelFormat format=parts==1 ? MTLPixelFormatR16Float : parts==2 ? MTLPixelFormatRG16Float : MTLPixelFormatRGBA16Float;
    for (Texture t in _pool) if (t.width==w && t.height==h && t.pixelFormat==format && ![live containsObject:t]) return t;
    NSUInteger bytes=w*h*(parts==1 ? 2 : parts==2 ? 4 : 8);
    if (_bytes+bytes > MIN(512ULL<<20,NSProcessInfo.processInfo.physicalMemory/12)) return nil;
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
    d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    d.storageMode=MTLStorageModePrivate;
    Texture t=[_device newTextureWithDescriptor:d];
    if (t) { [_pool addObject:t]; _bytes+=bytes; }
    return t;
}

- (BOOL)encode:(NSString *)kernel from:(NSArray<Texture> *)textures to:(NSArray<Texture> *)results
          pass:(NSDictionary *)pass with:(id<MTLComputeCommandEncoder>)e {
    Pipeline state=_states[kernel];
    if (!state || !results.count || !e || textures.count>16) return NO;
    NSArray *block=pass[@"block"];
    // How many pixels a group covers in each direction, and how many threads that takes.
    NSUInteger x=8, y=8, tx=8, ty=8;
    if (block) { x=[block[0] unsignedIntegerValue]; y=[block[1] unsignedIntegerValue]; tx=[block[2] unsignedIntegerValue]; ty=[block[3] unsignedIntegerValue]; }
    else if (pass[@"step"]) x=y=8*[pass[@"step"] unsignedIntegerValue];
    if (!x || !y || tx*ty>state.maxTotalThreadsPerThreadgroup) return NO;
    [e setComputePipelineState:state];
    [e setBytes:&_dimensions length:sizeof(_dimensions) atIndex:0];
    if ([@[@"fromVideo",@"lumaPlane",@"chromaPlane",@"joinPlanes",@"bothPlanes"] containsObject:kernel]) {
        [e setBytes:&_video length:sizeof(_video) atIndex:2];
        [e setBytes:&_smooth length:sizeof(_smooth) atIndex:3];
    }
    if ([kernel isEqual:@"shift"]) {
        const float by[]={[pass[@"shift"][0] floatValue],[pass[@"shift"][1] floatValue]};
        [e setBytes:by length:sizeof(by) atIndex:2];
    }
    if ([kernel isEqual:@"joinColours"]) {
        const uint32_t place[]={[pass[@"margin"] unsignedIntValue],[pass[@"rows"] unsignedIntValue]};
        [e setBytes:place length:sizeof(place) atIndex:2];
    }
    if (pass[@"weights"]) [e setBuffer:_weights offset:[pass[@"weights"] unsignedIntegerValue] atIndex:1];
    NSUInteger slot=0;
    for (Texture t in textures) {
        [e setTexture:t atIndex:slot];
        [e setSamplerState:[_samplers objectForKey:t] ?: _sampler atIndex:slot++];
    }
    slot=16;
    for (Texture t in results) [e setTexture:t atIndex:slot++];
    [e dispatchThreadgroups:MTLSizeMake((results[0].width+x-1)/x,(results[0].height+y-1)/y,1)
      threadsPerThreadgroup:MTLSizeMake(tx,ty,1)];
    return YES;
}

- (BOOL)encodeInput:(Texture)input chroma:(Texture)chroma to:(Texture)output command:(id<MTLCommandBuffer>)cmd hdr:(BOOL)hdr {
    id<MTLComputeCommandEncoder> encoder=[cmd computeCommandEncoder];
    if (!encoder) return NO;
    BOOL done=[self encodeInput:input chroma:chroma to:output with:encoder hdr:hdr];
    [encoder endEncoding];
    return done;
}

- (BOOL)encodeInput:(Texture)input chroma:(Texture)chroma to:(Texture)output with:(id<MTLComputeCommandEncoder>)encoder hdr:(BOOL)hdr {
    _executedPasses=0;
    _gpuMilliseconds=0;
    _failure=nil;
    if (!input || !output || !_programs) return NO;
    NSUInteger key=(input.width<<48)^(input.height<<32)^(output.width<<16)^output.height;
    if (_formatKey!=key) { [_pool removeAllObjects]; _bytes=0; _formatKey=key; }
    _dimensions={{(float)input.width,(float)input.height},{(float)output.width,(float)output.height},arc4random()/(float)UINT32_MAX,_dimensions.frame+1};
    Texture linear=input;
    if (hdr) {
        if (input.pixelFormat!=MTLPixelFormatRGBA16Float || output.pixelFormat!=MTLPixelFormatRGBA16Float) return NO;
        input=[self textureW:linear.width h:linear.height parts:4 live:nil];
        if (!input) { _failure=TooLarge; return NO; }
        if (![self encode:_bands ? @"debandEDR" : @"packEDR" from:@[linear] to:@[input] pass:nil with:encoder]) return NO;
    }
    NSArray *programs=_bypass ? @[] : _programs;
    // The shaders that ask for brightness or colour by themselves get the film's own.
    // Once enlarged elsewhere it is brightness that comes in, so the colour has to join it.
    SMPVLarger *whole=_larger.rows ? _larger : nil, *bright=whole ? nil : _larger;
    const BOOL planes=programs.count && _planes, own=chroma && !_bypass && (planes || _bands || bright);
    if (chroma && !own) {
        Texture rgb=[self textureW:input.width h:input.height parts:4 live:nil];
        if (!rgb) { _failure=TooLarge; return NO; }
        if (![self encode:@"fromVideo" from:@[input,chroma] to:@[rgb] pass:nil with:encoder]) return NO;
        input=rgb;
    }
    TextureMap *shared=[@{@"NATIVE":input,@"NATIVE_CROPPED":input,@"MAIN":input} mutableCopy];
    NSMutableArray<TextureMap *> *saved=[NSMutableArray array];
    NSMutableArray<NSMutableSet<NSString *> *> *skipped=[NSMutableArray array];
    for (NSUInteger i=0;i<programs.count;i++) { [saved addObject:[NSMutableDictionary dictionary]]; [skipped addObject:[NSMutableSet set]]; }
    auto allocTexture = [&](NSUInteger w,NSUInteger h,NSUInteger parts=4,NSArray *also=nil) -> Texture {
        NSMutableSet *live=[NSMutableSet setWithArray:shared.allValues];
        for (TextureMap *map in saved) [live addObjectsFromArray:map.allValues];
        if (also) [live addObjectsFromArray:also];
        Texture t=[self textureW:w h:h parts:parts live:live];
        if (!t) self->_failure=TooLarge;
        return t;
    };
    // Beyond 1080p the network for colour takes more memory and time than there is.
    const BOOL colours=_colour && planes && input.width*input.height<=1920*1088;
    if (own) {
        Texture seen=bright.luma ?: input;
        Texture y=allocTexture(bright ? bright.width : seen.width,bright ? bright.height : seen.height,1);
        const SMPVVideo film=_video;
        if (bright) { _video.y[0]=bright.scale; _video.y[1]=bright.offset; }
        const BOOL done=y && [self encode:@"lumaPlane" from:@[seen] to:@[y] pass:nil with:encoder];
        _video=film;
        if (!done) return NO;
        shared[@"LUMA"]=y;
        Texture uv=allocTexture(chroma.width,chroma.height,2);
        if (!uv || ![self encode:@"chromaPlane" from:@[chroma] to:@[uv] pass:nil with:encoder]) return NO;
        shared[@"CHROMA"]=uv;
        _smooth.frame=fmod(_smooth.frame+1,64);
    } else if (planes) {
        Texture y=allocTexture(input.width,input.height,1);
        if (!y || ![self encode:@"luminance" from:@[input] to:@[y] pass:nil with:encoder]) return NO;
        shared[@"LUMA"]=y;
        // This colour is as large as the film already. Only the shaders that enlarge colour want it as it was before.
        Texture uv=_halves || colours ? allocTexture((input.width+1)/2,(input.height+1)/2,2) : allocTexture(input.width,input.height,2);
        if (!uv || ![self encode:@"chrominance" from:@[input] to:@[uv] pass:nil with:encoder]) return NO;
        shared[@"CHROMA"]=uv;
    }
    // Networks for colour look at the film's own brightness and colour together, before anything enlarges brightness.
    Texture film=shared[@"NATIVE"];
    const SMPVVideo place=_video;
    if (colours) {
        // Made from the whole film, its colour sits in the middle of every four pixels.
        if (!own) _video.place[0]=_video.place[1]=.25;
        Texture y=shared[@"LUMA"];
        if (own && bright) {
            y=allocTexture(input.width,input.height,1);
            if (!y || ![self encode:@"lumaPlane" from:@[input] to:@[y] pass:nil with:encoder]) return NO;
        }
        Texture both=allocTexture(input.width,input.height,4,@[y]);
        if (!both || ![self encode:@"bothPlanes" from:@[y,shared[@"CHROMA"]] to:@[both] pass:nil with:encoder]) return NO;
        shared[@"NATIVE"]=both;
    }
    for (NSString *stage in @[@"NATIVE",@"LUMA",@"CHROMA",@"MAIN",@"LINEAR",@"SIGMOID",@"PREKERNEL",@"POSTKERNEL",@"SCALED",@"OUTPUT"]) {
        const BOOL light=[stage isEqual:@"LINEAR"], sigmoid=[stage isEqual:@"SIGMOID"];
        if ((light || sigmoid) && (_bypass || ![_stages containsObject:stage])) continue;
        if ([stage isEqual:@"NATIVE"] && !colours) continue;
        if ([stage isEqual:@"LUMA"]) shared[@"NATIVE"]=film;
        if ([stage isEqual:@"MAIN"] && (planes || own)) {
            Texture y=shared[@"LUMA"];
            Texture rgb=allocTexture(y.width,y.height);
            if (!rgb || ![self encode:own ? @"joinPlanes" : @"combinePlanes" from:own ? @[y,shared[@"CHROMA"],input] : @[y,shared[@"CHROMA"]] to:@[rgb] pass:nil with:encoder]) return NO;
            shared[@"MAIN"]=rgb;
            [shared removeObjectsForKeys:@[@"LUMA",@"CHROMA"]];
            _video=place;
        } else if (light || sigmoid) {
            // For shaders that want to work with light instead of the film's own values, and back again below.
            Texture from=shared[@"MAIN"], next=allocTexture(from.width,from.height);
            if (!next || ![self encode:light ? @"toLight" : @"toSigmoid" from:@[from] to:@[next] pass:nil with:encoder]) return NO;
            shared[stage]=next;
        } else if ([stage isEqual:@"PREKERNEL"]) shared[stage]=shared[@"MAIN"];
        else if ([stage isEqual:@"POSTKERNEL"]) {
            Texture sized=shared[@"PREKERNEL"];
            const BOOL crisp=_crisp && !_bypass && sized.width>input.width;
            if (sized.width!=output.width) {
                Texture next=allocTexture(output.width,sized.height);
                if (!next || ![self encode:crisp ? @"sizeAcrossCrisp" : @"sizeAcross" from:@[sized] to:@[next] pass:nil with:encoder]) return NO;
                sized=shared[stage]=next;
            }
            if (sized.height!=output.height) {
                Texture next=allocTexture(output.width,output.height);
                if (!next || ![self encode:crisp ? @"sizeDownCrisp" : @"sizeDown" from:@[sized] to:@[next] pass:nil with:encoder]) return NO;
                sized=next;
            }
            shared[stage]=sized;
        } else if ([stage isEqual:@"SCALED"]) shared[stage]=shared[@"POSTKERNEL"];
        else if ([stage isEqual:@"OUTPUT"]) shared[stage]=shared[@"SCALED"];
        if (!shared[stage]) continue;
        for (NSUInteger i=0;i<programs.count;i++) {
            if ((bright || _waitsForLarger) && [_networks containsIndex:i]) continue;
            // Restored elsewhere, it is still as large as the film. The shader after it enlarges it.
            if ((whole || _waitsForLarger) && i==_restores) {
                if (!whole || ![stage isEqual:@"MAIN"]) continue;
                Texture joined=allocTexture(whole.width,whole.height);
                NSDictionary *place=@{@"margin":@(whole.margin),@"rows":@(whole.rows)};
                if (!joined || ![self encode:@"joinColours" from:@[whole.luma] to:@[joined] pass:place with:encoder]) return NO;
                shared[stage]=joined;
                _executedPasses++;
                continue;
            }
            NSArray *passes=programs[i];
            TextureMap *local=saved[i];
            for (NSUInteger j=0;j<passes.count;j++) @autoreleasepool {
                NSDictionary *p=passes[j];
                if (![p[@"hook"] isEqual:stage]) continue;
                Texture base=shared[stage];
                TextureMap *map=[shared mutableCopy];
                [map addEntriesFromDictionary:local];
                [map addEntriesFromDictionary:_tables[i]];
                map[@"HOOKED"]=base;
                double when=evaluate(p[@"when"],map,output,1);
                // mpv passes over what asks for a picture that isn't there, and so does this for the viewer's own.
                const BOOL theirs=p[@"own"]!=nil;
                if (theirs) for (NSString *name in p[@"bind"]) if (!map[name]) { when=0; break; }
                if (theirs && !std::isfinite(when)) when=0;
                if (!std::isfinite(when)) return NO;
                NSArray<NSString *> *made=[p[@"save"] isKindOfClass:NSArray.class] ? p[@"save"] : @[p[@"save"] ?: stage];
                // CfL after another shader for colour: its first passes have nothing to do, and the rest needs what they make.
                if (when!=0) for (NSString *name in p[@"bind"]) if (!map[name] && [skipped[i] containsObject:name]) { when=0; break; }
                if (when==0) { [skipped[i] addObjectsFromArray:made]; continue; }
                NSMutableArray *bindings=[NSMutableArray array];
                for (NSString *name in p[@"bind"]) {
                    if (!map[name]) { _failure=[@"Missing texture " stringByAppendingString:name]; return NO; }
                    [bindings addObject:map[name]];
                }
                double w=evaluate(p[@"width"],map,output,base.width);
                double h=evaluate(p[@"height"],map,output,base.height);
                if (!(w>0 && h>0 && w<=16384 && h<=16384)) return NO;
                // A layer of a network fills several textures at once.
                NSArray<NSString *> *names=made;
                const NSInteger parts=p[@"components"] ? [p[@"components"] integerValue] : [stage isEqual:@"LUMA"] ? 1 : [stage isEqual:@"CHROMA"] ? 2 : 4;
                NSMutableArray<Texture> *results=[NSMutableArray array];
                for (NSUInteger k=0;k<names.count;k++) {
                    Texture dst=allocTexture(llround(w),llround(h),parts,results);
                    if (!dst) return NO;
                    [results addObject:dst];
                }
                if (![self encode:p[@"kernel"] from:bindings to:results pass:p with:encoder]) return NO;
                _executedPasses++;
                if (p[@"shift"]) {
                    // Its result sits a little beside the film, and says by how much.
                    Texture moved=allocTexture(results[0].width,results[0].height,parts,results);
                    if (!moved || ![self encode:@"shift" from:results to:@[moved] pass:p with:encoder]) return NO;
                    results=[@[moved] mutableCopy];
                }
                [names enumerateObjectsUsingBlock:^(NSString *name,NSUInteger k,BOOL *stop) {
                    if ([name isEqual:stage]) shared[stage]=results[k];
                    else if ([name isEqual:@"CHROMA"]) {
                        // Now as large as the film, and in the same places.
                        shared[name]=results[k];
                        self->_video.place[0]=self->_video.place[1]=.25;
                    }
                    else local[name]=results[k];
                }];
                for (NSString *old in local.allKeys) {
                    BOOL used=NO;
                    for (NSUInteger k=j+1;k<passes.count;k++) {
                        NSDictionary *later=passes[k];
                        if ([later[@"bind"] containsObject:old] || [later[@"width"] containsString:[old stringByAppendingString:@"."]] ||
                            [later[@"height"] containsString:[old stringByAppendingString:@"."]]) { used=YES; break; }
                    }
                    if (!used) [local removeObjectForKey:old];
                }
            }
        }
        if (light || sigmoid) {
            Texture from=shared[stage], next=allocTexture(from.width,from.height);
            if (!next || ![self encode:light ? @"fromLight" : @"fromSigmoid" from:@[from] to:@[next] pass:nil with:encoder]) return NO;
            shared[@"MAIN"]=next;
            [shared removeObjectForKey:stage];
        }
    }
    if (hdr) {
        if (_bands) _executedPasses++;
        return [self encode:@"restoreEDR" from:@[linear,shared[@"OUTPUT"]] to:@[output] pass:nil with:encoder];
    }
    return [self encode:@"resample" from:@[shared[@"OUTPUT"]] to:@[output] pass:nil with:encoder];
}

- (BOOL)encodeHDR:(Texture)input to:(Texture)output command:(id<MTLCommandBuffer>)command {
    return [self encodeInput:input chroma:nil to:output command:command hdr:YES];
}

- (BOOL)encodeVideo:(Texture)luma chroma:(Texture)chroma as:(SMPVVideo)video to:(Texture)output command:(id<MTLCommandBuffer>)command {
    _video=video;
    return chroma && [self encodeInput:luma chroma:chroma to:output command:command hdr:NO];
}

- (BOOL)render:(Texture)input to:(Texture)output {
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    if (![self encodeInput:input chroma:nil to:output command:cmd hdr:NO]) return NO;
    [cmd commit];
    [cmd waitUntilCompleted];
    _gpuMilliseconds=MAX(0.0,(cmd.GPUEndTime-cmd.GPUStartTime)*1000.0);
    _failure=cmd.error.localizedDescription;
    return cmd.status==MTLCommandBufferStatusCompleted;
}
@end
