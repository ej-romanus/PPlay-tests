#import "SMPVFrameStage.h"
#import "PPFrameTextures.h"
#import "PPKeeper.h"
#import "PPRims.h"
#import "PPRighter.h"
#import <Accelerate/Accelerate.h>
#import <CommonCrypto/CommonDigest.h>
#import <CoreML/CoreML.h>
#import <CoreMedia/CoreMedia.h>
#import <QuartzCore/QuartzCore.h>
#import <VideoToolbox/VideoToolbox.h>
#include <algorithm>
#include <atomic>
#include <cmath>
#include <deque>
#include <memory>
#include <vector>
#include "PlaybackPolicy.h"
#include "PPPieces.h"
#include "PPWindows.h"
// Older SDKs, and the simulator, don't have Apple's frame processors.
#if !TARGET_OS_SIMULATOR && __has_include(<VideoToolbox/VTFrameProcessor_LowLatencySuperResolutionScaler.h>)
#define SMPV_FRAME_PROCESSORS 1
#endif

// A model sees the film as planes of half floats, one below the other. Beyond the film its edge goes on.
static const char *source=R"metal(
#include <metal_stdlib>
using namespace metal;
struct Video { float2 y, c; float4 mix; float2 place; };
kernel void feed(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]], texture2d<float,access::write> dst [[texture(2)]],
                 constant Video &v [[buffer(0)]], constant uint4 &size [[buffer(1)]], constant int2 &begin [[buffer(2)]], uint2 gid [[thread_position_in_grid]]) {
    constexpr sampler s(coord::pixel,address::clamp_to_edge,filter::linear);
    const uint2 at=min(uint2(int2(gid.x,gid.y%size.w)+begin),uint2(luma.get_width(),luma.get_height())-1);
    const uint part=gid.y/size.w;
    const float y=luma.read(at).r*v.y.x+v.y.y;
    if (size.z==1) { dst.write(float4(y),gid); return; }
    const float2 c=chroma.sample(s,float2(at)*.5-v.place+.5).rg*v.c.x+v.c.y;
    dst.write(float4(saturate(part==0 ? y+c.y*v.mix.x : part==1 ? y-c.x*v.mix.y-c.y*v.mix.z : y+c.x*v.mix.w)),gid);
}
// The film's own colour, blue above red, for a network that takes both as they are stored.
kernel void feedColour(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]], texture2d<float,access::write> dst [[texture(2)]],
                       constant Video &v [[buffer(0)]], constant uint4 &size [[buffer(1)]], constant int2 &begin [[buffer(2)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=size.w*2) return;
    const float2 c=chroma.read(min(uint2(int2(gid.x,gid.y%size.w)+begin),uint2(chroma.get_width(),chroma.get_height())-1)).rg*v.c.x+v.c.y;
    dst.write(float4(gid.y<size.w ? c.x : c.y),gid);
}
// The same for a network that has to see just what the shaders see: colour is enlarged with the Catmull-Rom curve of
// fromVideo, nothing is cut off, and there is a margin all around. It may begin further down in the film.
static float4 curve(float t) {
    return float4(((-.5*t+1)*t-.5)*t,(1.5*t-2.5)*t*t+1,((-1.5*t+2)*t+.5)*t,(.5*t-.5)*t*t);
}
kernel void feedWhole(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]], texture2d<float,access::write> dst [[texture(2)]],
                      constant Video &v [[buffer(0)]], constant uint4 &size [[buffer(1)]], constant int2 &begin [[buffer(2)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=size.w) return;
    const uint2 pixel=uint2(clamp(int2(gid)+begin,int2(0),int2(size.xy)-1));
    const float2 at=float2(pixel)*.5-v.place, base=floor(at);
    const float4 across=curve(at.x-base.x), down=curve(at.y-base.y);
    const int2 last=int2(chroma.get_width(),chroma.get_height())-1;
    float2 c=0;
    for (int j=0;j<4;j++) for (int i=0;i<4;i++) c+=chroma.read(uint2(clamp(int2(base)+int2(i-1,j-1),int2(0),last))).rg*across[i]*down[j];
    c=c*v.c.x+v.c.y;
    const float y=luma.read(pixel).r*v.y.x+v.y.y;
    dst.write(float4(y+c.y*v.mix.x),gid);
    dst.write(float4(y-c.x*v.mix.y-c.y*v.mix.z),gid+uint2(0,size.w));
    dst.write(float4(y+c.x*v.mix.w),gid+uint2(0,size.w*2));
}
kernel void collect(texture2d<float> planes [[texture(0)]], texture2d<float,access::write> dst [[texture(2)]],
                    constant Video &v [[buffer(0)]], constant uint4 &size [[buffer(1)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    float y=planes.read(gid).r;
    if (size.z==3) {
        // The weights of red and blue follow from the matrix.
        const float red=1-v.mix.x/2, blue=1-v.mix.w/2;
        y=y*red+planes.read(gid+uint2(0,size.w)).r*(1-red-blue)+planes.read(gid+uint2(0,size.w*2)).r*blue;
    }
    dst.write(float4(y),gid);
}
)metal";

static CVPixelBufferRef halves(int width,int height) CF_RETURNS_RETAINED;
static CVPixelBufferRef halves(int width,int height) {
    CVPixelBufferRef made=NULL;
    CVPixelBufferCreate(NULL,width,height,kCVPixelFormatType_OneComponent16Half,(__bridge CFDictionaryRef)@{
        (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES},&made);
    return made;
}

// The first dot of the film that a model gets.
struct Begin { int left=0, top=0; };

@interface SMPVFrameStage ()
@property(copy) NSString *name;
@property(nonatomic) CVPixelBufferRef lastFrame;        // what came in last, on _work
@end
@implementation SMPVFrameStage {
    id<MTLDevice> _device;
    id<MTLCommandQueue> _queue;
    id<MTLComputePipelineState> _feed, _feedColour, _collect;
    PPFrameTextures *_textures;
    dispatch_queue_t _work;
    PPRighter *_righter;            // puts shifted colours back first (PPAside.h)
    PPKeeper *_keeper;              // gives back what the network for anime left out (PPKept.h)
    id<MTLCommandBuffer> _keeping;  // what it does last, or did
    BOOL _leads;                    // the film's own colour goes after its light
    kept::Lines _lines;             // as the slider says, on _work, as the next five
    kept::Fit _fit;
    NSUInteger _looked;             // for how many pictures it has been used
    float _spots[kept::Spots];      // of the last picture
    BOOL _another;                  // a scene began since the last look
    BOOL _looking;                  // it is being found out again
    rims::Seen _seen;               // how clear the rims beside this film's lines are (PPRims.h), on _work, as the next five
    float _much;                    // so much of them is taken away. Another amount begins with another scene
    BOOL _renew;                    // it changed with this picture, so the next one is made as a whole
    BOOL _rimming;                  // they are being looked at
    NSUInteger _since;              // pictures since the last look, or since the amount was set
    std::vector<rims::Half> _halves;
    id _processor;
    CVPixelBufferPoolRef _pool, _padded;    // to write to, and to read from
    size_t _right, _below;                  // how much Apple reads beyond the picture
    VTPixelTransferSessionRef _copy;
    MLModel *_model;
    NSString *_in, *_out, *_colourIn, *_colourOut;     // the last two for a network that makes the colour as well
    int _parts, _modelWidth, _modelHeight;
    int _margin;                            // around the film, for a network that draws the picture
    int _from, _above;                      // the first row that it does, and how many it gets above that one
    CVPixelBufferRef _fed[2], _fedColour[2];    // while the model reads one, the next frame goes into the other
    int _turn;
    std::deque<double> _works, _delays, _finishes;  // of the last few pictures
    std::deque<double> _asked;              // when it got each one that it still has. They come back in the same order
    std::atomic<int> _back;                 // how many of them are back before the main thread heard of it
    CVPixelBufferPoolRef _results, _tints;
    SMPVFrameStage *_small;                 // for what is new in a picture of which the rest is there, and what was made last, on _work
    SMPVLarger *_last;
    CVPixelBufferRef _lastFrame;
    CVPixelBufferPoolRef _feeds, _tones;    // what goes into that one
    uint16_t _codes[256], _shades[256];     // the brightness and the colour of each value of the film, in half floats
    float _coded[2], _toned[2];
    BOOL _stopped;
}
static NSString *builtIn;
+ (NSString *)builtInDirectory { return builtIn ?: [NSBundle.mainBundle.resourcePath stringByAppendingPathComponent:@"mpv/models"]; }
+ (void)setBuiltInDirectory:(NSString *)folder { builtIn=[folder copy]; }
+ (NSString *)engineFor:(NSArray<NSString *> *)shaders {
    const NSUInteger at=[SMPVMetalGraph restoresIn:shaders];
    for (NSUInteger i=0;i<shaders.count;i++) {
        NSString *network=shaders[i].stringByDeletingPathExtension;
        if ((i==at || [network hasPrefix:@"ArtCNN_C4F"]) && [NSFileManager.defaultManager fileExistsAtPath:[self builtInFor:network]]) return [@"Neural engine " stringByAppendingString:network];
    }
    return nil;
}
// The network for anime. It is the same one for all places of the slider, and they only finish its lines in another way (PPKept.h).
static NSString *const Lines=@"ArtCNN_C4F16_Anime";
static BOOL drawsLines(NSString *name) { return [name containsString:Lines]; }
// Which of those places a name stands for, or nil for another network.
static NSNumber *boldness(NSString *name) {
    const NSRange at=[name rangeOfString:Lines];
    return at.length ? @{@"_S2":@-2,@"_S1":@-1,@"":@0,@"_B1":@1,@"_B2":@2}[[name substringFromIndex:NSMaxRange(at)]] : nil;
}
static NSString *weightsOf(NSString *network) { return boldness(network) ? Lines : network; }
// Whether it draws the whole picture, just as its shader would, and as large as the film.
static BOOL restores(NSString *name) { return [name hasPrefix:@"Neural engine Anime4K"]; }
// Beyond the picture a network sees nothing, where a shader sees its edge go on. So the edge does go on for a little.
static const int Margin=4;
// Within the picture it has to see the real rows above its part, one for each layer that looks at its neighbours.
static const int Beyond=8;
// Every other size is prepared once more, so parts differ by at least this many rows.
static const int Step=48;
// How many rows the model for a share of a picture has. All of it for a share of 1.
static int rowsFor(double share,int height) {
    const int all=(height+Margin*2+15)&~15, part=(int)lround(share*height/Step)*Step+16;
    return share>=1 || part+Step/2>all ? all : MAX(part,128);
}
// The first row of a model with so many.
static int firstOf(int rows,int height) { return rows<height ? height+Margin-(rows-Beyond) : 0; }
+ (std::vector<double>)sharesOf:(int)height {
    std::vector<double> all;
    for (int rows=0, i=30;i<=100;i++) if (const int next=rowsFor(i/100.,height);next!=rows) { rows=next; all.push_back(1-firstOf(rows,height)/(double)height); }
    return all;
}
+ (NSString *)builtInFor:(NSString *)network { return [[self.builtInDirectory stringByAppendingPathComponent:weightsOf(network)] stringByAppendingPathExtension:@"mlmodel"]; }
+ (double)engineSpeed {
    if (@available(iOS 17.0,macOS 14.0,*)) {
        static double speed;
        static dispatch_once_t once;
        dispatch_once(&once,^{
            for (id<MLComputeDeviceProtocol> device in MLModel.availableComputeDevices) if ([device isKindOfClass:MLNeuralEngineComputeDevice.class]) speed=1;
            // Only where to begin. The first frames tell. From the A17 and M4 on they are at least twice as fast.
            NSString *chip=MTLCreateSystemDefaultDevice().name ?: @"";
            for (NSString *slow in @[@"A12",@"A13"]) if ([chip containsString:slow]) speed*=.4;
            for (NSString *later in @[@"A17",@"A18",@"A19",@"M4",@"M5",@"M6"]) if ([chip containsString:later]) speed*=1.8;
            for (NSString *middle in @[@"A15",@"A16",@"M2",@"M3"]) if ([chip containsString:middle]) speed*=1.2;
        });
        return speed;
    }
    return 0;
}
+ (BOOL)isStage:(NSString *)name { return [name hasPrefix:@"Neural engine"] || [name isEqual:@"Apple upscaler"] || [name hasPrefix:@"Neural model"] || [name isEqual:@"In-between frames"]; }

+ (BOOL)isForAnime:(NSString *)name { return [name hasPrefix:@"Neural engine"] && drawsLines(name); }

#pragma mark - Models

+ (NSString *)modelsDirectory {
    NSString *documents=NSSearchPathForDirectoriesInDomains(NSDocumentDirectory,NSUserDomainMask,YES).firstObject;
    return [documents stringByAppendingPathComponent:@"mpv/models"];
}
+ (NSString *)supportDirectory {
    NSString *support=NSSearchPathForDirectoriesInDomains(NSApplicationSupportDirectory,NSUserDomainMask,YES).firstObject;
    return [support stringByAppendingPathComponent:@"Models"];
}
// Each as path, family, width and height. The size is part of the name: SPAN_960x540.mlpackage
+ (NSArray<NSArray *> *)found {
    NSMutableArray *all=[NSMutableArray array];
    NSRegularExpression *shape=[NSRegularExpression regularExpressionWithPattern:@"^(.+?)[ _-](\\d{2,4})x(\\d{2,4})$" options:0 error:nil];
    // The viewer's own come first, so a copy of theirs replaces one that came with the app.
    for (NSString *folder in @[self.modelsDirectory,self.supportDirectory,self.builtInDirectory])
        for (NSString *file in [[NSFileManager.defaultManager contentsOfDirectoryAtPath:folder error:nil] sortedArrayUsingSelector:@selector(localizedStandardCompare:)]) {
            if (![@[@"mlpackage",@"mlmodel",@"mlmodelc"] containsObject:file.pathExtension]) continue;
            NSString *name=file.stringByDeletingPathExtension;
            NSTextCheckingResult *r=[shape firstMatchInString:name options:0 range:NSMakeRange(0,name.length)];
            if (r) [all addObject:@[[folder stringByAppendingPathComponent:file],[name substringWithRange:[r rangeAtIndex:1]],
                @([name substringWithRange:[r rangeAtIndex:2]].intValue),@([name substringWithRange:[r rangeAtIndex:3]].intValue)]];
        }
    return all;
}
+ (NSArray<NSString *> *)models {
    if (@available(iOS 16.0,*)) {
        NSMutableOrderedSet *names=[NSMutableOrderedSet orderedSet];
        for (NSArray *m in self.found) [names addObject:m[1]];
        return names.array;
    }
    return @[];
}
// The size in a model's file, after how many parts a picture has: two bytes for each number.
static BOOL resize(NSMutableData *data,int parts,const int (&before)[2],const int (&now)[2]) {
    uint8_t old[6]={1,(uint8_t)parts}, wanted[6]={1,(uint8_t)parts};
    for (int i=0;i<2;i++) {
        old[2+i*2]=(uint8_t)((before[i]&127)|128); old[3+i*2]=(uint8_t)(before[i]>>7);
        wanted[2+i*2]=(uint8_t)((now[i]&127)|128); wanted[3+i*2]=(uint8_t)(now[i]>>7);
    }
    const NSRange at=data ? [data rangeOfData:[NSData dataWithBytes:old length:6] options:0 range:NSMakeRange(0,data.length)] : NSMakeRange(NSNotFound,0);
    if (at.location==NSNotFound) return NO;
    [data replaceBytesInRange:at withBytes:wanted];
    return YES;
}
// A network for 1920 by 1080, for a film of this size. One that restores gives back as many dots as it gets, and takes the picture in
// so many rows of pieces. Another gives twice as many.
static NSData *fitted(NSMutableData *data,int w,int h,int rows) {
    const int by=rows ? 1 : 2, parts=rows ? 3 : 1;
    if (!resize(data,parts,{1080,1920},{h,w}) || !resize(data,parts,{1080*by,1920*by},{h*by,w*by})) return nil;
    // One that makes the colour too has that at half the size, and gives it back at the film's.
    if (!rows && resize(data,2,{540,960},{h/2,w/2}) && !resize(data,2,{1080,1920},{h,w})) return nil;
    if (!rows) return data;
    const std::string made=pieces::cut({(const char *)data.bytes,data.length},w,h,rows);
    return made.empty() ? nil : [NSData dataWithBytes:made.data() length:made.size()];
}
// What tells two versions of a network apart, also where they are equally long. Each is read once.
static NSString *versionOf(NSString *path) {
    static NSMutableDictionary<NSString *,NSString *> *known;
    static dispatch_once_t once;
    dispatch_once(&once,^{ known=[NSMutableDictionary dictionary]; });
    @synchronized(known) {
        if (!known[path]) {
            NSData *data=[NSData dataWithContentsOfFile:path];
            uint8_t hash[CC_SHA256_DIGEST_LENGTH];
            if (!data) return nil;
            CC_SHA256(data.bytes,(CC_LONG)data.length,hash);
            NSMutableString *text=[NSMutableString string];
            for (int i=0;i<6;i++) [text appendFormat:@"%02x",hash[i]];
            known[path]=text;
        }
        return known[path];
    }
}
// One of the app's own, for a film of this size. The size is part of the file, in two bytes for each number.
+ (NSArray *)builtInModel:(NSString *)name width:(int)w height:(int)h share:(double)share {
    NSString *network=weightsOf([name substringFromIndex:14]);
    const BOOL whole=restores(name);
    if (whole) { w+=Margin*2; h=rowsFor(share,h); }
    // Rounded up, so that films that differ by a few lines share one.
    w=(w+15)&~15; h=(h+15)&~15;
    if (w<128 || h<128 || w>4096 || h>4096) return nil;
    NSString *folder=[NSSearchPathForDirectoriesInDomains(NSCachesDirectory,NSUserDomainMask,YES).firstObject stringByAppendingPathComponent:@"Models"];
    const int rows=whole ? pieces::below(w,h) : 0;
    // A newer app may bring the network with other numbers in it. What was made of the one before is taken away then.
    NSString *version=versionOf([self builtInFor:network]), *size=[NSString stringWithFormat:@"%@_%dx%d_%d_",network,w,h,rows];
    if (!version) return nil;
    NSString *path=[folder stringByAppendingPathComponent:[NSString stringWithFormat:@"%@%@.mlmodel",size,version]];
    if (![NSFileManager.defaultManager fileExistsAtPath:path]) {
        NSData *data=fitted([NSMutableData dataWithContentsOfFile:[self builtInFor:network]],w,h,rows);
        if (!data) return nil;
        [NSFileManager.defaultManager createDirectoryAtPath:folder withIntermediateDirectories:YES attributes:nil error:nil];
        for (NSString *old in [NSFileManager.defaultManager contentsOfDirectoryAtPath:folder error:nil])
            if ([old hasPrefix:size]) [NSFileManager.defaultManager removeItemAtPath:[folder stringByAppendingPathComponent:old] error:nil];
        if (![data writeToFile:path atomically:YES]) return nil;
    }
    return @[path,network,@(w),@(h)];
}
// The smallest that holds the whole film. Work outside the film is wasted.
+ (NSArray *)modelFor:(NSString *)name width:(int)width height:(int)height share:(double)share {
    if ([name hasPrefix:@"Neural engine"]) return [self builtInModel:name width:width height:height share:share];
    NSString *family=name.length>13 ? [name substringFromIndex:13] : nil;
    NSArray *best=nil;
    for (NSArray *m in self.found) {
        if ((family && ![m[1] isEqual:family]) || [m[2] intValue]<width || [m[3] intValue]<height) continue;
        if (!best || [m[2] intValue]*[m[3] intValue]<[best[2] intValue]*[best[3] intValue]) best=m;
    }
    return best;
}
+ (BOOL)can:(NSString *)name width:(int)w height:(int)h bits:(int)bits {
    if (w<2 || h<2 || (w&1) || (h&1)) return NO;
    if ([name hasPrefix:@"Neural engine"]) return self.engineSpeed>0 && w>=128 && h>=128 && w*h<=1920*1088 && [NSFileManager.defaultManager fileExistsAtPath:[self builtInFor:[name substringFromIndex:14]]];
    if ([name hasPrefix:@"Neural model"]) {
        if (@available(iOS 16.0,*)) return [self modelFor:name width:w height:h share:1]!=nil;
        return NO;
    }
#ifdef SMPV_FRAME_PROCESSORS
    if (bits>8) return NO;
    if (@available(iOS 26.0,macOS 26.0,*)) {
        if ([name isEqual:@"Apple upscaler"]) {
            if (!VTLowLatencySuperResolutionScalerConfiguration.isSupported) return NO;
            for (NSNumber *by in [VTLowLatencySuperResolutionScalerConfiguration supportedScaleFactorsForFrameWidth:w frameHeight:h]) if (by.floatValue==2) return YES;
            return NO;
        }
        return VTLowLatencyFrameInterpolationConfiguration.isSupported && w*h<=1280*720;
    }
#endif
    return NO;
}

- (instancetype)initWithName:(NSString *)name width:(int)width height:(int)height bits:(int)bits device:(id<MTLDevice>)device
                       limit:(double)limit reason:(NSString **)reason {
    return [self initWithName:name width:width height:height bits:bits share:1 device:device limit:limit reason:reason];
}
- (instancetype)initWithName:(NSString *)name width:(int)width height:(int)height bits:(int)bits share:(double)share device:(id<MTLDevice>)device
                       limit:(double)limit reason:(NSString **)reason {
    return [self initWithName:name width:width height:height bits:bits share:share device:device limit:limit reason:reason after:nil];
}
- (instancetype)initAfter:(SMPVFrameStage *)other share:(double)share bits:(int)bits {
    return [self initWithName:other.name width:other.width height:other.height bits:bits share:share device:other->_device limit:INFINITY reason:nil after:other];
}
- (instancetype)initBeside:(SMPVFrameStage *)other width:(int)width height:(int)height bits:(int)bits {
    return [self initWithName:other.name width:width height:height bits:bits share:other.share device:other->_device limit:INFINITY reason:nil after:other];
}
- (instancetype)initWithName:(NSString *)name width:(int)width height:(int)height bits:(int)bits share:(double)share device:(id<MTLDevice>)device
                       limit:(double)limit reason:(NSString **)reason after:(SMPVFrameStage *)other {
    if (!(self=[super init])) return nil;
    _name=[name copy]; _width=width; _height=height; _device=device; _scale=2; _share=restores(name) ? share : 1;
    _work=other ? other->_work : dispatch_queue_create("app.smpv.frames",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL,QOS_CLASS_USER_INTERACTIVE,0));
    NSString *why=@"This video is too large for it";
    BOOL ready=device && [SMPVFrameStage can:name width:width height:height bits:bits] && (_textures=[[PPFrameTextures alloc] initWithDevice:device]);
    if (ready) ready=[name hasPrefix:@"Neural"] ? [self loadModel:limit tried:!other reason:&why] : [self startProcessor:&why];
    _leads=drawsLines(name);
    if (ready && _leads) { _keeper=[[PPKeeper alloc] initWithDevice:device]; _lines=kept::lines(boldness(name).intValue); }
    // Until it has a picture of its own.
    if (other) { _delay=other.delay; _fit=other->_fit; _seen=other->_seen; _much=other->_much; }
    if (ready) return self;
    if (reason) *reason=why;
    return nil;
}
- (void)dealloc {
    for (auto fed:_fed) if (fed) CVPixelBufferRelease(fed);
    for (auto fed:_fedColour) if (fed) CVPixelBufferRelease(fed);
    if (_results) CVPixelBufferPoolRelease(_results);
    if (_tints) CVPixelBufferPoolRelease(_tints);
    if (_feeds) CVPixelBufferPoolRelease(_feeds);
    if (_tones) CVPixelBufferPoolRelease(_tones);
    if (_lastFrame) CVPixelBufferRelease(_lastFrame);
    if (_pool) CVPixelBufferPoolRelease(_pool);
    if (_padded) CVPixelBufferPoolRelease(_padded);
    if (_copy) { VTPixelTransferSessionInvalidate(_copy); CFRelease(_copy); }
#ifdef SMPV_FRAME_PROCESSORS
    if (@available(iOS 26.0,macOS 26.0,*)) [(VTFrameProcessor *)_processor endSession];
#endif
}
- (void)stop { _stopped=YES; }
- (BOOL)becomes:(NSString *)name {
    if (!_leads || !drawsLines(name)) return NO;
    if ([name isEqual:_name]) return YES;
    self.name=name;
    const kept::Lines lines=kept::lines(boldness(name).intValue);
    dispatch_async(_work,^{ self->_lines=lines; [self forgetLast]; });
    return YES;
}

#pragma mark - Apple's processors

- (BOOL)startProcessor:(NSString **)why {
    *why=@"Apple’s processor didn’t start";
#ifdef SMPV_FRAME_PROCESSORS
    if (@available(iOS 26.0,macOS 26.0,*)) {
        const BOOL larger=[_name isEqual:@"Apple upscaler"];
        id<VTFrameProcessorConfiguration> how=larger ?
            (id)[[VTLowLatencySuperResolutionScalerConfiguration alloc] initWithFrameWidth:_width frameHeight:_height scaleFactor:2] :
            (id)[[VTLowLatencyFrameInterpolationConfiguration alloc] initWithFrameWidth:_width frameHeight:_height numberOfInterpolatedFrames:1];
        if (!how || ![how.frameSupportedPixelFormats containsObject:@(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange)]) return NO;
        _pool=[self pool:how.destinationPixelBufferAttributes scale:larger ? 2 : 1];
        _padded=[self pool:how.sourcePixelBufferAttributes scale:1];
        _right=[how.sourcePixelBufferAttributes[(__bridge id)kCVPixelBufferExtendedPixelsRightKey] unsignedLongValue];
        _below=[how.sourcePixelBufferAttributes[(__bridge id)kCVPixelBufferExtendedPixelsBottomKey] unsignedLongValue];
        if (!_pool || !_padded || VTPixelTransferSessionCreate(NULL,&_copy)) return NO;
        VTFrameProcessor *processor=[VTFrameProcessor new];
        if (![processor startSessionWithConfiguration:how error:nil]) return NO;
        _processor=processor;
        if (!larger) _scale=1;
        return YES;
    }
#endif
    return NO;
}
- (CVPixelBufferPoolRef)pool:(NSDictionary *)wanted scale:(int)scale CF_RETURNS_RETAINED {
    NSMutableDictionary *how=[NSMutableDictionary dictionaryWithDictionary:wanted ?: @{}];
    how[(__bridge id)kCVPixelBufferWidthKey]=@(_width*scale); how[(__bridge id)kCVPixelBufferHeightKey]=@(_height*scale);
    how[(__bridge id)kCVPixelBufferPixelFormatTypeKey]=@(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
    how[(__bridge id)kCVPixelBufferIOSurfacePropertiesKey]=how[(__bridge id)kCVPixelBufferIOSurfacePropertiesKey] ?: @{};
    how[(__bridge id)kCVPixelBufferMetalCompatibilityKey]=@YES;
    CVPixelBufferPoolRef made=NULL;
    CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)how,&made);
    return made;
}
- (CVPixelBufferRef)spareFrame CF_RETURNS_RETAINED {
    CVPixelBufferRef made=NULL;
    CVPixelBufferPoolCreatePixelBuffer(NULL,_pool,&made);
    return made;
}
// Apple reads a few rows below the picture. Not every decoder leaves them there.
- (CVPixelBufferRef)padded:(CVPixelBufferRef)frame CF_RETURNS_RETAINED {
    size_t right=0, below=0;
    CVPixelBufferGetExtendedPixels(frame,NULL,&right,NULL,&below);
    if (right>=_right && below>=_below) return CVPixelBufferRetain(frame);
    CVPixelBufferRef made=NULL;
    CVPixelBufferPoolCreatePixelBuffer(NULL,_padded,&made);
    if (made && VTPixelTransferSessionTransferImage(_copy,frame,made)) { CVPixelBufferRelease(made); made=NULL; }
    if (made) CVPixelBufferFillExtendedPixels(made);
    return made;
}
- (NSUInteger)room { return _model ? 2 : 1; }
// What the last ten or so took, without the few that took longest or shortest. Where the system has something for the neural engine to do,
// single pictures wait ten times as long, and that says nothing about how much of a picture it should get.
static double usual(std::deque<double> &last,double took) {
    last.push_back(took);
    if (last.size()>11) last.pop_front();
    std::vector<double> all(last.begin(),last.end());
    std::sort(all.begin(),all.end());
    const size_t left=all.size()/3;
    double sum=0;
    for (size_t i=left;i<all.size()-left;i++) sum+=all[i];
    return sum/(double)(all.size()-left*2);
}
- (void)finish:(double)asked work:(double)took {
    const double delay=(CACurrentMediaTime()-asked)*1000;
    if (took>=0) { _milliseconds=usual(_works,playback::counted(took,_milliseconds)); _delay=usual(_delays,playback::counted(delay,_delay)); }
    if (!_asked.empty()) _asked.pop_front();
    _back--;
}
- (BOOL)knows { return _works.size()>=8; }
- (NSUInteger)pending { return _asked.size(); }
// Those that are back, and that only the main thread hasn't heard of yet, don't count.
- (double)waiting { const size_t back=(size_t)MAX(0,_back.load()); return _asked.size()<=back ? 0 : CACurrentMediaTime()-_asked[back]; }

