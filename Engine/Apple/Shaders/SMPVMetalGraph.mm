#import "SMPVMetalGraph.h"
#import "PPCleaner.h"
#import "PPFollower.h"
#import "PPTruer.h"
#import <CommonCrypto/CommonDigest.h>
#import "ShaderReader.h"
#include "PPSizing.h"
#include "PPStrips.h"
#include "PPQuiet.h"
#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <vector>

using Texture = id<MTLTexture>;
using Pipeline = id<MTLComputePipelineState>;
typedef NSMutableDictionary<NSString *,Texture> TextureMap;
// An area of the film with what is around it, as far as there is a film.
struct Window { NSUInteger left, top, right, bottom; };
static Window window(const PPArea &a,NSUInteger grow,NSUInteger width,NSUInteger height) {
    return {a.x>grow ? a.x-grow : 0,a.y>grow ? a.y-grow : 0,MIN(width,a.x+a.width+grow),MIN(height,a.y+a.height+grow)};
}
// A group of threads can begin and end up to this many dots of the film beside the area that it is for.
static const NSUInteger Spare=16;
// How many rows further than the picture itself Anime4K's Restore looks: one for each of its layers that see their neighbours.
static const NSUInteger Beyond=8;
static NSString *const TooLarge=@"These shaders need more memory than there is";

// One step of a picture. All of them are worked out for the first picture of a size, and only repeated for those that follow.
struct Step {
    // What comes from outside is another texture for every picture.
    enum Outside { None, Luma, Chroma, Larger, Tint, Changes, Output };
    static const int Outsides=Output+1;
    struct Slot { Texture texture; Outside outside; };
    NSString *kernel;
    Pipeline state;
    std::vector<Slot> from, to;
    std::vector<id<MTLSamplerState>> samplers;
    id<MTLBuffer> numbers;                  // a network's weights, or the dots that go into one of another size
    NSUInteger offset;
    std::vector<uint8_t> about;
    MTLSize groups, threads;
    NSUInteger block[2], size[2];           // how many pixels a group covers, and how many there are
};
struct Plan { NSData *made; std::vector<Step> steps; NSUInteger passes; };

// Of a picture that is sized in one direction. The same as Line in metal-support.metal.
struct Line { int32_t taps; float held, scale[2], under; int32_t lit; float spare[2]; };
// How brightness and colour meet: Join and Meeting there.
struct Join { Line line; float mix[4], tint[2], step[2], begin[2]; float none[2]; };
struct Meeting { Join join; sizing::Strip light, tint; int32_t place, lit, none[2]; };
struct LitStrip { sizing::Strip line; float scale[2]; };
struct Stored { float across[4], down[4], film[2], by[2], scale[2], none[2]; };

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
    return @[@"resample",@"luminance",@"chrominance",@"combinePlanes",@"packEDR",@"restoreEDR",@"debandEDR",@"fromVideo",@"lumaPlane",@"chromaPlane",@"joinPlanes",@"bothPlanes",@"joinColours",@"joinTint",@"sizeAcross",@"sizeDown",@"lumaAcross",@"lumaDown",@"lumaDownLed",@"asStored",@"lightSmaller",@"litSmaller",@"sigSmaller",@"tintSmaller",@"smallerDown",@"smallerDownLed",@"toLight",@"fromLight",@"toSigmoid",@"fromSigmoid",@"shift"];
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
    BOOL _apart;                            // whether light and colour only meet in the last step, and colour keeps its size until then
    PPFollower *_follower;                  // not there when its shaders don't build, and then colour is as it was drawn
    PPTruer *_truer;                        // the same for light
    PPCleaner *_cleaner;                    // takes the haze away beside the lines of drawn films
    BOOL _crisp, _anime;                    // whether what a network enlarged is sized without softening it, and whether it is drawn anime
    SMPVVideo _video;
    struct { float rounds, limit, reach, frame; } _smooth;
    NSUInteger _formatKey;
    struct { float input[2], target[2], random; int frame; } _dimensions;   // what every shader can ask for
    std::vector<Step> _steps;
    NSData *_plannedFor;                    // everything that the steps depend on
    std::vector<Plan> _plans;               // from just before, because pictures with and without the neural engine take turns
    Texture _outside[Step::Outsides];
    NSMutableDictionary<NSString *,id<MTLBuffer>> *_lines;
    NSSet<NSString *> *_stages;
}