- (void)between:(CVPixelBufferRef)before time:(CMTime)from and:(CVPixelBufferRef)after time:(CMTime)to done:(void (^)(CVPixelBufferRef))done {
#ifdef SMPV_FRAME_PROCESSORS
    if (@available(iOS 26.0,macOS 26.0,*)) {
        CVPixelBufferRef middle=[self spareFrame], one=[self padded:before], two=[self padded:after];
        VTFrameProcessorFrame *a=one ? [[VTFrameProcessorFrame alloc] initWithBuffer:one presentationTimeStamp:from] : nil, *b=two ? [[VTFrameProcessorFrame alloc] initWithBuffer:two presentationTimeStamp:to] : nil,
            *m=middle ? [[VTFrameProcessorFrame alloc] initWithBuffer:middle presentationTimeStamp:CMTimeMultiplyByFloat64(CMTimeAdd(from,to),.5)] : nil;
        VTLowLatencyFrameInterpolationParameters *what=a && b && m ? [[VTLowLatencyFrameInterpolationParameters alloc] initWithSourceFrame:b previousFrame:a interpolationPhase:@[@.5f] destinationFrames:@[m]] : nil;
        // The frames hold on to them from here.
        if (one) CVPixelBufferRelease(one);
        if (two) CVPixelBufferRelease(two);
        if (!what) { if (middle) CVPixelBufferRelease(middle); done(NULL); return; }
        const double began=CACurrentMediaTime();
        _asked.push_back(began);
        [(VTFrameProcessor *)_processor processWithParameters:what completionHandler:^(id<VTFrameProcessorParameters> p,NSError *error) {
            if (!error) CVBufferPropagateAttachments(after,middle);
            self->_back++;
            dispatch_async(dispatch_get_main_queue(),^{
                [self finish:began work:(CACurrentMediaTime()-began)*1000];
                if (!self->_stopped) done(error ? NULL : middle);
                CVPixelBufferRelease(middle);
            });
        }];
        return;
    }
#endif
    done(NULL);
}