- (instancetype)initWithDevice:(id<MTLDevice>)device directory:(NSString *)directory {
    if (!(self=[super init])) return nil;
    _device=device;
    _dir=[directory copy];
    _sharper=1;
    _queue=[device newCommandQueue];
    MTLSamplerDescriptor *s=[MTLSamplerDescriptor new];
    s.minFilter=s.magFilter=MTLSamplerMinMagFilterLinear;
    s.sAddressMode=s.tAddressMode=MTLSamplerAddressModeClampToEdge;
    _sampler=[device newSamplerStateWithDescriptor:s];
    _pool=[NSMutableArray array];
    _samplers=[NSMapTable strongToStrongObjectsMapTable];
    _lines=[NSMutableDictionary dictionary];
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
// Seven steps for brightness and the same for colour (PPQuiet.h).
NSString * const SMPVQuietShader=@"Less noise";
static NSDictionary *quieter(void) {
    static NSDictionary *entry;
    static dispatch_once_t once;
    dispatch_once(&once,^{
        NSMutableArray *passes=[NSMutableArray array];
        NSArray *across=@[@32,@8,@8,@8], *down=@[@8,@32,@8,@8];
        for (NSString *hook in @[@"LUMA",@"CHROMA"]) {
            const BOOL tint=[hook isEqual:@"CHROMA"];
            NSString *end=tint ? @"Tint" : @"";
            NSNumber *parts=tint ? @4 : @2;
            NSString *wide=@"HOOKED.w 2 /", *high=@"HOOKED.h 2 /";
            [passes addObjectsFromArray:@[
                @{@"hook":hook,@"kernel":[@"quietAcross" stringByAppendingString:end],@"bind":@[@"HOOKED"],@"save":@"ROWS",@"components":parts,@"block":across,@"width":wide,@"height":high},
                @{@"hook":hook,@"kernel":[@"quietCells" stringByAppendingString:end],@"bind":@[@"ROWS"],@"save":@"CELLS",@"components":@2,@"width":@"64",@"height":@"36"},
                @{@"hook":hook,@"kernel":@"quietCurve",@"bind":@[@"CELLS"],@"save":@"CURVE",@"components":@1,@"width":@"8",@"height":@"1"},
                @{@"hook":hook,@"kernel":[@"quietShare" stringByAppendingString:end],@"bind":@[@"ROWS",@"CURVE"],@"save":@"SHARE",@"components":parts,@"block":down,@"width":wide,@"height":high},
                @{@"hook":hook,@"kernel":@"quietSpread",@"bind":@[@"SHARE"],@"save":@"SPREAD",@"components":parts,@"block":across,@"width":wide,@"height":high},
                @{@"hook":hook,@"kernel":@"quietSpreadDown",@"bind":@[@"SPREAD"],@"save":@"PART",@"components":parts,@"block":down,@"width":wide,@"height":high},
                @{@"hook":hook,@"kernel":[@"quietDone" stringByAppendingString:end],@"bind":@[@"PART",@"HOOKED"],@"components":tint ? @2 : @1}]];
        }
        entry=@{@"passes":passes};
    });
    return entry;
}
// The passes of a shader: the app's translation, or for the viewer's own files and edited copies the one made here.
- (NSDictionary *)entryFor:(NSString *)name {
    if ([name isEqual:SMPVQuietShader]) return quieter();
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
    if ([name isEqual:@"quiet"]) return @(quiet::Kernels);
    // The viewer's own are in a folder that has the first part of the kernel's name.
    NSString *folder=[name hasPrefix:@"own1x"] ? [ownFolder() stringByAppendingPathComponent:[name componentsSeparatedByString:@"_"][0]] : _dir;
    NSString *file=[folder stringByAppendingPathComponent:[name stringByAppendingPathExtension:@"metal"]];
    NSString *code=[NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:nil];
    return code && [name isEqual:@"../metal-support"] ? [@(sizing::StripKernels) stringByAppendingString:code] : code;
}

// The file that holds a kernel. Only the translated shaders have one each.
- (NSString *)fileFor:(NSString *)kernel {
    if ([helpers() containsObject:kernel]) return @"../metal-support";
    if ([kernel hasPrefix:@"quiet"]) return @"quiet";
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

// How far a layer looks to each side. Only for the kernels that can begin elsewhere than at the top left.
static const NSUInteger Everywhere=1000;
static NSUInteger reachOf(NSString *kernel) {
    for (NSString *layer in @[@"first_",@"layer_",@"enlarge_",@"join_"]) if ([kernel hasPrefix:layer]) return 1;
    if ([kernel hasPrefix:@"last_"] || [kernel hasPrefix:@"smpv_Anime4K_AutoDownscalePre"]) return 0;
    return [kernel hasPrefix:@"smpv_Anime4K_Clamp_Highlights"] ? 2 : Everywhere;
}
- (BOOL)prepare:(NSArray<NSString *> *)names {
    NSMutableArray *programs=[NSMutableArray array];
    NSMutableArray *kernels=[helpers() mutableCopy];
    _failure=nil;
    NSMutableArray<TextureMap *> *tables=[NSMutableArray array];
    NSMutableSet *stages=[NSMutableSet set];
    [_samplers removeAllObjects];
    BOOL planes=NO, colour=NO, halves=NO, crisp=NO, anime=NO, moves=NO, apart=YES;
    NSUInteger around=0, beside=0;
    float bands[3]={0,0,0};
    _networks=[NSMutableIndexSet indexSet];
    _restores=NSNotFound;
    const NSUInteger restores=[SMPVMetalGraph restoresIn:names];
    BOOL enlarged=NO;
    for (NSUInteger at=0;at<names.count;at++) {
        NSString *name=names[at];
        // Makes a picture smaller for the network that enlarges it once more. Without one after it only detail would be lost.
        if (enlarged && [name isEqual:@"Anime4K_AutoDownscalePre_x4.glsl"]) {
            BOOL more=NO;
            for (NSUInteger i=at+1;i<names.count;i++) more=more || [names[i] hasPrefix:@"Anime4K_Upscale"];
            if (!more) continue;
        }
        enlarged=enlarged || [name hasPrefix:@"Anime4K_Upscale"];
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
            anime=anime || [name containsString:@"Anime"];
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
            // This one looks at the film beside the networks, not after them.
            NSUInteger &far=[name isEqual:@"Anime4K_Clamp_Highlights.glsl"] ? beside : around;
            far+=reachOf(pass[@"kernel"]);
            if (pass[@"own"]) moves=YES;
            if ([@[@"LUMA",@"CHROMA",@"NATIVE"] containsObject:pass[@"hook"]]) planes=YES;
            if ([pass[@"hook"] isEqual:@"NATIVE"]) colour=YES;
            if ([pass[@"hook"] isEqual:@"CHROMA"]) halves=YES;
            if (![pass[@"hook"] isEqual:@"LUMA"] && ![name isEqual:SMPVQuietShader]) apart=NO;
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
    _planes=planes; _colour=colour; _halves=halves; _apart=apart; _crisp=crisp; _anime=anime; _moves=moves; _bands=bands[0]>0;
    _smooth={bands[0],bands[1],bands[2],0};
    // Reading the film's colour takes five dots to each side, and sizing five more.
    _reach=planes || moves || bands[0]>0 || !programs.count || around>=Everywhere ? NSNotFound : 10+MAX(around,beside);
    _programs=programs; _tables=tables;
    [_pool removeAllObjects];
    _bytes=0;
    _steps.clear(); _plans.clear(); _plannedFor=nil;
    // Here rather than with the first picture, because the first time it takes a moment.
    if (!_follower) _follower=[[PPFollower alloc] initWithDevice:_device met:YES];
    if (!_truer) _truer=[[PPTruer alloc] initWithDevice:_device met:YES];
    if (!_cleaner) _cleaner=[[PPCleaner alloc] initWithDevice:_device];
    return YES;
}

// A texture may be reused once no live hook references it. The passes run in order,
// and Metal tracks the reads and writes between them.
- (Texture)textureW:(NSUInteger)w h:(NSUInteger)h parts:(NSUInteger)parts live:(NSSet *)live {
    return [self textureW:w h:h format:parts==1 ? MTLPixelFormatR16Float : parts==2 ? MTLPixelFormatRG16Float : MTLPixelFormatRGBA16Float live:live];
}
- (Texture)textureW:(NSUInteger)w h:(NSUInteger)h format:(MTLPixelFormat)format live:(NSSet *)live {
    if (!w || !h || w>16384 || h>16384) return nil;
    for (Texture t in _pool) if (t.width==w && t.height==h && t.pixelFormat==format && ![live containsObject:t]) return t;
    NSUInteger bytes=w*h*(format==MTLPixelFormatRGBA16Float ? 8 : format==MTLPixelFormatRG16Float || format==MTLPixelFormatRG16Unorm ? 4 : 2);
    if (_bytes+bytes > MIN(512ULL<<20,NSProcessInfo.processInfo.physicalMemory/12)) return nil;
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
    d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    d.storageMode=MTLStorageModePrivate;
    Texture t=[_device newTextureWithDescriptor:d];
    if (t) { [_pool addObject:t]; _bytes+=bytes; }
    return t;
}

// Adds a step. It is drawn when all of them are known.
- (BOOL)encode:(NSString *)kernel from:(NSArray<Texture> *)textures to:(NSArray<Texture> *)results pass:(NSDictionary *)pass {
    Pipeline state=_states[kernel];
    if (!state || !results.count || textures.count>16) return NO;
    NSArray *block=pass[@"block"];
    // How many pixels a group covers in each direction, and how many threads that takes.
    NSUInteger x=8, y=8, tx=8, ty=8;
    if (block) { x=[block[0] unsignedIntegerValue]; y=[block[1] unsignedIntegerValue]; tx=[block[2] unsignedIntegerValue]; ty=[block[3] unsignedIntegerValue]; }
    else if (pass[@"step"]) x=y=8*[pass[@"step"] unsignedIntegerValue];
    if (!x || !y || tx*ty>state.maxTotalThreadsPerThreadgroup) return NO;
    // Clamp_Highlights reads its picture between the dots, just as AutoDownscalePre does, so it can take the large one itself.
    if ([kernel isEqual:@"smpv_Anime4K_Clamp_Highlights_2"] && !_moves && !_steps.empty()) {
        const Step &before=_steps.back();
        Texture large=before.from[0].texture, small=before.to[0].texture;
        if ([before.kernel hasPrefix:@"smpv_Anime4K_AutoDownscalePre"] && large && small==textures[0] && large!=results[0] && small.width==results[0].width && small.height==results[0].height) {
            textures=@[large,textures[1]];
            _steps.pop_back();
        }
    }
    Step step={};
    step.kernel=kernel; step.state=state;
    auto tell=[&](const void *bytes,size_t length) { const uint8_t *from=(const uint8_t *)bytes; step.about.assign(from,from+length); };
    if ([@[@"fromVideo",@"lumaPlane",@"chromaPlane",@"joinPlanes",@"bothPlanes"] containsObject:kernel]) tell(&_video,sizeof(_video));
    if ([kernel isEqual:@"shift"]) {
        const float by[]={[pass[@"shift"][0] floatValue],[pass[@"shift"][1] floatValue]};
        tell(by,sizeof(by));
    }
    if ([kernel isEqual:@"joinColours"]) {
        const uint32_t place[]={(uint32_t)_larger.margin,(uint32_t)_larger.rows,(uint32_t)_larger.from,(uint32_t)_larger.above};
        tell(place,sizeof(place));
    }
    if ([kernel isEqual:@"joinTint"]) {
        const struct { uint32_t rows, none; float film[2]; } tint={(uint32_t)_larger.tintRows,0,{_video.c[0],_video.c[1]}};
        tell(&tint,sizeof(tint));
    }
    if (NSData *about=pass[@"about"]) tell(about.bytes,about.length);
    if (pass[@"weights"]) { step.numbers=_weights; step.offset=[pass[@"weights"] unsignedIntegerValue]; }
    if (pass[@"line"]) step.numbers=pass[@"line"];
    for (Texture t in textures) {
        step.from.push_back([self slotOf:t]);
        step.samplers.push_back([_samplers objectForKey:t] ?: _sampler);
    }
    for (Texture t in results) step.to.push_back([self slotOf:t]);
    const NSUInteger rows=pass[@"limit"] ? MIN(results[0].height,[pass[@"limit"] unsignedIntegerValue]) : results[0].height;
    step.groups=MTLSizeMake((results[0].width+x-1)/x,(rows+y-1)/y,1);
    step.threads=MTLSizeMake(tx,ty,1);
    step.block[0]=x; step.block[1]=y; step.size[0]=results[0].width; step.size[1]=results[0].height;
    _steps.push_back(step);
    return YES;
}
- (Step::Slot)slotOf:(Texture)texture {
    for (int i=Step::Luma;i<=Step::Output;i++) if (_outside[i]==texture) return {nil,(Step::Outside)i};
    return {texture,Step::None};
}
- (void)draw:(id<MTLComputeCommandEncoder>)e areas:(NSData *)areas width:(NSUInteger)width height:(NSUInteger)height {
    const uint32_t beginning[]={0,0};
    [e setBytes:beginning length:sizeof(beginning) atIndex:4];
    const PPArea *all=(const PPArea *)areas.bytes;
    double work=0, done=0;
    // What a kernel doesn't ask for stays where it is until one does.
    [e setBytes:&_dimensions length:sizeof(_dimensions) atIndex:0];
    [e setBytes:&_smooth length:sizeof(_smooth) atIndex:3];
    for (const Step &step:_steps) {
        [e setComputePipelineState:step.state];
        if (!step.about.empty()) [e setBytes:step.about.data() length:step.about.size() atIndex:2];
        if (step.numbers) [e setBuffer:step.numbers offset:step.offset atIndex:1];
        for (size_t i=0;i<step.from.size();i++) {
            [e setTexture:step.from[i].outside ? _outside[step.from[i].outside] : step.from[i].texture atIndex:i];
            [e setSamplerState:step.samplers[i] atIndex:i];
        }
        for (size_t i=0;i<step.to.size();i++) [e setTexture:step.to[i].outside ? _outside[step.to[i].outside] : step.to[i].texture atIndex:16+i];
        // A layer's work goes with how many textures it reads for how many that it fills.
        const double each=(double)(step.from.size()*step.to.size()*step.threads.width*step.threads.height);
        work+=each*step.groups.width*step.groups.height;
        if (!areas) { [e dispatchThreadgroups:step.groups threadsPerThreadgroup:step.threads]; continue; }
        // What a change reaches is drawn new, and for that the steps before have to be right as far again. Beyond that they are left with
        // whatever was there, and what comes from it never gets as far as the picture.
        const NSUInteger grow=step.to[0].outside==Step::Output ? _reach : _reach*2+Spare;
        for (NSUInteger i=0;i<areas.length/sizeof(PPArea);i++) {
            const Window w=window(all[i],grow,width,height);
            const NSUInteger left=w.left*step.size[0]/width/step.block[0], top=w.top*step.size[1]/height/step.block[1],
                right=MIN(step.groups.width,(w.right*step.size[0]+width*step.block[0]-1)/(width*step.block[0])), bottom=MIN(step.groups.height,(w.bottom*step.size[1]+height*step.block[1]-1)/(height*step.block[1]));
            if (right<=left || bottom<=top) continue;
            const uint32_t start[]={(uint32_t)(left*step.threads.width),(uint32_t)(top*step.threads.height)};
            [e setBytes:start length:sizeof(start) atIndex:4];
            [e dispatchThreadgroups:MTLSizeMake(right-left,bottom-top,1) threadsPerThreadgroup:step.threads];
            done+=each*(right-left)*(bottom-top);
        }
    }
    _part=areas && work>0 ? MAX(.001,done/work) : 1;
}

- (BOOL)encodeInput:(Texture)input chroma:(Texture)chroma to:(Texture)output command:(id<MTLCommandBuffer>)cmd hdr:(BOOL)hdr {
    _gpuMilliseconds=0;
    _failure=nil;
    if (!input || !output || !_programs || !cmd) return NO;
    _dimensions={{(float)input.width,(float)input.height},{(float)output.width,(float)output.height},arc4random()/(float)UINT32_MAX,_dimensions.frame+1};
    _smooth.frame=fmod(_smooth.frame+1,64);
    Texture shown=nil, between=nil;
    _followed=NO;
    const BOOL can=_follows && !_areas && chroma.width*2<=input.width+1 && chroma.height*2<=input.height+1 && chroma && !hdr && !_bypass && output.pixelFormat==MTLPixelFormatRGBA16Float;
    // Where the network for anime made light, colour goes after it in the step in which the two meet, at any size. That needs no second picture as large as
    // the screen, which is 66 MB in 4K. With shaders for colour or for the whole picture they meet before that, and it is as for other films.
    Texture changes=can && _apart && _drawn && _larger.leads && _larger.luma && !_larger.tint && !_larger.rows && input.width<=output.width && input.height<=output.height ? [_follower changesFor:chroma] : nil;
    // Beside lines this crisp the film's own colour shows as haze. What is drawn and led from here on is without it.
    Texture hazy=changes && _larger.width==input.width*2 && _larger.height==input.height*2 ? chroma : nil;
    if (Texture clean=hazy ? [_cleaner placeFor:chroma] : nil) chroma=clean; else hazy=nil;
    // Otherwise it follows light once the picture has its size (up to 2.5x, matching PPFollower's Larger table), so what is drawn here first goes
    // elsewhere. Compression cleanup runs at any resized scale below 5K. Without room for either it stays as it is.
    if (can && !changes) {
        if (input.width>.39*output.width && input.height>.39*output.height) {
            _follower.sharper=_sharper; _follower.drawn=_drawn;
            Texture before=[_follower placeFor:output.width height:output.height film:chroma];
            if (before) { shown=output; output=before; }
        }
        // Before that, light loses what compression left behind. Drawn films don't gain by it, and it would take the grain of a viewer's own shader.
        // Neither does a film that has as many dots as the screen, and a screen of 5K would take 230 MB for it.
        const BOOL cleans=!_drawn && !_moves && (input.width!=output.width || input.height!=output.height) && output.width*output.height<9e6;
        if (Texture first=cleans ? [_truer placeFor:output.width height:output.height] : nil) { between=output; output=first; }
    }
    // Drawing may change what the video says about its colour, which is about what a network makes of it.
    const SMPVVideo own=_video;
    Texture __unsafe_unretained const all[Step::Outsides]={nil,input,chroma,_larger.luma,_larger.tint,changes,output};
    for (int i=0;i<Step::Outsides;i++) _outside[i]=all[i];
    NSMutableData *now=[NSMutableData dataWithBytes:&_video length:sizeof(_video)];
    auto add=[&](std::initializer_list<double> values) { [now appendBytes:values.begin() length:values.size()*sizeof(double)]; };
    for (Texture t:all) add({(double)t.width,(double)t.height,(double)t.pixelFormat});
    add({(double)_larger.width,(double)_larger.height,_larger.scale,_larger.offset,(double)_larger.rows,(double)_larger.margin,(double)_larger.from,(double)_larger.above,(double)_larger.tintRows,
        (double)hdr,(double)_bypass,(double)_waitsForLarger});
    if (![now isEqual:_plannedFor]) {
        if (_plannedFor) _plans.insert(_plans.begin(),Plan{_plannedFor,std::move(_steps),_executedPasses});
        _steps.clear(); _plannedFor=nil; _executedPasses=0;
        const auto known=std::find_if(_plans.begin(),_plans.end(),[&](const Plan &p) { return [p.made isEqual:now]; });
        if (known!=_plans.end()) {
            _steps=std::move(known->steps); _plannedFor=known->made; _executedPasses=known->passes;
            _plans.erase(known);
        } else {
            const SMPVVideo given=_video;
            if ([self planInput:input chroma:chroma to:output hdr:hdr]) _plannedFor=now;
            _video=given;
        }
        if (_plans.size()>2) _plans.resize(2);
    }
    // Each dot of the film becomes at least one of the picture, or changes would reach further.
    NSData *areas=chroma && _reach!=NSNotFound && !_bypass && output.width>=input.width && output.height>=input.height ? _areas : nil;
    id<MTLComputeCommandEncoder> encoder=_plannedFor ? [cmd computeCommandEncoder] : nil;
    if (encoder) {
        const double step[]={input.width/(double)output.width,input.height/(double)output.height};
        const PPFollowed film={input,chroma,{step[0],step[1]},{own.place[0],own.place[1]},{own.y[0]*876,own.c[0]*896},step[0]<1 || step[1]<1};
        // How colour goes along with light is learned from the film as it is, where the two are equally soft.
        PPFollowed learned=film;
        if (hazy) learned.colour=hazy;
        if (changes) [_follower findChanges:learned on:encoder];
        if (hazy) {
            const float given[2]={(float)_larger.scale,(float)_larger.offset};
            [_cleaner clean:hazy into:chroma light:_larger.luma given:given changes:changes size:MTLSizeMake(input.width,input.height,1) range:own.c place:own.place noise:_larger.noise on:encoder];
        }
        [self draw:encoder areas:areas width:input.width height:input.height];
        if (between) [_truer cleanInto:between strength:(input.width<between.width ? 1 : .6)*PPTruerShare(_sharper,3) mix:own.mix on:encoder];
        if (shown) [_follower followInto:shown mix:own.mix film:film on:encoder];
        _followed=shown || changes;
        [encoder endEncoding];
    }
    for (auto &t:_outside) t=nil;
    return encoder!=nil;
}

// For every column or row of a picture that is made larger or smaller: where the dots begin that go into it, the ones it stays between,
// and how much each of them counts. Lanczos to enlarge, and to reduce one of three, wide enough to take in every dot:
// - Whole: a film that has more dots than the screen, such as 4K. PPSizing.h says why.
// - Lit: the same for its brightness while that is light.
// - Crisp: what a network made twice as large has no finer detail than the film, so Mitchell would only soften it. Kaiser's window of
//   three dots comes closest, up to 0.13 dB closer than Catmull-Rom.
// - Soft: Mitchell, for networks that sharpen as well.
// - Plain: Catmull-Rom. Beside the original, a film that gets smaller is about as Apple shows it with this.
typedef NS_ENUM(int,Way) { Soft, Crisp, Whole, Lit, Plain };
static double share(double x,bool enlarging,Way way,double reach) {
    x=fabs(x);
    if (way==Whole && !enlarging) return sizing::fitted(x,reach);
    if ((way==Crisp || way==Lit) && !enlarging) return sizing::kaiser(x,reach);
    if (enlarging) {
        if (x<1e-4) return 1;
        if (x>=3) return 0;
        x*=M_PI;
        return 3*sin(x)*sin(x/3)/(x*x);
    }
    if (way==Plain) return x<1 ? (1.5*x-2.5)*x*x+1 : x<2 ? ((-.5*x+2.5)*x-4)*x+2 : 0;
    if (x<1) return ((7*x-12)*x*x+16./3)/6;
    return x<2 ? (((-7./3*x+12)*x-20)*x+32./3)/6 : 0;
}
// How much is taken back of what would leave halos.
static float held(bool enlarging,Way way) { return enlarging ? sizing::LargerHeld : way==Whole || way==Lit || way==Crisp ? sizing::Held : 0; }
- (id<MTLBuffer>)lineFrom:(NSUInteger)length to:(NSUInteger)size way:(Way)way taps:(int *)taps {
    const double ratio=size/(double)length;
    const bool enlarging=ratio>1, same=size==length;
    const double stretch=enlarging ? 1 : 1/ratio, reach=same ? 0 : fmin(enlarging ? 3. : (way==Whole ? sizing::Reach : way==Lit ? sizing::LightReach : way==Crisp ? 3 : 2)*stretch,sizing::Most);
    *taps=(int)MIN((NSUInteger)(same ? 1 : enlarging ? 6 : (int)floor(2*reach)+1),length);
    NSString *key=[NSString stringWithFormat:@"%lu %lu %d",(unsigned long)length,(unsigned long)size,(int)way];
    if (_lines[key]) return _lines[key];
    const int row=*taps+3, last=(int)length-1;
    std::vector<float> numbers(size*row);
    std::vector<double> parts(*taps);
    for (NSUInteger at=0;at<size;at++) {
        const double centre=(at+.5)/ratio-.5;
        const int from=enlarging ? (int)floor(centre)-2 : (int)ceil(centre-reach);
        // Beyond the picture its edge goes on, so that counts more often.
        const int start=MIN(MAX(from,0),last+1-*taps);
        std::fill(parts.begin(),parts.end(),0);
        double total=0;
        for (int i=from;i<from+(same ? 1 : enlarging ? 6 : *taps);i++) {
            const double w=same ? 1 : fabs(i-centre)>reach ? 0 : share((i-centre)/stretch,enlarging,way,reach/stretch);
            parts[MIN(MAX(i,0),last)-start]+=w; total+=w;
        }
        float *own=&numbers[at*row];
        // Between which dots the result has to stay. Of a film that gets smaller, cover the main lobe so strong downscales don't clamp fine detail.
        const int more=!enlarging && (way==Whole || way==Lit || way==Crisp) ? std::max(1,(int)ceil(.5*stretch)) : 0;
        const int32_t places[]={start,MIN(MAX((int)floor(centre+sizing::Hair)-more,0),last),MIN(MAX((int)ceil(centre-sizing::Hair)+more,0),last)};
        memcpy(own,places,sizeof(places));
        for (int i=0;i<*taps;i++) own[3+i]=(float)(parts[i]/total);
    }
    if (_lines.count>16) [_lines removeAllObjects];
    return _lines[key]=[_device newBufferWithBytes:numbers.data() length:numbers.size()*sizeof(float) options:MTLResourceStorageModeShared];
}

- (BOOL)planInput:(Texture)input chroma:(Texture)chroma to:(Texture)output hdr:(BOOL)hdr {
    NSUInteger key=(input.width<<48)^(input.height<<32)^(output.width<<16)^output.height;
    if (_formatKey!=key) { [_pool removeAllObjects]; _plans.clear(); _bytes=0; _formatKey=key; }
    Texture linear=input;
    if (hdr) {
        if (input.pixelFormat!=MTLPixelFormatRGBA16Float || output.pixelFormat!=MTLPixelFormatRGBA16Float) return NO;
        input=[self textureW:linear.width h:linear.height parts:4 live:nil];
        if (!input) { _failure=TooLarge; return NO; }
        if (![self encode:_bands ? @"debandEDR" : @"packEDR" from:@[linear] to:@[input] pass:nil]) return NO;
    }
    NSArray *programs=_bypass ? @[] : _programs;
    // The shaders that ask for brightness or colour by themselves get the film's own.
    // Once enlarged elsewhere it is brightness that comes in, so the colour has to join it.
    SMPVLarger *whole=_larger.rows ? _larger : nil, *bright=whole || _bypass ? nil : _larger;
    const BOOL planes=programs.count && _planes, own=chroma && !_bypass && (planes || _bands || bright);
    // Colour from the same network, as large as the film and with its dots in the same places. A shader for colour wants the film's own.
    Texture made=nil;
    if (chroma && bright.tint && !_colour && ![_stages containsObject:@"CHROMA"]) {
        made=[self textureW:input.width h:input.height parts:2 live:nil];
        if (!made) { _failure=TooLarge; return NO; }
        if (![self encode:@"joinTint" from:@[bright.tint,chroma] to:@[made] pass:@{@"step":@2}]) return NO;
        // The network was taught with colour on the left dot and between two rows. Where the film has it elsewhere, what comes out lies a quarter of a dot aside.
        _video.place[0]=.25f+.5f*_video.place[0];
        _video.place[1]=.125f+.5f*_video.place[1];
    }
    if (chroma) {
        BOOL active=NO;
        for (NSUInteger i=0;i<programs.count && !active;i++) active=!((bright || _waitsForLarger) && [_networks containsIndex:i]);
        if (!active && !whole && (_bypass || !_bands)) return [self sizeLuma:bright.luma ?: input chroma:made ?: chroma to:output bright:bright film:input];
    }
    if (chroma && !own) {
        Texture rgb=[self textureW:input.width h:input.height parts:4 live:nil];
        if (!rgb) { _failure=TooLarge; return NO; }
        if (![self encode:@"fromVideo" from:@[input,chroma] to:@[rgb] pass:@{@"step":@2}]) return NO;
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
        Texture y=allocTexture(bright ? bright.width : seen.width,bright ? bright.height : seen.height,1,made ? @[made] : nil);
        const SMPVVideo film=_video;
        if (bright) { _video.y[0]=bright.scale; _video.y[1]=bright.offset; }
        const BOOL done=y && [self encode:@"lumaPlane" from:@[seen] to:@[y] pass:nil];
        _video=film;
        if (!done) return NO;
        shared[@"LUMA"]=y;
        Texture uv=made ?: allocTexture(chroma.width,chroma.height,2);
        if (!uv || (!made && ![self encode:@"chromaPlane" from:@[chroma] to:@[uv] pass:nil])) return NO;
        shared[@"CHROMA"]=uv;
    } else if (planes) {
        Texture y=allocTexture(input.width,input.height,1);
        if (!y || ![self encode:@"luminance" from:@[input] to:@[y] pass:nil]) return NO;
        shared[@"LUMA"]=y;
        // This colour is as large as the film already. Only the shaders that enlarge colour want it as it was before.
        Texture uv=_halves || colours ? allocTexture((input.width+1)/2,(input.height+1)/2,2) : allocTexture(input.width,input.height,2);
        if (!uv || ![self encode:@"chrominance" from:@[input] to:@[uv] pass:nil]) return NO;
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
            if (!y || ![self encode:@"lumaPlane" from:@[input] to:@[y] pass:nil]) return NO;
        }
        Texture both=allocTexture(input.width,input.height,4,@[y]);
        if (!both || ![self encode:@"bothPlanes" from:@[y,shared[@"CHROMA"]] to:@[both] pass:nil]) return NO;
        shared[@"NATIVE"]=both;
    }
    // Where nothing wants the picture in one before it has its size, brightness gets it alone, which is much less to do.
    const BOOL apart=own && ![_stages intersectsSet:[NSSet setWithArray:@[@"MAIN",@"LINEAR",@"SIGMOID",@"PREKERNEL",@"POSTKERNEL",@"SCALED",@"OUTPUT"]]];
    for (NSString *stage in @[@"NATIVE",@"LUMA",@"CHROMA",@"MAIN",@"LINEAR",@"SIGMOID",@"PREKERNEL",@"POSTKERNEL",@"SCALED",@"OUTPUT"]) {
        const BOOL light=[stage isEqual:@"LINEAR"], sigmoid=[stage isEqual:@"SIGMOID"];
        if ((light || sigmoid) && (_bypass || ![_stages containsObject:stage])) continue;
        if ([stage isEqual:@"NATIVE"] && !colours) continue;
        if ([stage isEqual:@"LUMA"]) shared[@"NATIVE"]=film;
        if (apart && [stage isEqual:@"MAIN"]) return [self sizeLuma:shared[@"LUMA"] chroma:shared[@"CHROMA"] to:output bright:nil film:input];
        if ([stage isEqual:@"MAIN"] && (planes || own)) {
            Texture y=shared[@"LUMA"];
            Texture rgb=allocTexture(y.width,y.height);
            if (!rgb || ![self encode:own ? @"joinPlanes" : @"combinePlanes" from:own ? @[y,shared[@"CHROMA"],input] : @[y,shared[@"CHROMA"]] to:@[rgb] pass:nil]) return NO;
            shared[@"MAIN"]=rgb;
            [shared removeObjectsForKeys:@[@"LUMA",@"CHROMA"]];
            _video=place;
        } else if (light || sigmoid) {
            // For shaders that want to work with light instead of the film's own values, and back again below.
            Texture from=shared[@"MAIN"], next=allocTexture(from.width,from.height);
            if (!next || ![self encode:light ? @"toLight" : @"toSigmoid" from:@[from] to:@[next] pass:nil]) return NO;
            shared[stage]=next;
        } else if ([stage isEqual:@"PREKERNEL"]) shared[stage]=shared[@"MAIN"];
        else if ([stage isEqual:@"POSTKERNEL"]) {
            Texture sized=shared[@"PREKERNEL"];
            const Way base=sized.width<=input.width ? (_bypass ? Plain : Whole) : _crisp && !_bypass ? Crisp : Soft;
            const BOOL downW=sized.width>output.width, downH=sized.height>output.height, lit=!hdr && base==Whole;
            auto one=[&](NSString *kernel,NSUInteger from,NSUInteger to,Texture next,int litMode) -> BOOL {
                const Way way=litMode ? Lit : base;
                Line line={0,held(to>from,way),{1,0},litMode ? 1.f : 0.f,litMode,{0,0}};
                id<MTLBuffer> numbers=[self lineFrom:from to:to way:way taps:&line.taps];
                return next && numbers && [self encode:kernel from:@[sized] to:@[next] pass:@{@"line":numbers,@"about":[NSData dataWithBytes:&line length:sizeof(line)]}];
            };
            if (sized.width!=output.width) {
                Texture next=allocTexture(output.width,sized.height);
                const int mode=lit && downW ? (downH ? 1 : 3) : 0;
                if (!one(@"sizeAcross",sized.width,output.width,next,mode)) return NO;
                sized=shared[stage]=next;
            }
            if (sized.height!=output.height) {
                Texture next=allocTexture(output.width,output.height);
                const int mode=lit && downH ? (downW ? 2 : 3) : 0;
                if (!one(@"sizeDown",sized.height,output.height,next,mode)) return NO;
                sized=next;
            }
            shared[stage]=sized;
        } else if ([stage isEqual:@"SCALED"]) shared[stage]=shared[@"POSTKERNEL"];
        else if ([stage isEqual:@"OUTPUT"]) shared[stage]=shared[@"SCALED"];
        if (!shared[stage]) continue;
        for (NSUInteger i=0;i<programs.count;i++) {
            if ((bright || _waitsForLarger) && [_networks containsIndex:i]) continue;
            // Restored elsewhere, it is still as large as the film. The shader after it enlarges it.
            const BOOL part=i==_restores && whole.from && [stage isEqual:@"MAIN"];
            if ((whole || _waitsForLarger) && i==_restores && !part) {
                if (!whole || ![stage isEqual:@"MAIN"]) continue;
                Texture joined=allocTexture(whole.width,whole.height);
                if (!joined || ![self encode:@"joinColours" from:@[whole.luma] to:@[joined] pass:nil]) return NO;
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
                if (part) {
                    // Each layer sees one row further down than the one after it. What is wrong below that never gets up to the rows that count.
                    NSMutableDictionary *rows=[p mutableCopy];
                    rows[@"limit"]=@(whole.from+Beyond);
                    p=rows;
                }
                if (![self encode:p[@"kernel"] from:bindings to:results pass:p]) return NO;
                _executedPasses++;
                if (p[@"shift"]) {
                    // Its result sits a little beside the film, and says by how much.
                    Texture moved=allocTexture(results[0].width,results[0].height,parts,results);
                    if (!moved || ![self encode:@"shift" from:results to:@[moved] pass:p]) return NO;
                    results=[@[moved] mutableCopy];
                }
                [names enumerateObjectsUsingBlock:^(NSString *name,NSUInteger k,BOOL *stop) {
                    if ([name isEqual:stage]) shared[stage]=results[k];
                    else if ([name isEqual:@"CHROMA"]) {
                        // Now as large as the film, and in the same places. One that is as large as before is where it was.
                        const Texture before=shared[name];
                        shared[name]=results[k];
                        if (results[k].width!=before.width) self->_video.place[0]=self->_video.place[1]=.25;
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
            // The rest of the picture comes from the neural engine and joins what the shader drew.
            if (part && ![self encode:@"joinColours" from:@[whole.luma] to:@[shared[stage]] pass:nil]) return NO;
        }
        if (light || sigmoid) {
            Texture from=shared[stage], next=allocTexture(from.width,from.height);
            if (!next || ![self encode:light ? @"fromLight" : @"fromSigmoid" from:@[from] to:@[next] pass:nil]) return NO;
            shared[@"MAIN"]=next;
            [shared removeObjectForKey:stage];
        }
    }
    if (hdr) {
        if (_bands) _executedPasses++;
        return [self encode:@"restoreEDR" from:@[linear,shared[@"OUTPUT"]] to:@[output] pass:nil];
    }
    // The last step can draw where the picture is wanted. How see-through a shader leaves it doesn't matter to anyone.
    Texture drawn=shared[@"OUTPUT"];
    if (!_steps.empty() && _steps.back().to.size()==1 && _steps.back().to[0].texture==drawn && drawn.width==output.width && drawn.height==output.height &&
        drawn.pixelFormat==output.pixelFormat) { _steps.back().to[0]=[self slotOf:output]; return YES; }
    return [self encode:@"resample" from:@[drawn] to:@[output] pass:nil];
}

// Brightness and colour go to the size of the screen by themselves and meet there. The brightness may be the film's own, or
// what something else made of it, and so may the colour.
- (BOOL)sizeLuma:(Texture)luma chroma:(Texture)chroma to:(Texture)output bright:(SMPVLarger *)bright film:(Texture)film {
    const NSUInteger w=bright ? bright.width : luma.width, h=bright ? bright.height : luma.height;
    const Way way=w<=film.width ? (_bypass ? Plain : Whole) : _crisp && !_bypass ? Crisp : Soft;
    const float *own=_video.y, one[]={1,0}, given[]={bright.scale,bright.offset}, *light=bright ? given : luma==_outside[Step::Luma] ? own : one;
    // What light loses where it is stored as colour is, colour lost as well. It is found in the very light that is sized below, whatever shaders made of that,
    // or the two wouldn't agree. A viewer's shader for light may make colour larger too, and then it is left as it is.
    NSArray<Texture> *led=@[];
    const Texture changes=_outside[Step::Changes], colour=_outside[Step::Chroma];
    if (changes && chroma.width==colour.width && chroma.height==colour.height) {
        Stored how={{},{},{(float)film.width,(float)film.height},{(float)(w/(double)luma.width/film.width),(float)(h/(double)luma.height/film.height)},{light[0],light[1]},{}};
        for (int side=0;side<2;side++) {
            // The same as in PPFollower.mm: colour that lies on a dot of light was made from those on both sides as well, and colour between two of them from these.
            float *share=side ? how.down : how.across;
            const bool amid=_video.place[side]>.1;
            share[0]=amid ? 0 : .25f; share[1]=.5f; share[2]=amid ? .5f : .25f;
        }
        Texture stored=[self textureW:chroma.width h:chroma.height format:MTLPixelFormatR16Unorm live:[NSSet setWithObjects:luma,chroma,nil]];
        if (stored && [self encode:@"asStored" from:@[luma] to:@[stored] pass:@{@"about":[NSData dataWithBytes:&how length:sizeof(how)]}]) led=@[stored,changes];
    }
    if ((output.width<w && output.height<h) || (output.width>w && output.height>h))
        return [self sizeSmaller:luma chroma:chroma to:output from:MTLSizeMake(w,h,1) way:way light:light film:film led:led];
    if (w!=output.width) {
        Texture next=[self textureW:output.width h:h parts:1 live:[NSSet setWithObjects:luma,chroma,nil]];
        if (!next) { _failure=TooLarge; return NO; }
        const BOOL lit=way==Whole && output.width<w;
        const Way axisWay=lit ? Lit : way;
        Line line={0,held(output.width>w,axisWay),{light[0],light[1]},lit ? 1.f : 0.f,lit ? 3 : 0,{0,0}};
        id<MTLBuffer> numbers=[self lineFrom:w to:output.width way:axisWay taps:&line.taps];
        if (!numbers || ![self encode:@"lumaAcross" from:@[luma] to:@[next] pass:@{@"line":numbers,@"about":[NSData dataWithBytes:&line length:sizeof(line)]}]) return NO;
        luma=next; light=one;
    }
    Join join=[self join:chroma to:output film:film];
    const BOOL litDown=way==Whole && output.height<h;
    const Way downWay=litDown ? Lit : way;
    join.line={0,held(output.height>h,downWay),{light[0],light[1]},litDown ? 1.f : 0.f,litDown ? 3 : 0,{0,0}};
    id<MTLBuffer> numbers=[self lineFrom:h to:output.height way:downWay taps:&join.line.taps];
    return numbers && [self encode:led.count ? @"lumaDownLed" : @"lumaDown" from:[@[luma,chroma] arrayByAddingObjectsFromArray:led] to:@[output] pass:@{@"line":numbers,@"about":[NSData dataWithBytes:&join length:sizeof(join)]}];
}
- (Join)join:(Texture)chroma to:(Texture)output film:(Texture)film {
    Join join={{},{},{1,-.5}};
    memcpy(join.mix,_video.mix,sizeof(join.mix));
    if (chroma==_outside[Step::Chroma]) memcpy(join.tint,_video.c,sizeof(join.tint));
    // From dots of the screen to those of the film, and on to those of its colour, which begins where the film says.
    const double films[]={(double)film.width,(double)film.height}, screens[]={(double)output.width,(double)output.height}, colours[]={(double)chroma.width,(double)chroma.height};
    for (int i=0;i<2;i++) {
        const double by=films[i]/screens[i], grown=colours[i]/floor((films[i]+1)/2);
        join.step[i]=(float)(by/2*grown);
        join.begin[i]=(float)(((by/2-.5)/2-_video.place[i]+.5)*grown-.5);
    }
    return join;
}
// The same for one that changes size both ways, which is what a 4K film, an enlarged film, or a network's picture does.
- (BOOL)sizeSmaller:(Texture)luma chroma:(Texture)chroma to:(Texture)output from:(MTLSize)size way:(Way)way light:(const float *)light film:(Texture)film led:(NSArray<Texture> *)led {
    const int wide=(int)output.width, high=(int)output.height;
    const BOOL shrinks=output.width<size.width && output.height<size.height;
    const BOOL grows=output.width>size.width && output.height>size.height;
    // Live-action 2x networks shrink in linear light like 4K films; drawn anime keeps gamma so PPKeeper's calibrated ink lines hold their weight.
    const BOOL lit=shrinks && (way==Whole || (way==Crisp && !_anime && !_drawn && !_larger.leads));
    // Sigmoidized light for meaningful enlargements (>= 1.25x): sharper edges and text without halos.
    const BOOL sig=grows && output.width*4>=size.width*5 && output.height*4>=size.height*5;
    if (lit) way=Lit;
    Meeting meeting={[self join:chroma to:output film:film]};
    const Join &join=meeting.join;
    // Each thread makes four dots in two lines. Where only a part of the picture may be drawn the groups have to stay as small as others are.
    const BOOL large=output.width<film.width || output.height<film.height;
    NSArray *across=large ? @[@64,@16,@16,@8] : @[@32,@8,@8,@4], *down=large ? @[@32,@32,@16,@8] : @[@16,@16,@8,@4];
    auto table=[&](const float *numbers,int taps,int count,sizing::Strip &strip,float hold) { strip.held=hold; return sizing::strips(numbers,taps,count,strip); };
    auto buffer=[&](const std::vector<int16_t> &numbers) { return [self->_device newBufferWithBytes:numbers.data() length:numbers.size()*sizeof(int16_t) options:MTLResourceStorageModeShared]; };
    auto about=[](const auto &what) { return [NSData dataWithBytes:&what length:sizeof(what)]; };
    int taps=0;
    id<MTLBuffer> first=[self lineFrom:size.width to:output.width way:way taps:&taps];
    sizing::Strip strip;
    if (lit) strip.under=meeting.light.under=1;
    else if (!sig) { strip.scale=light[0]; strip.offset=light[1]; }
    first=first ? buffer(table((const float *)first.contents,taps,wide,strip,held(output.width>size.width,way))) : nil;
    const BOOL floated=lit || sig;
    Texture next=[self textureW:output.width h:size.height format:floated ? MTLPixelFormatR16Float : MTLPixelFormatR16Unorm live:[NSSet setWithObjects:luma,chroma,nil]];
    if (!next || !first) { _failure=TooLarge; return NO; }
    if (![self encode:lit ? @"litSmaller" : sig ? @"sigSmaller" : @"lightSmaller" from:@[luma] to:@[next]
                 pass:@{@"line":first,@"about":floated ? about(LitStrip{strip,{light[0],light[1]}}) : about(strip),@"block":across}]) return NO;
    id<MTLBuffer> second=[self lineFrom:size.height to:output.height way:way taps:&taps];
    if (!second) { _failure=TooLarge; return NO; }
    std::vector<int16_t> numbers=table((const float *)second.contents,taps,high,meeting.light,held(output.height>size.height,way));
    // Back from sixteen bits (Room and Below in PPStrips.h).
    meeting.tint.scale=2; meeting.tint.offset=-.5;
    if (lit) meeting.lit=1; else if (sig) meeting.lit=2; else { meeting.light.scale=2; meeting.light.offset=-.5; }
    // Colour gets its own strip passes whenever it isn't paired with anime's Catmull-Rom led path (where chroma and stored light must share the same
    // curve): Lanczos 3 with anti-ringing beats Catmull-Rom and is faster than nine texture samples per dot.
    const BOOL stripTint=!led.count && (large ? (lit && !_bypass && chroma.width*2<=film.width+1 && chroma.height*2<=film.height+1) : YES);
    if (stripTint) {
        const bool growX=!large && join.step[0]<=1, growY=!large && join.step[1]<=1;
        const sizing::Line a=growX ? sizing::larger((int)chroma.width,wide,join.step[0],join.begin[0]) : sizing::smaller((int)chroma.width,wide,join.step[0],join.begin[0],4);
        const sizing::Line b=growY ? sizing::larger((int)chroma.height,high,join.step[1],join.begin[1]) : sizing::smaller((int)chroma.height,high,join.step[1],join.begin[1],4);
        sizing::Strip own;
        id<MTLBuffer> line=buffer(table(a.numbers.data(),a.taps,wide,own,growX ? sizing::LargerHeld : sizing::Held));
        Texture tint=[self textureW:output.width h:chroma.height format:MTLPixelFormatRG16Unorm live:[NSSet setWithObjects:next,chroma,nil]];
        if (!tint || !line) { _failure=TooLarge; return NO; }
        if (![self encode:@"tintSmaller" from:@[chroma] to:@[tint] pass:@{@"line":line,@"about":about(own),@"block":across}]) return NO;
        // Those for light, and those for colour behind them.
        const std::vector<int16_t> more=table(b.numbers.data(),b.taps,high,meeting.tint,growY ? sizing::LargerHeld : sizing::Held);
        meeting.place=(int32_t)(numbers.size()/4);
        numbers.insert(numbers.end(),more.begin(),more.end());
        chroma=tint;
    }
    id<MTLBuffer> all=buffer(numbers);
    if (!all) { _failure=TooLarge; return NO; }
    return [self encode:led.count ? @"smallerDownLed" : @"smallerDown" from:[@[next,chroma] arrayByAddingObjectsFromArray:led] to:@[output] pass:@{@"line":all,@"about":about(meeting),@"block":down}];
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