- (void)enlarge:(CVPixelBufferRef)frame time:(CMTime)time done:(void (^)(SMPVLarger *))done {
    if (_model) { [self predict:frame done:done]; return; }
#ifdef SMPV_FRAME_PROCESSORS
    if (@available(iOS 26.0,macOS 26.0,*)) {
        CVPixelBufferRef larger=[self spareFrame], film=[self padded:frame];
        VTFrameProcessorFrame *a=film ? [[VTFrameProcessorFrame alloc] initWithBuffer:film presentationTimeStamp:time] : nil,
            *b=larger ? [[VTFrameProcessorFrame alloc] initWithBuffer:larger presentationTimeStamp:time] : nil;
        if (film) CVPixelBufferRelease(film);
        if (!a || !b) { if (larger) CVPixelBufferRelease(larger); done(nil); return; }
        const double began=CACurrentMediaTime();
        _asked.push_back(began);
        [(VTFrameProcessor *)_processor processWithParameters:[[VTLowLatencySuperResolutionScalerParameters alloc] initWithSourceFrame:a destinationFrame:b]
                                           completionHandler:^(id<VTFrameProcessorParameters> p,NSError *error) {
            self->_back++;
            dispatch_async(dispatch_get_main_queue(),^{
                [self finish:began work:(CACurrentMediaTime()-began)*1000];
                SMPVLarger *result=error ? nil : [self wrap:larger plane:0 format:MTLPixelFormatR8Unorm];
                result.scale=255/219.f; result.offset=-16/219.f;
                if (!self->_stopped) done(result);
                CVPixelBufferRelease(larger);
            });
        }];
        return;
    }
#endif
    done(nil);
}
- (SMPVLarger *)wrap:(CVPixelBufferRef)frame plane:(size_t)plane format:(MTLPixelFormat)format {
    NSMutableArray *held=[NSMutableArray arrayWithObject:(__bridge id)frame];
    id<MTLTexture> made=[_textures textureOf:frame plane:plane format:format usage:MTLTextureUsageShaderRead keep:held];
    if (!made) return nil;
    SMPVLarger *larger=[SMPVLarger new];
    larger.luma=made;
    larger.width=_width*_scale; larger.height=_height*_scale;
    larger.keep=held;
    return larger;
}

#pragma mark - Core ML

- (BOOL)loadModel:(double)limit tried:(BOOL)tried reason:(NSString **)why {
    if (@available(iOS 16.0,*)) {
        NSArray *found=[SMPVFrameStage modelFor:_name width:_width height:_height share:_share];
        NSString *path=found[0];
        NSFileManager *files=NSFileManager.defaultManager;
        NSDictionary *about=[files attributesOfItemAtPath:path error:nil];
        NSURL *compiled=[NSURL fileURLWithPath:path];
        *why=@"The model couldn’t be read";
        if (![path.pathExtension isEqual:@"mlmodelc"]) {
            // Compiled once. A newer file gets a new copy.
            const BOOL own=[_name hasPrefix:@"Neural engine"];
            NSString *folder=own ? path.stringByDeletingLastPathComponent : [SMPVFrameStage.supportDirectory stringByAppendingPathComponent:@"Compiled"];
            NSString *kept=[folder stringByAppendingPathComponent:[NSString stringWithFormat:@"%@ %.0f.mlmodelc",path.lastPathComponent.stringByDeletingPathExtension,about.fileModificationDate.timeIntervalSince1970]];
            if (![files fileExistsAtPath:kept]) {
                NSURL *made=[MLModel compileModelAtURL:compiled error:nil];
                [files createDirectoryAtPath:folder withIntermediateDirectories:YES attributes:nil error:nil];
                if (!made || ![files moveItemAtURL:made toURL:[NSURL fileURLWithPath:kept] error:nil]) return NO;
            }
            compiled=[NSURL fileURLWithPath:kept];
        }
        id<MTLLibrary> library=[_device newLibraryWithSource:@(source) options:nil error:nil];
        _margin=_above=restores(_name) ? Margin : 0;
        const int rows=[found[3] intValue];
        if (_margin && rows<_height) { _from=firstOf(rows,_height); _above=Beyond; }
        _share=1-_from/(double)_height;
        _feed=[_device newComputePipelineStateWithFunction:[library newFunctionWithName:_margin ? @"feedWhole" : @"feed"] error:nil];
        _collect=[_device newComputePipelineStateWithFunction:[library newFunctionWithName:@"collect"] error:nil];
        _queue=[_device newCommandQueue];
        _feedColour=[_device newComputePipelineStateWithFunction:[library newFunctionWithName:@"feedColour"] error:nil];
        if (!_feed || !_feedColour || !_collect || !_queue) return NO;
        // Some models run best on the neural engine and some on the graphics chip. The faster one is remembered.
        NSString *key=[@"ModelUnits " stringByAppendingString:compiled.lastPathComponent];
        const BOOL own=[_name hasPrefix:@"Neural engine"];
        NSNumber *known=own ? @(MLComputeUnitsCPUAndNeuralEngine) : [NSUserDefaults.standardUserDefaults objectForKey:key];
        double best=INFINITY;
        for (NSNumber *units in known ? @[known] : @[@(MLComputeUnitsCPUAndNeuralEngine),@(MLComputeUnitsCPUAndGPU)]) @autoreleasepool {
            MLModelConfiguration *how=[MLModelConfiguration new];
            how.computeUnits=(MLComputeUnits)units.integerValue;
            MLModel *model=[MLModel modelWithContentsOfURL:compiled configuration:how error:nil];
            if (![self describes:model width:[found[2] intValue] height:[found[3] intValue]]) { *why=@"The model needs one or three planes of half floats, and a fixed size"; return NO; }
            for (auto &fed:_fed) if (!fed) fed=halves(_modelWidth,_modelHeight*_parts);
            if (_colourIn) for (auto &fed:_fedColour) if (!fed) fed=halves(_modelWidth/2,_modelHeight);
            if (!tried) { _model=model; return YES; }
            double took=INFINITY;
            // The best of a few, because the first ones wait for the chip to wake up. On a busy device that takes a while longer, and
            // for a network of the app's own the choice lasts for the whole film.
            for (int i=0;i<(isfinite(limit) ? 4 : 2) || (own && i<24 && took>limit && took<limit*2);i++) @autoreleasepool {
                const double began=CACurrentMediaTime();
                CVPixelBufferRef out=[self run:model on:_fed[0] colour:_fedColour[0] tint:NULL];
                if (!out) { *why=@"The model didn’t run"; return NO; }
                CVPixelBufferRelease(out);
                if (i) took=MIN(took,(CACurrentMediaTime()-began)*1000);
            }
            if (took<best) { best=took; _model=model; known=units; }
        }
        if (!own) [NSUserDefaults.standardUserDefaults setObject:known forKey:key];
        // Without a limit it was tried beside another that worked at the same time, and that says nothing about the pictures to come.
        if (isfinite(limit)) { _milliseconds=usual(_works,best); _delay=usual(_delays,best); }
        if (best<=limit) return YES;
        *why=[NSString stringWithFormat:@"The model takes %.0f ms a frame, and there are %.0f",best,limit];
        _model=nil;
    }
    return NO;
}
- (BOOL)warmUp {
    if (!_model) return _processor!=nil;
    @autoreleasepool {
        CVPixelBufferRef out=[self run:_model on:_fed[0] colour:_fedColour[0] tint:NULL];
        if (out) CVPixelBufferRelease(out);
        return out!=NULL;
    }
}
- (void)tryOut:(void (^)(BOOL works))done {
    dispatch_async(_work,^{ @autoreleasepool {
        CVPixelBufferRef out=[self run:self->_model on:self->_fed[0] colour:self->_fedColour[0] tint:NULL];
        const BOOL works=out!=NULL;
        if (out) CVPixelBufferRelease(out);
        dispatch_async(dispatch_get_main_queue(),^{ done(works); });
    }});
}
- (BOOL)describes:(MLModel *)model width:(int)width height:(int)height {
    if (@available(iOS 16.0,*)) {
        NSDictionary<NSString *,MLFeatureDescription *> *takes=model.modelDescription.inputDescriptionsByName, *gives=model.modelDescription.outputDescriptionsByName;
        // One of the app's own may take the film's colour as well, at half the size, and give it back as large as the film.
        const BOOL both=takes.count==2 && takes[@"film"] && takes[@"colour"] && gives[@"larger"] && gives[@"tint"];
        MLFeatureDescription *in=both ? takes[@"film"] : takes.allValues.firstObject, *out=both ? gives[@"larger"] : gives.allValues.firstObject;
        NSArray<NSNumber *> *a=in.multiArrayConstraint.shape, *b=out.multiArrayConstraint.shape;
        if ((!both && takes.count!=1) || a.count!=4 || b.count!=4 || in.multiArrayConstraint.dataType!=MLMultiArrayDataTypeFloat16 || out.multiArrayConstraint.dataType!=MLMultiArrayDataTypeFloat16) return NO;
        _in=in.name; _out=out.name; _parts=a[1].intValue; _modelHeight=a[2].intValue; _modelWidth=a[3].intValue;
        _scale=_modelWidth>0 ? b[3].intValue/_modelWidth : 0;
        _colourIn=both ? @"colour" : nil; _colourOut=both ? @"tint" : nil;
        if (both && (_parts!=1 || ![takes[@"colour"].multiArrayConstraint.shape isEqual:@[@1,@2,@(_modelHeight/2),@(_modelWidth/2)]] || ![gives[@"tint"].multiArrayConstraint.shape isEqual:@[@1,@2,@(_modelHeight),@(_modelWidth)]] ||
            takes[@"colour"].multiArrayConstraint.dataType!=MLMultiArrayDataTypeFloat16 || gives[@"tint"].multiArrayConstraint.dataType!=MLMultiArrayDataTypeFloat16)) return NO;
        return a[0].intValue==1 && b[0].intValue==1 && b[1].intValue==_parts && (_parts==1 || _parts==3) && _modelWidth==width && _modelHeight==height &&
            _scale>=(_margin ? 1 : 2) && _scale<=4 && b[2].intValue==_modelHeight*_scale && b[3].intValue==_modelWidth*_scale;
    }
    return NO;
}
// The frame that was fed, enlarged, still in the model's own planes. Its colour too, where the network makes that and someone wants it.
- (CVPixelBufferRef)run:(MLModel *)model on:(CVPixelBufferRef)fed colour:(CVPixelBufferRef)colour tint:(CVPixelBufferRef *)tint CF_RETURNS_RETAINED {
    if (@available(iOS 16.0,*)) {
        if (!_results) CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)@{(__bridge id)kCVPixelBufferWidthKey:@(_modelWidth*_scale),(__bridge id)kCVPixelBufferHeightKey:@(_modelHeight*_scale*_parts),
            (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_OneComponent16Half),(__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES},&_results);
        if (_colourOut && !_tints) CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)@{(__bridge id)kCVPixelBufferWidthKey:@(_modelWidth),(__bridge id)kCVPixelBufferHeightKey:@(_modelHeight*2),
            (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_OneComponent16Half),(__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES},&_tints);
        CVPixelBufferRef out=NULL, toned=NULL;
        if (_results) CVPixelBufferPoolCreatePixelBuffer(NULL,_results,&out);
        if (_colourOut && _tints) CVPixelBufferPoolCreatePixelBuffer(NULL,_tints,&toned);
        if (!fed || !out || (_colourOut && (!toned || !colour))) { if (out) CVPixelBufferRelease(out); if (toned) CVPixelBufferRelease(toned); return NULL; }
        MLMultiArray *a=[[MLMultiArray alloc] initWithPixelBuffer:fed shape:@[@1,@(_parts),@(_modelHeight),@(_modelWidth)]],
            *b=[[MLMultiArray alloc] initWithPixelBuffer:out shape:@[@1,@(_parts),@(_modelHeight*_scale),@(_modelWidth*_scale)]];
        MLPredictionOptions *how=[MLPredictionOptions new];
        NSMutableDictionary *into=[@{_in:a} mutableCopy], *outOf=[@{_out:b} mutableCopy];
        if (_colourOut) {
            into[_colourIn]=[[MLMultiArray alloc] initWithPixelBuffer:colour shape:@[@1,@2,@(_modelHeight/2),@(_modelWidth/2)]];
            outOf[_colourOut]=[[MLMultiArray alloc] initWithPixelBuffer:toned shape:@[@1,@2,@(_modelHeight),@(_modelWidth)]];
        }
        how.outputBackings=outOf;
        id<MLFeatureProvider> film=[[MLDictionaryFeatureProvider alloc] initWithDictionary:into error:nil];
        id<MLFeatureProvider> result=film ? [model predictionFromFeatures:film options:how error:nil] : nil;
        MLMultiArray *made=[result featureValueForName:_out].multiArrayValue;
        if (toned) {
            CVPixelBufferRef kept=made ? [result featureValueForName:_colourOut].multiArrayValue.pixelBuffer : NULL;
            if (tint && kept) *tint=CVPixelBufferRetain(kept);
            CVPixelBufferRelease(toned);
        }
        if (made && made.pixelBuffer!=out) {
            // It made room of its own instead.
            CVPixelBufferRelease(out);
            out=made.pixelBuffer ? CVPixelBufferRetain(made.pixelBuffer) : NULL;
        } else if (!made) { CVPixelBufferRelease(out); return NULL; }
        return out;
    }
    return NULL;
}
- (id<MTLTexture>)textureOf:(CVPixelBufferRef)frame plane:(size_t)plane format:(MTLPixelFormat)format keep:(NSMutableArray *)held {
    // A model's own planes are written as well.
    return [_textures textureOf:frame plane:plane format:format usage:MTLTextureUsageShaderRead|(CVPixelBufferIsPlanar(frame) ? 0 : MTLTextureUsageShaderWrite) keep:held];
}
- (void)encode:(id<MTLComputePipelineState>)state from:(NSArray<id<MTLTexture>> *)from to:(id<MTLTexture>)to video:(SMPVVideo)video rows:(uint32_t)rows on:(id<MTLCommandBuffer>)command {
    [self encode:state from:from to:to video:video rows:rows beginning:{-_margin,_from-_above} on:command];
}
- (void)encode:(id<MTLComputePipelineState>)state from:(NSArray<id<MTLTexture>> *)from to:(id<MTLTexture>)to video:(SMPVVideo)video rows:(uint32_t)rows beginning:(const Begin &)begin on:(id<MTLCommandBuffer>)command {
    id<MTLComputeCommandEncoder> e=[command computeCommandEncoder];
    [e setComputePipelineState:state];
    for (NSUInteger i=0;i<from.count;i++) [e setTexture:from[i] atIndex:i];
    [e setTexture:to atIndex:2];
    const uint32_t size[4]={(uint32_t)_width,(uint32_t)_height,(uint32_t)_parts,rows};
    [e setBytes:&video length:sizeof(video) atIndex:0];
    [e setBytes:size length:sizeof(size) atIndex:1];
    [e setBytes:&begin length:sizeof(begin) atIndex:2];
    // That kernel writes its three colours at once.
    const NSUInteger height=state==_feed && _margin ? rows : to.height;
    [e dispatchThreadgroups:MTLSizeMake((to.width+7)/8,(height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [e endEncoding];
}
// Eight bits of brightness alone need no graphics chip, which would take longer to wake than this takes.
- (BOOL)feedPlainly:(CVPixelBufferRef)frame as:(const SMPVVideo &)video beginning:(const Begin &)begin to:(CVPixelBufferRef)fed {
    if (_coded[0]!=video.y[0] || _coded[1]!=video.y[1]) {
        for (int i=0;i<256;i++) { const __fp16 value=i/255.f*video.y[0]+video.y[1]; memcpy(&_codes[i],&value,2); }
        _coded[0]=video.y[0]; _coded[1]=video.y[1];
    }
    CVPixelBufferLockBaseAddress(frame,kCVPixelBufferLock_ReadOnly); CVPixelBufferLockBaseAddress(fed,0);
    const int width=MIN(_modelWidth,(int)CVPixelBufferGetWidth(frame)-begin.left), height=MIN(_modelHeight,(int)CVPixelBufferGetHeight(frame)-begin.top);
    const size_t has=CVPixelBufferGetBytesPerRowOfPlane(frame,0);
    vImage_Buffer from={(uint8_t *)CVPixelBufferGetBaseAddressOfPlane(frame,0)+begin.top*has+begin.left,(vImagePixelCount)height,(vImagePixelCount)width,has},
        to={CVPixelBufferGetBaseAddress(fed),(vImagePixelCount)height,(vImagePixelCount)width,CVPixelBufferGetBytesPerRow(fed)};
    const BOOL done=!vImageLookupTable_Planar8toPlanar16(&from,&to,_codes,kvImageNoFlags);
    // Beyond the film its edge goes on.
    uint16_t *rows=(uint16_t *)to.data;
    const size_t step=to.rowBytes/2;
    if (_modelWidth>width) for (int y=0;y<height;y++) for (int x=width;x<_modelWidth;x++) rows[y*step+x]=rows[y*step+width-1];
    for (int y=height;y<_modelHeight;y++) memcpy(rows+y*step,rows+(height-1)*step,_modelWidth*2);
    CVPixelBufferUnlockBaseAddress(fed,0); CVPixelBufferUnlockBaseAddress(frame,kCVPixelBufferLock_ReadOnly);
    return done;
}
// The same for colour, which is taken apart on the way: blue above red.
- (void)tonePlainly:(CVPixelBufferRef)frame as:(const SMPVVideo &)video beginning:(const Begin &)begin to:(CVPixelBufferRef)fed {
    if (_toned[0]!=video.c[0] || _toned[1]!=video.c[1]) {
        for (int i=0;i<256;i++) { const __fp16 value=i/255.f*video.c[0]+video.c[1]; memcpy(&_shades[i],&value,2); }
        _toned[0]=video.c[0]; _toned[1]=video.c[1];
    }
    CVPixelBufferLockBaseAddress(frame,kCVPixelBufferLock_ReadOnly); CVPixelBufferLockBaseAddress(fed,0);
    const uint8_t *from=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(frame,1);
    uint16_t *to=(uint16_t *)CVPixelBufferGetBaseAddress(fed);
    const size_t has=CVPixelBufferGetBytesPerRowOfPlane(frame,1), step=CVPixelBufferGetBytesPerRow(fed)/2;
    const int w=_modelWidth/2, h=_modelHeight/2, left=begin.left/2, top=begin.top/2;
    const int width=MIN(w,(int)CVPixelBufferGetWidthOfPlane(frame,1)-left), height=MIN(h,(int)CVPixelBufferGetHeightOfPlane(frame,1)-top);
    for (int y=0;y<h;y++) {
        uint16_t *blue=to+y*step, *red=to+(y+h)*step;
        if (y>=height) { memcpy(blue,blue-step,w*2); memcpy(red,red-step,w*2); continue; }
        const uint8_t *dots=from+(top+y)*has+left*2;
        for (int x=0;x<width;x++) { blue[x]=_shades[dots[x*2]]; red[x]=_shades[dots[x*2+1]]; }
        for (int x=width;x<w;x++) { blue[x]=blue[width-1]; red[x]=red[width-1]; }
    }
    CVPixelBufferUnlockBaseAddress(fed,0); CVPixelBufferUnlockBaseAddress(frame,kCVPixelBufferLock_ReadOnly);
}
- (id<MTLCommandBuffer>)feed:(CVPixelBufferRef)frame as:(const SMPVVideo &)video to:(CVPixelBufferRef)fed colour:(CVPixelBufferRef)colour {
    return [self feed:frame as:video beginning:{-_margin,_from-_above} to:fed colour:colour];
}
- (id<MTLCommandBuffer>)feed:(CVPixelBufferRef)frame as:(const SMPVVideo &)video beginning:(const Begin &)begin to:(CVPixelBufferRef)fed colour:(CVPixelBufferRef)colour {
    NSMutableArray *held=[NSMutableArray array];
    const BOOL ten=CVPixelBufferGetPixelFormatType(frame)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
    id<MTLTexture> y=[self textureOf:frame plane:0 format:ten ? MTLPixelFormatR16Unorm : MTLPixelFormatR8Unorm keep:held],
        c=[self textureOf:frame plane:1 format:ten ? MTLPixelFormatRG16Unorm : MTLPixelFormatRG8Unorm keep:held],
        to=[self textureOf:fed plane:0 format:MTLPixelFormatR16Float keep:held];
    if (!y || !c || !to) return nil;
    id<MTLCommandBuffer> command=[_queue commandBuffer];
    const aside::Shift shift=PPAsideOf(frame);
    if (shift.any()) {
        if (!_righter) _righter=[[PPRighter alloc] initWithDevice:_device];
        if ([_righter right:y colour:c as:video by:shift on:command]) { y=_righter.light; c=_righter.colour; }
    }
    [self encode:_feed from:@[y,c] to:to video:video rows:_modelHeight beginning:begin on:command];
    if (colour) {
        id<MTLTexture> tones=[self textureOf:colour plane:0 format:MTLPixelFormatR16Float keep:held];
        if (!tones) return nil;
        [self encode:_feedColour from:@[y,c] to:tones video:video rows:_modelHeight/2 beginning:{begin.left/2,begin.top/2} on:command];
    }
    [command addCompletedHandler:^(id<MTLCommandBuffer> done) { [held removeAllObjects]; }];
    [command commit];
    return command;
}
// A film that was sharpened has bright rims beside its lines. Most have none, and are only looked at twice a second.
- (void)lookForRims:(CVPixelBufferRef)fed {
    if (_since++%12 || _rimming || _parts!=1 || _margin || CVPixelBufferLockBaseAddress(fed,kCVPixelBufferLock_ReadOnly)) return;
    const __fp16 *film=(const __fp16 *)CVPixelBufferGetBaseAddress(fed);
    auto half=std::make_shared<rims::Half>();
    if (film) half->shrink(film,CVPixelBufferGetBytesPerRow(fed)/2,_width,_height,0,_height/2);
    CVPixelBufferUnlockBaseAddress(fed,kCVPixelBufferLock_ReadOnly);
    if (!film) return;
    _rimming=YES;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY,0),^{
        auto shares=std::make_shared<std::vector<int>>();
        half->find(shares.get());
        dispatch_async(self->_work,^{ self->_seen.add(*shares); self->_rimming=NO; });
    });
}
// They go before the network sees the film, in all that it is given.
- (void)rimless:(CVPixelBufferRef)fed by:(float)much {
    if (!(much>0) || _parts!=1 || _margin) { _halves.clear(); return; }
    if (CVPixelBufferLockBaseAddress(fed,0)) return;
    if (__fp16 *film=(__fp16 *)CVPixelBufferGetBaseAddress(fed)) {
        constexpr int parts=4;
        const size_t step=CVPixelBufferGetBytesPerRow(fed)/2;
        const int width=_modelWidth, height=_modelHeight, rows=height/2;
        _halves.resize(parts);
        rims::Half *halves=_halves.data();
        dispatch_apply(parts,DISPATCH_APPLY_AUTO,^(size_t i) { halves[i].look(film,step,width,height,rows*(int)i/parts,rows*(int)(i+1)/parts); });
        dispatch_apply(parts,DISPATCH_APPLY_AUTO,^(size_t i) { rims::take(halves[i],much,film,step,2*(rows*(int)i/parts),2*(rows*(int)(i+1)/parts)); });
    }
    CVPixelBufferUnlockBaseAddress(fed,0);
}
// How soft the film is, looked at again twice a second and when another scene begins. A picture that is black or all of one colour doesn't tell, and then the
// next one is asked. Only the first time is waited for: after that the neural engine goes on meanwhile, and what is found counts from the next picture on.
- (void)fit:(CVPixelBufferRef)made to:(CVPixelBufferRef)fed {
    if (CVPixelBufferLockBaseAddress(fed,kCVPixelBufferLock_ReadOnly)) return;
    const uint8_t *film=(const uint8_t *)CVPixelBufferGetBaseAddress(fed);
    const size_t few=CVPixelBufferGetBytesPerRow(fed);
    const auto light=[&](int x,int y) { return (float)((const __fp16 *)(film+y*few))[x]; };
    kept::Field field;
    if (film) {
        float now[kept::Spots];
        kept::spots(light,_width,_height,now);
        const BOOL cut=kept::cut(_spots,now);
        _another|=cut;
        const float much=cut || _since%240==0 ? _seen.much() : _much;
        // What stands still from before would have another amount than what is new.
        if (std::fabs(much-_much)>.05f) { _much=much; _renew=YES; }
        std::copy(now,now+kept::Spots,_spots);
        if (!_looking && (_another || !_fit.any() || _looked>=12) && !CVPixelBufferLockBaseAddress(made,kCVPixelBufferLock_ReadOnly)) {
            const uint8_t *large=(const uint8_t *)CVPixelBufferGetBaseAddress(made);
            const size_t many=CVPixelBufferGetBytesPerRow(made);
            if (large) field=kept::look(light,[&](int x,int y) { return (float)((const __fp16 *)(large+y*many))[x]; },_width,_height);
            CVPixelBufferUnlockBaseAddress(made,kCVPixelBufferLock_ReadOnly);
        }
    }
    CVPixelBufferUnlockBaseAddress(fed,kCVPixelBufferLock_ReadOnly);
    _looked++;
    if (!field.w) return;
    const BOOL another=_another;
    _another=NO; _looked=0;
    if (!_fit.any()) { _fit=kept::measure(field); return; }
    _looking=YES;
    auto shared=std::make_shared<kept::Field>(std::move(field));
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY,0),^{
        const kept::Fit now=kept::measure(*shared);
        // What another scene shows is taken as it is.
        dispatch_async(self->_work,^{ self->_fit=kept::settled(another ? kept::Fit() : self->_fit,now); self->_looking=NO; [self forgetLast]; });
    });
}
// What the network for anime took for something else is given back. Nil where nothing has to be waited for. That network needs no colour of its own, so where
// others give it, a second small one beside it says where the film is painted, and where it is better as it is.
- (id<MTLCommandBuffer>)keep:(SMPVLarger *)larger made:(CVPixelBufferRef)made paint:(CVPixelBufferRef)paint to:(CVPixelBufferRef)fed {
    if (!_keeper || _parts!=1 || _margin || _scale!=2) return nil;
    [self fit:made to:fed];
    larger.noise=_fit.noise;
    if (!_fit.any()) return nil;
    NSMutableArray *held=[NSMutableArray array];
    id<MTLTexture> film=[self textureOf:fed plane:0 format:MTLPixelFormatR16Float keep:held];
    id<MTLCommandBuffer> command=[_queue commandBuffer];
    id<MTLTexture> painted=paint ? [self textureOf:paint plane:0 format:MTLPixelFormatR16Float keep:held] : nil;
    if (![_keeper keep:larger.luma to:film paint:painted as:_fit lines:_lines on:command]) return nil;
    [command addCompletedHandler:^(id<MTLCommandBuffer> done) { [held removeAllObjects]; }];
    return command;
}
// Brightness alone is ready as it is. Three colours become brightness first.
- (SMPVLarger *)collect:(CVPixelBufferRef)out tint:(CVPixelBufferRef)tint as:(const SMPVVideo &)video {
    NSMutableArray *held=[NSMutableArray array];
    id<MTLTexture> planes=[self textureOf:out plane:0 format:MTLPixelFormatR16Float keep:held];
    if (!planes) return nil;
    SMPVLarger *larger=[SMPVLarger new];
    larger.scale=1; larger.width=_width*_scale; larger.height=_height*_scale;
    if (_margin) { larger.rows=_modelHeight*_scale; larger.margin=_margin*_scale; larger.from=_from*_scale; larger.above=_above*_scale; }
    // The network for anime learned its colour a little beside the lines. The film's own, led by the crisp light, is closer (31 December).
    larger.leads=_leads;
    if (tint && !larger.leads) {
        larger.tint=[self textureOf:tint plane:0 format:MTLPixelFormatR16Float keep:held]; larger.tintRows=_modelHeight;
        [held addObject:(__bridge id)tint];
    }
    if (_parts==1 || _margin) { [held addObject:(__bridge id)out]; larger.luma=planes; larger.keep=held; return larger; }
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR16Float width:_width*_scale height:_height*_scale mipmapped:NO];
    d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite; d.storageMode=MTLStorageModePrivate;
    larger.luma=[_device newTextureWithDescriptor:d];
    if (!larger.luma) return nil;
    id<MTLCommandBuffer> command=[_queue commandBuffer];
    [self encode:_collect from:@[planes] to:larger.luma video:video rows:_modelHeight*_scale on:command];
    [command commit]; [command waitUntilCompleted];
    return command.status==MTLCommandBufferStatusCompleted ? larger : nil;
}
- (BOOL)isPlain:(CVPixelBufferRef)frame { return _parts==1 && CVPixelBufferGetPixelFormatType(frame)==kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange && !PPAsideOf(frame).any(); }
- (void)predict:(CVPixelBufferRef)frame done:(void (^)(SMPVLarger *))done {
    const double asked=CACurrentMediaTime();
    // Once for all that is done with it, for how the film's colours are shifted can be found out meanwhile.
    const BOOL plain=[self isPlain:frame];
    _asked.push_back(asked);
    CVPixelBufferRef fed=_fed[_turn^=1], colour=_fedColour[_turn];
    // Starts right away. The graphics chip may be drawing, and the neural engine shouldn't have to wait for that.
    id<MTLCommandBuffer> feeding=plain ? nil : [self feed:frame as:SMPVVideoOf(frame) to:fed colour:colour];
    CVPixelBufferRetain(frame);
    dispatch_async(_work,^{ @autoreleasepool {
        [self make:frame plainly:plain by:feeding to:fed colour:colour asked:asked done:done];
        CVPixelBufferRelease(frame);
    }});
}
// All of a picture, on _work.
- (void)make:(CVPixelBufferRef)frame plainly:(BOOL)plain by:(id<MTLCommandBuffer>)feeding to:(CVPixelBufferRef)fed colour:(CVPixelBufferRef)colour asked:(double)asked done:(void (^)(SMPVLarger *))done {
    const SMPVVideo video=SMPVVideoOf(frame);
    [feeding waitUntilCompleted];
    const double began=CACurrentMediaTime();
    const BOOL ready=plain ? [self feedPlainly:frame as:video beginning:{} to:fed] : feeding.status==MTLCommandBufferStatusCompleted;
    if (ready && plain && colour) [self tonePlainly:frame as:video beginning:{} to:colour];
    if (ready && _leads) { [self lookForRims:fed]; [self rimless:fed by:_much]; }
    CVPixelBufferRef tint=NULL, out=ready ? [self run:_model on:fed colour:colour tint:&tint] : NULL;
    SMPVLarger *larger=out ? [self collect:out tint:tint as:video] : nil;
    const double took=(CACurrentMediaTime()-began)*1000;
    id<MTLCommandBuffer> keeping=larger ? [self keep:larger made:out paint:tint to:fed] : nil;
    if (out) CVPixelBufferRelease(out);
    if (tint) CVPixelBufferRelease(tint);
    [self give:larger of:frame after:keeping asked:asked work:took done:done];
}
// Hands it over once the graphics chip is done with it. Meanwhile the neural engine goes on with the next picture, and they still come in their order, for each
// one goes this way. What only a part of a picture took says nothing about the others, so there `took` is less than 0.
- (void)give:(SMPVLarger *)larger of:(CVPixelBufferRef)frame after:(id<MTLCommandBuffer>)keeping asked:(double)asked work:(double)took done:(void (^)(SMPVLarger *))done {
    if (_small) { _last=_renew ? nil : larger; self.lastFrame=_last ? frame : NULL; }
    _renew=NO;
    void (^finish)(void)=^{
        self->_back++;
        dispatch_async(dispatch_get_main_queue(),^{
            [self finish:asked work:took];
            if (!self->_stopped) done(larger);
        });
    };
    if (!keeping) { [_keeping waitUntilCompleted]; _keeping=nil; finish(); return; }
    [keeping addCompletedHandler:^(id<MTLCommandBuffer> kept) {
        const double spent=MAX(0.,kept.GPUEndTime-kept.GPUStartTime)*1000;
        if (took>=0) dispatch_async(dispatch_get_main_queue(),^{ self->_finishing=usual(self->_finishes,spent); });
        finish();
    }];
    [keeping commit];
    _keeping=keeping;
}

#pragma mark - Only what is new

- (CGSize)windowsFor { return CGSizeMake(_modelWidth,_modelHeight); }
- (SMPVFrameStage *)stageForWindows {
    if (!_leads || !_model || _parts!=1 || _margin || _scale!=2) return nil;
    const int w=windows::side(_modelWidth), h=windows::side(_modelHeight);
    SMPVFrameStage *small=w<_modelWidth && h<_modelHeight ? [[SMPVFrameStage alloc] initBeside:self width:w height:h bits:10] : nil;
    return small && small->_modelWidth==w && small->_modelHeight==h && small->_scale==_scale && small->_keeper && [small warmUp] ? small : nil;
}
- (void)useWindowsOf:(SMPVFrameStage *)small {
    _hasWindows=small!=nil;
    dispatch_async(_work,^{ self->_small=small; if (!small) [self forgetLast]; });
}
// The next picture is made as a whole. Its parts would get finished in another way than the rest, which is from before.
- (void)forgetLast { _last=nil; self.lastFrame=NULL; }
- (void)setLastFrame:(CVPixelBufferRef)frame {
    if (frame) CVPixelBufferRetain(frame);
    if (_lastFrame) CVPixelBufferRelease(_lastFrame);
    _lastFrame=frame;
}
- (void)enlarge:(CVPixelBufferRef)frame windows:(NSData *)data on:(CVPixelBufferRef)before done:(void (^)(SMPVLarger *))done {
    const double asked=CACurrentMediaTime();
    _asked.push_back(asked);
    CVPixelBufferRef fed=_fed[_turn^=1], colour=_fedColour[_turn];
    CVPixelBufferRetain(frame); CVPixelBufferRetain(before);
    dispatch_async(_work,^{ @autoreleasepool {
        id<MTLCommandBuffer> command=[self->_queue commandBuffer];
        // It made something else since, or nothing came of that one. Then there is no rest to go with these parts.
        SMPVLarger *larger=self->_small && self->_last && self->_lastFrame==before ? [self change:self->_last at:data of:frame on:command] : nil;
        if (larger) [self give:larger of:frame after:command asked:asked work:-1 done:done];
        else {
            const BOOL plain=[self isPlain:frame];
            [self make:frame plainly:plain by:plain ? nil : [self feed:frame as:SMPVVideoOf(frame) to:fed colour:colour] to:fed colour:colour asked:asked done:done];
        }
        CVPixelBufferRelease(frame); CVPixelBufferRelease(before);
    }});
}
// The picture before with these parts made anew. Nil where that can't be done.
- (SMPVLarger *)change:(SMPVLarger *)before at:(NSData *)data of:(CVPixelBufferRef)frame on:(id<MTLCommandBuffer>)command {
    SMPVFrameStage *small=_small;
    const SMPVVideo video=SMPVVideoOf(frame);
    const BOOL plain=[self isPlain:frame];
    NSMutableArray *held=[NSMutableArray array], *used=[NSMutableArray arrayWithObject:before];
    CVPixelBufferRef out=NULL;
    if (!_results || CVPixelBufferPoolCreatePixelBuffer(NULL,_results,&out) || !out) return nil;
    [held addObject:CFBridgingRelease(out)];
    id<MTLTexture> whole=[self textureOf:out plane:0 format:MTLPixelFormatR16Float keep:held];
    if (!whole || whole.width!=before.luma.width || whole.height!=before.luma.height) return nil;
    id<MTLBlitCommandEncoder> rest=[command blitCommandEncoder];
    [rest copyFromTexture:before.luma sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0) sourceSize:MTLSizeMake(whole.width,whole.height,1)
                toTexture:whole destinationSlice:0 destinationLevel:0 destinationOrigin:MTLOriginMake(0,0,0)];
    [rest endEncoding];
    const windows::Window *all=(const windows::Window *)data.bytes;
    for (size_t i=0;i<data.length/sizeof(windows::Window);i++) {
        const windows::Window &window=all[i];
        const Begin begin={window.left,window.top};
        CVPixelBufferRef fed=[small feedAs:&small->_feeds width:small->_modelWidth height:small->_modelHeight], colour=_colourIn ? [small feedAs:&small->_tones width:small->_modelWidth/2 height:small->_modelHeight] : NULL;
        if (fed) [used addObject:CFBridgingRelease(fed)];
        if (colour) [used addObject:CFBridgingRelease(colour)];
        if (!fed || (_colourIn && !colour)) return nil;
        if (plain) {
            if (![small feedPlainly:frame as:video beginning:begin to:fed]) return nil;
            if (colour) [small tonePlainly:frame as:video beginning:begin to:colour];
        } else {
            id<MTLCommandBuffer> feeding=[small feed:frame as:video beginning:begin to:fed colour:colour];
            [feeding waitUntilCompleted];
            if (feeding.status!=MTLCommandBufferStatusCompleted) return nil;
        }
        [small rimless:fed by:_much];
        CVPixelBufferRef tint=NULL, made=[small run:small->_model on:fed colour:colour tint:&tint];
        if (tint) [used addObject:CFBridgingRelease(tint)];
        if (!made) return nil;
        [used addObject:CFBridgingRelease(made)];
        id<MTLTexture> part=[self textureOf:made plane:0 format:MTLPixelFormatR16Float keep:used], film=[self textureOf:fed plane:0 format:MTLPixelFormatR16Float keep:used];
        id<MTLTexture> painted=tint ? [self textureOf:tint plane:0 format:MTLPixelFormatR16Float keep:used] : nil;
        if (!part || !film || (_fit.any() && ![small->_keeper keep:part to:film paint:painted as:_fit lines:_lines on:command])) return nil;
        id<MTLBlitCommandEncoder> change=[command blitCommandEncoder];
        [change copyFromTexture:part sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake((window.part.x-window.left)*2,(window.part.y-window.top)*2,0) sourceSize:MTLSizeMake(window.part.width*2,window.part.height*2,1)
                      toTexture:whole destinationSlice:0 destinationLevel:0 destinationOrigin:MTLOriginMake(window.part.x*2,window.part.y*2,0)];
        [change endEncoding];
    }
    SMPVLarger *larger=[SMPVLarger new];
    larger.luma=whole; larger.scale=before.scale; larger.offset=before.offset; larger.width=before.width; larger.height=before.height; larger.leads=before.leads; larger.noise=_fit.noise;
    larger.keep=held;
    [command addCompletedHandler:^(id<MTLCommandBuffer> done) { [used removeAllObjects]; }];
    return larger;
}
// Room for what goes into the network for a window. The graphics chip reads it again after that, so each one has its own.
- (CVPixelBufferRef)feedAs:(CVPixelBufferPoolRef *)pool width:(int)w height:(int)h CF_RETURNS_RETAINED {
    if (!*pool) CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)@{(__bridge id)kCVPixelBufferWidthKey:@(w),(__bridge id)kCVPixelBufferHeightKey:@(h),
        (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_OneComponent16Half),(__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES},pool);
    CVPixelBufferRef made=NULL;
    if (*pool) CVPixelBufferPoolCreatePixelBuffer(NULL,*pool,&made);
    return made;
}
@end
