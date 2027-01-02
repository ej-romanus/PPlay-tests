#import "SMPVEnhancedHDR.h"
#import <Metal/Metal.h>
#import "SMPVMetalGraph.h"
#import "SMPVFrameStage.h"
#import "SMPVLift.h"
#import "PPFrameTextures.h"
#import "PPFollower.h"
#if __has_include(<MetalFX/MetalFX.h>)
#import <MetalFX/MetalFX.h>
#endif
#import "SMPVDolbyOutput.h"
#import <QuartzCore/QuartzCore.h>
#include <atomic>
#include <deque>
#include <map>
#include "PlaybackPolicy.h"
#include "PPChanges.h"
#include "PPWindows.h"
#include "PPBars.h"
#include "PPShares.h"
#import "PPRighter.h"

// Linear Display P3 throughout. Limit detail to the local range, never to SDR white.
static const char *source = R"metal(
#include <metal_stdlib>
using namespace metal;
struct Vertex { float4 pos [[position]]; float2 uv; };
vertex Vertex fullscreen(uint i [[vertex_id]]) {
    float2 uv=float2((i<<1)&2,i&2);
    return {float4(uv*float2(2,-2)+float2(-1,1),0,1),uv};
}
struct Colours { float brightness, contrast, saturation, gamma, across, up; uint on; float grain; uint picture; };
// The same sums as mpv's, on the values that the film is stored in.
float3 adjusted(float3 c, constant Colours &by) {
    const float y=dot(c,float3(.2126,.7152,.0722));
    const float2 d=float2((c.b-y)/1.8556,(c.r-y)/1.5748)*by.saturation;
    const float2 t=float2(d.x*by.across-d.y*by.up,d.x*by.up+d.y*by.across);
    const float red=y+t.y*1.5748, blue=y+t.x*1.8556;
    c=float3(red,(y-red*.2126-blue*.0722)/.7152,blue)*by.contrast+by.brightness;
    return pow(max(c,0.),by.gamma);
}
// HDR is kept as light, with 1 for 100 nits. The sums are for how bright it looks.
float3 looks(float3 light) {
    const float3 p=pow(max(light,0.)/100,.1593017578125);
    return pow((.8359375+18.8515625*p)/(1+18.6875*p),78.84375);
}
float3 lit(float3 look) {
    const float3 p=pow(saturate(look),1/78.84375);
    return pow(max(p-.8359375,0.)/(18.8515625-18.6875*p),1/.1593017578125)*100;
}
float3 coloured(float3 c, bool hdr, constant Colours &by) { return !by.on ? c : hdr ? lit(adjusted(looks(c),by)) : adjusted(c,by); }
// A film in eight bits goes from one brightness to the next in steps, and lifting or a shader makes those larger. A dot becomes the average
// of four somewhere around it where all of them are almost like it, so a sky has no edges in it. Where only their average is like it there is
// fine texture, and that stays.
float3 unstepped(texture2d<float> frame, sampler s, float2 uv, float2 place, float most) {
    const float3 c=frame.sample(s,uv).rgb;
    if (most<=0) return c;
    const float angle=6.2831853*fract(52.9829189*fract(dot(place,float2(.06711056,.00583715)))), far=fract(52.9829189*fract(dot(place+47,float2(.00583715,.06711056))));
    const float2 size=float2(frame.get_width(),frame.get_height()), o=float2(cos(angle),sin(angle))*far*size.x/120;
    const float3 a=frame.sample(s,uv+o/size).rgb, b=frame.sample(s,uv-o/size).rgb, d=frame.sample(s,uv+float2(-o.y,o.x)/size).rgb, e=frame.sample(s,uv+float2(o.y,-o.x)/size).rgb;
    const float3 off=max(max(abs(a-c),abs(b-c)),max(abs(d-c),abs(e-c)));
    return max(off.r,max(off.g,off.b))<most ? (a+b+d+e)/4 : c;
}
// Grain like a film's, hardly larger than a dot, a little coloured and another in every picture. Compression takes the film's own off. Black and white
// have none.
float3 chance(int2 at,uint picture) {
    uint v=uint(at.x)*0x9e3779b1u^uint(at.y)*0x85ebca77u^picture*0xc2b2ae3du;
    v=(v^(v>>15))*0x2c1b3c6du; v=(v^(v>>12))*0x297a2d39u; v^=v>>15;
    return float3(uint3(v,v>>10,v>>20)&uint3(1023,1023,4095))/float3(1023,1023,4095)-.5;
}
float3 grained(float3 c, float2 place, constant Colours &by) {
    if (by.grain<=0) return c;
    const int2 at=int2(place);
    float3 sum=0;
    for (int j=-1;j<=1;j++) for (int i=-1;i<=1;i++) sum+=chance(at+int2(i,j),by.picture)*(i ? .25 : 1)*(j ? .25 : 1);
    const float y=saturate(dot(c,float3(.2126,.7152,.0722)));
    // The first number makes the sum of nine as large as one that is 1 from the middle. Red and blue go their own way by half as much.
    return c+3.08*(sum.x+float3(.5,0,.5)*float3(sum.y,0,sum.z))*by.grain*(.6+1.6*y*(1-y))*smoothstep(0.,.04,y)*(1-smoothstep(.92,1.,y));
}
fragment half4 enhance(Vertex v [[stage_in]], texture2d<float> frame [[texture(0)]],
                       constant uint &effect [[buffer(0)]], constant Colours &by [[buffer(1)]], constant float &step [[buffer(2)]]) {
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    float2 dx=float2(1.0/frame.get_width(),0), dy=float2(0,1.0/frame.get_height());
    float3 c=frame.sample(s,v.uv).rgb;
    if (effect==3) return half4(half3(coloured(c,true,by)),1);
    // The screen gets ten bits. A fine pattern hides the step to them.
    if (effect==5) return half4(half3(grained(coloured(unstepped(frame,s,v.uv,floor(v.pos.xy),step),false,by),v.pos.xy,by)+(fract(52.9829189*fract(dot(floor(v.pos.xy),float2(.06711056,.00583715))))-.5)/1023),1);
    float3 a=frame.sample(s,v.uv-dx).rgb, b=frame.sample(s,v.uv+dx).rgb;
    float3 d=frame.sample(s,v.uv-dy).rgb, e=frame.sample(s,v.uv+dy).rgb;
    float3 low=min(c,min(min(a,b),min(d,e))), high=max(c,max(max(a,b),max(d,e)));
    float3 luma=float3(.229,.692,.079);
    float y=max(dot(c,luma),0.0);
    float contrast=dot(high-low,luma)/(.04+y);
    float gain=effect==2 ? -.55*(1-smoothstep(.04,.36,contrast)) :
               (effect==1 ? .95 : .48)/(1+contrast);
    float detail=dot(c-(a+b+d+e)*.25,luma);
    float scale=1+clamp(gain*detail/(.01+y),-.16,.16);
    return half4(half3(coloured(clamp(c*scale,low,high),true,by)),1);
}
// Apple presents the video untouched. Only a small neutral shadow on the
// darker side of edges is composited over it. Flat pixels stay transparent.
fragment half4 edgeMask(Vertex v [[stage_in]], texture2d<float> filtered [[texture(0)]],
                        texture2d<float> original [[texture(1)]], constant uint &effect [[buffer(0)]]) {
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    // In source-metadata mode store the signed residual in the hidden render
    // target. Both samples use identical coordinates before resampling.
    bool sourceMode=effect>=8;
    uint kind=effect%8;
    if (kind==4) return half4(0);
    float2 dx=float2(1.0/original.get_width(),0),dy=float2(0,1.0/original.get_height());
    float3 weights=float3(.229,.692,.079);
    float y=max(0.,dot(original.sample(s,v.uv).rgb,weights));
    float3 neighbours=original.sample(s,v.uv+dx).rgb+original.sample(s,v.uv-dx).rgb+
                      original.sample(s,v.uv+dy).rgb+original.sample(s,v.uv-dy).rgb;
    float edge=(dot(neighbours,weights)*.25-y)/(.04+y);
    float residual=(y-dot(filtered.sample(s,v.uv).rgb,weights))/(.04+y);
    float alpha=kind==3 ? residual*.55*smoothstep(.002,.08,abs(edge)) :
                (kind==2 ? -edge*.12 : edge*(kind==1 ? .36 : .20));
    if (!isfinite(alpha)) return half4(0);
    if (sourceMode) return half4(half(clamp(-alpha*100.,-4.,4.)),0,0,1);
    return half4(0,0,0,half(clamp(alpha,0.,.04)));
}
)metal";

// What the shaders made last, and of what. While nothing here changes, it needn't be made again.
struct Filled {
    NSUInteger number; const void *graph, *larger, *texture, *scaler; bool bypass, waits, follows;
    bool operator==(const Filled &o) const { return number==o.number && graph==o.graph && larger==o.larger && texture==o.texture && scaler==o.scaler && bypass==o.bypass && waits==o.waits && follows==o.follows; }
    // Whether it will do. One that is made isn't made again for the sake of colour that follows light, or of the time that takes.
    bool serves(Filled o) const { o.follows=follows; return *this==o; }
};

// What the shaders made of a picture before it was due. Its texture goes back to the others when nobody needs it anymore.
@interface SMPVWork : NSObject {
@public
    Filled fill;
}
@property(nonatomic,strong) id<MTLTexture> texture;
@property(nonatomic,strong) NSMutableArray<id<MTLTexture>> *others;
@property(nonatomic) BOOL done, failed;
@end
@implementation SMPVWork
- (void)dealloc { if (_texture) @synchronized(_others) { [_others addObject:_texture]; } }
@end

// A frame that is ready to be drawn, and the enlarged brightness that belongs to it.
@interface SMPVPicture : NSObject
@property(nonatomic) CVPixelBufferRef frame;
@property(nonatomic) CMTime time;
@property(nonatomic) bars::Cut cut;                      // the black that isn't in it any more
@property(nonatomic,strong) SMPVLarger *larger;
@property(nonatomic) NSUInteger number;                 // the same for pictures that are the same
@property(nonatomic) BOOL again, done;                  // like the one before, and ready to be drawn
@property(nonatomic,weak) SMPVFrameStage *worker;       // what it was given to
@property(nonatomic,strong) NSMutableArray<SMPVPicture *> *repeats;     // those that are like it and wait for it
@property(nonatomic,strong) SMPVWork *work;
@property(nonatomic) NSUInteger flow;                   // changes when the film goes on from another place
@property(nonatomic) BOOL soon;                         // shows as soon as it is ready, whenever it is due
@property(nonatomic,strong) NSData *areas;              // where only a part of it is new
@property(nonatomic,strong) NSData *windows;            // the same for the network for anime (PPWindows.h), and the picture that the rest comes from
@property(nonatomic,strong) SMPVPicture *base;
@property(nonatomic) BOOL alone;                        // so little that the graphics chip does it by itself
@property(nonatomic) NSUInteger on;                     // and the number of the picture that the rest comes from
@property(nonatomic) BOOL passed;                       // shown without what the neural engine makes or would have made of it
@property(nonatomic) BOOL once;                         // the one on the screen once more, which is over when another shows
@property(nonatomic,strong) NSArray<SMPVPicture *> *behind;     // those that are given to it after this one
@end
@implementation SMPVPicture
- (instancetype)init {
    static NSUInteger made;
    if ((self=[super init])) _number=++made;
    return self;
}
- (void)setFrame:(CVPixelBufferRef)frame {
    if (frame) CVPixelBufferRetain(frame);
    if (_frame) CVPixelBufferRelease(_frame);
    _frame=frame;
}
- (void)dealloc { if (_frame) CVPixelBufferRelease(_frame); }
@end

@implementation SMPVEnhancedHDR {
    AVPlayerItem *_item;
    AVPlayerItemVideoOutput *_output, *_raw;
    CMTime _frameTime, _rawTime;
    CVPixelBufferRef _rawFrame;
    double _syncDeadline;
    id<MTLRenderPipelineState> _mask;
    NSUInteger _modeGeneration;
    AVPlayerLayer *_base;
    CAMetalLayer *_surface;
    CADisplayLink *_link;
    id<MTLCommandQueue> _queue;
    id<MTLRenderPipelineState> _pipeline;
    PPFrameTextures *_textures;
    CVPixelBufferRef _frame;
    void (^_failure)(void);
    BOOL _dirty, _byPicture;                // each picture of the film is drawn when its turn comes, and none is made long before
    BOOL _oneEach;                          // in either way the clock can come once for each of them
    playback::Behind _behind;               // when one was still waiting although it was due
    playback::Held _held;                   // when something else had the neural engine for too long
    NSMutableArray<SMPVPicture *> *_out;    // what it has, in their order
    NSUInteger _without;                    // how many were shown without it for that
    void (^_asked)(CGImageRef);          // for the picture as it is drawn
    std::deque<double> _started;    // when each frame that is not done yet began
    double _lead, _lastPicture, _checked, _spent;
    int _timed;
    NSArray<NSArray<NSString *> *> *_sizes;
    int _size;
    playback::Adaptive _adaptive;
    SMPVMetalGraph *_graph;
    CGColorSpaceRef _space;
    float _appleGamma;                      // of those colours
    id _dolby;
    AVSampleBufferDisplayLayer *_dolbyLayer;
    void (^_dolbyFallback)(void);
    NSUInteger _late, _waiting;
    id<MTLTexture> _filtered, _target;
    NSUInteger _ticket;
    dispatch_queue_t _compiler, _asker;
    double _lastTime, _stale, _fps;
    // Work outside the shaders. A frame goes through it first and is drawn when it comes back.
    SMPVFrameStage *_enlarger, *_motion;
    SMPVFrameStage *_shifted;       // the same as _enlarger for another share of the picture, which takes its place once it was tried out
    __weak SMPVFrameStage *_leaving;    // the one before, which may still have pictures. They come back before those of the next
    // The same as _enlarger for the film without its black bars, or with them while those are left out. Both stay ready, because a film can change its shape.
    SMPVFrameStage *_other;
    BOOL _otherStarting, _otherFailed;
    bars::Watch _bars;
    aside::Watch _asides;               // how far the film's red and blue lie beside its green
    NSUInteger _look;                   // the last time that a picture which stands still was looked at for that
    PPRighter *_righter;
    bars::Cut _cut;                     // of the picture that shows
    CVPixelBufferPoolRef _narrow;       // for pictures without their bars
    CGSize _narrowSize; OSType _narrowForm;
    BOOL _shifting, _trying; double _shiftedAt;     // while it is prepared, while it is tried out, and since when it could be
    PPShares _tried;
    NSDictionary *_toldTimes;       // what was kept of it last
    NSUInteger _dropsThen;          // when the shares were looked at last
    NSUInteger _lateThen, _leftThen;    // late or left out, and only left out, when the set was weighed last
    NSMutableArray<SMPVPicture *> *_ready;
    SMPVPicture *_before;
    SMPVPicture *_unlike;           // the newest that differs from the one before it
    NSUInteger _number;
    Filled _filled;                 // what is in _filtered
    SMPVLarger *_larger;
    CMTime _takenTime;
    // Shaders with a lot to do work a few pictures ahead, so that nothing is seen of a graphics chip that is busy for a moment.
    NSUInteger _tardy;              // pictures that came to the screen after their time
    int _weighed, _atBest;          // how often it was weighed, and how often it had all there is
    NSUInteger _covered, _uneven, _slight;  // that were never seen, because the next was there already, and that stayed longer or shorter than they should, or a little
    double _went, _often; NSUInteger _taken;    // how long it has come for, how long of that more often than there are pictures, and how many pictures there were
    NSUInteger _calls, _stocked, _hurries; double _clock;   // of the clock, how many of them with pictures made ahead, how often it had to come more often, and how often it comes
    double _call;       // from one to the next, in seconds: the shorter of the last two, because after a pause it still comes slowly once
    double _shownAt, _shownFor;     // when the last one came to the screen, and its place in the film
    playback::Beat _beat; double _place;    // of the film, and where the picture that shows is in it
    BOOL _preparing;                // the set that was asked for isn't ready yet
    int _ahead, _working;           // how many pictures, and how many are being worked on
    BOOL _always, _heavy, _fresh;            // whether these shaders are, and whether the next picture is the first from another place
    BOOL _unable;                   // something went wrong with that
    playback::Rest _rest; double _fastest;  // of the clock, and what the screen can do
    float _toneFrom; double _toneSince;     // while the gamma goes from one to another: where it began, and when
    BOOL _leaves;                   // it fades out, and ends after that
    double _screenTime, _screenStep;    // where in the film the screen was last, and how far ahead of the clock that was
    double _workDelay;              // from handing over a picture until the shaders are done with it, in seconds
    NSUInteger _flow;
    NSMutableArray<id<MTLTexture>> *_spare;
    SMPVWork *_work, *_newest;      // for the picture that shows, and the one that was begun last
    changes::Drawn _seen;          // what the newest picture was made of, for the next to be compared with
    BOOL _alone;                    // of the picture that shows
    BOOL _otherLines;               // the picture that shows was made before the slider "Lines" was moved
    NSUInteger _linesFrom;          // what has a later number than this was made after that
    BOOL _inPart;                   // whether only what changed is drawn
    BOOL _follows;                  // whether there is time for colour that follows light
    playback::Breather _rested;     // since there wasn't
    double _worked; NSUInteger _counted;    // milliseconds of the graphics chip, and for how many pictures
    double _drawnUntil;             // when the graphics chip was done with the picture before
    double _whole;                  // milliseconds that the graphics chip would take for a whole picture by itself, from those in part
    id<MTLCommandQueue> _shows;     // so that showing one doesn't wait for work on the next
    NSUInteger _stageTicket;
    BOOL _stageStarting, _motionFailed;
    playback::Between _between;     // whether there is time for pictures in between beside the network for anime
    playback::Smoother _smoother;   // and by themselves
    playback::Breather _unfilled;   // while the film plays faster, and there isn't at that speed
    BOOL _endsBetween, _pausesBetween;  // they go as soon as nothing is being worked on, for good or while it plays faster
    NSMutableSet<NSString *> *_failedEngines;   // networks that the neural engine can't do here
    int _engineFailures; double _engineFailed;  // how often it couldn't, and when last
    NSString *_engineWhy; int _engineReturns;   // why, and how often it came back after that
    BOOL _askingEngine;             // whether it is, beside the graphics chip
    NSUInteger _chipUntil;          // up to this picture the graphics chip does what the neural engine would have, because it wasn't there yet
    NSUInteger _changes;            // how often other shaders took over
    BOOL _hadShaders;               // there were some before, also when those have been let go of already
    int _eased, _easedByHeat;       // how often a lighter set took over, and how often because the device was hot
    NSString *_wantedStage;
    id _scaler;                     // MetalFX, for one pair of sizes
    id<MTLTexture> _scaled;
    SMPVLift *_lifting;             // an ordinary film in HDR
#ifdef SMPV_TEST_HDR
    id<MTLBuffer> _pixels;
#endif
}
+ (NSArray<NSString *> *)effects { return @[@"Fine detail",@"Strong detail",@"Smooth grain"]; }
+ (NSString *)directory {
#ifdef SMPV_TEST_HDR
    return @"resources/mpv/metal";
#else
    return [NSBundle.mainBundle.resourcePath stringByAppendingPathComponent:@"mpv/metal"];
#endif
}
- (instancetype)init {
    if ((self=[super init])) {
        _shownIn=CGRectNull; _takenTime=kCMTimeInvalid; _appleGamma=1.961f; _sharper=1;
#if TARGET_OS_IPHONE
        _inParts=UIDevice.currentDevice.userInterfaceIdiom==UIUserInterfaceIdiomPad;
#endif
    }
    return self;
}
- (void)setEffect:(NSUInteger)effect {
    ++_ticket; _chain=nil; _graph=nil; _filtered=nil; _status=nil; _sizes=nil; _filled={}; _heavy=_unable=_preparing=NO; _work=_newest=nil; _spare=nil;
    _effect=effect; _dirty=YES;
}
+ (id<MTLRenderPipelineState>)drawing:(NSString *)fragment as:(MTLPixelFormat)format on:(id<MTLDevice>)device {
    static id<MTLDevice> last;
    static id<MTLLibrary> library;
    static NSMutableDictionary<NSString *,id<MTLRenderPipelineState>> *made;
    @synchronized(self) {
        if (last!=device || !library) {
            last=device;
            library=[device newLibraryWithSource:[@(source) stringByAppendingString:SMPVLift.source] options:nil error:nil];
            made=[NSMutableDictionary dictionary];
        }
        NSString *key=[NSString stringWithFormat:@"%@ %lu",fragment,(unsigned long)format];
        if (made[key]) return made[key];
        MTLRenderPipelineDescriptor *desc=[MTLRenderPipelineDescriptor new];
        desc.vertexFunction=[library newFunctionWithName:@"fullscreen"];
        desc.fragmentFunction=[library newFunctionWithName:fragment];
        desc.colorAttachments[0].pixelFormat=format;
        if (!desc.vertexFunction || !desc.fragmentFunction) return nil;
        return made[key]=[device newRenderPipelineStateWithDescriptor:desc error:nil];
    }
}
static std::atomic<bool> prepared;
+ (BOOL)ready { return prepared; }
+ (void)prepare:(void (^)(void))done {
    static dispatch_queue_t line;
    static dispatch_once_t once;
    dispatch_once(&once,^{ line=dispatch_queue_create("app.smpv.hdr.prepare",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL,QOS_CLASS_USER_INITIATED,0)); });
    dispatch_async(line,^{
        if (!prepared) {
            id<MTLDevice> device=MTLCreateSystemDefaultDevice();
            if (device) {
                [self drawing:@"enhance" as:MTLPixelFormatBGR10A2Unorm on:device];
                [self drawing:@"enhance" as:MTLPixelFormatRGBA16Float on:device];
                [self drawing:@"edgeMask" as:MTLPixelFormatRGBA16Float on:device];
                (void)[[SMPVLift alloc] initWithDevice:device];
            }
            prepared=true;
            dispatch_async(dispatch_get_main_queue(),done);
            // Nothing here waits for these, only the shaders of the film.
            if (device) dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{ (void)[[PPFollower alloc] initWithDevice:device met:YES]; });
            return;
        }
        dispatch_async(dispatch_get_main_queue(),done);
    });
}
- (void)setLift:(double)lift { _lift=lift; _lifting.peak=lift; _dirty=YES; }
- (void)setSmooths:(BOOL)smooths { if (smooths!=_smooths) _dirty=YES; _smooths=smooths; }
- (void)setGrain:(float)grain { if (grain!=_grain) _dirty=YES; _grain=grain; }
- (void)setDrawn:(BOOL)drawn { if (drawn!=_drawn) _dirty=YES; _drawn=drawn; _lifting.drawn=drawn; }
- (void)setRecipe:(SMPVRecipe)recipe { if (memcmp(&recipe,&_recipe,sizeof(recipe))) _dirty=YES; _recipe=recipe; _lifting.recipe=recipe; }
- (void)setTints:(NSData *)tints {
    if (tints==_tints || [tints isEqualToData:_tints]) return;
    _tints=[tints copy]; _lifting.tints=tints; _dirty=YES;
}
- (double)liftedTo { return _lifting ? _lifting.most : 1; }
// The room changes with the screen's brightness, and begins to grow only once something is there that wants it. A step at a time
// goes unseen. A paused film is drawn once more instead.
- (void)followRoom {
    if (!_lifting || !_room) return;
    const double room=MAX(1.,_room()), apart=room-_lifting.room;
    if (_base.player.rate==0) {
        if (fabs(apart)>.02) { _lifting.room=room; _dirty=YES; }
    } else if (_dirty) _lifting.room+=fabs(apart)<.01 ? apart : apart*.2;
}
- (void)setComparing:(BOOL)value { _comparing=value; _dirty=YES; }
- (void)setRights:(BOOL)rights {
    if (rights==_rights) return;
    _rights=rights; _asides.clear();
    if (rights) {
        [PPRighter prepare:_queue.device ?: MTLCreateSystemDefaultDevice()];
        [self rightStill];
    } else {
        for (SMPVPicture *picture in _ready) PPSetAside(picture.frame,{});
        [self stillIs:aside::Shift()];
    }
    _dirty=YES;
}
// The picture that shows gets other colours, so nothing that was made of it counts any more.
- (void)stillIs:(const aside::Shift &)shift {
    if (!_frame || PPAsideOf(_frame)==shift) return;
    PPSetAside(_frame,shift);
    _larger=nil; _work=nil; _filled={}; _alone=NO; _unlike=nil; _seen.clear(); _dirty=YES;
}
// While a film stands still no other picture comes that could have its colours put back. So the one that shows is looked at by itself, which matters
// after a jump or a step into another shot, and when this is turned on just then.
- (void)rightStill { [self rightStill:++_look tries:40]; }
- (void)rightStill:(NSUInteger)look tries:(int)tries {
    if (!_rights || !_standard || _base.player.rate!=0 || look!=_look || tries<1) return;
    __weak SMPVEnhancedHDR *weakSelf=self;
    // It may still be on its way here, and what puts colours back is made ready the first time.
    if (!_frame || !PPRighter.ready) {
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,NSEC_PER_SEC/10),dispatch_get_main_queue(),^{ [weakSelf rightStill:look tries:tries-1]; });
        return;
    }
    CVPixelBufferRef frame=CVPixelBufferRetain(_frame);
    [SMPVEnhancedHDR measure:frame done:^(BOOL told,aside::Shift found) {
        SMPVEnhancedHDR *me=weakSelf;
        const aside::Shift had=PPAsideOf(frame);
        if (me && told && me->_rights && me->_look==look && me->_frame==frame && !aside::alike(had,found)) [me stillIs:found];
        CVPixelBufferRelease(frame);
    }];
}
// Away from the main thread, because it takes some milliseconds. What it finds comes back there.
+ (void)measure:(CVPixelBufferRef)frame done:(void (^)(BOOL told,aside::Shift found))done {
    static dispatch_queue_t line;
    static dispatch_once_t once;
    dispatch_once(&once,^{ line=dispatch_queue_create("app.smpv.hdr.aside",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL,QOS_CLASS_USER_INITIATED,0)); });
    CVPixelBufferRetain(frame);
    dispatch_async(line,^{
        aside::Shift found;
        const BOOL told=PPMeasureAside(frame,found);
        const aside::Shift one=found;
        CVPixelBufferRelease(frame);
        dispatch_async(dispatch_get_main_queue(),^{ done(told,one); });
    });
}
// How far this picture's red and blue lie beside its green, by what its shot was like until now. Of each shot a few are looked at for that, which takes
// some milliseconds. So the first picture of a shot still has what was right for the one before.
- (aside::Shift)shiftOf:(CVPixelBufferRef)frame {
    if (!_rights || !_standard || !PPRighter.ready) return {};
    const BOOL ten=CVPixelBufferGetPixelFormatType(frame)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
    BOOL wants=NO;
    if (CVPixelBufferGetPlaneCount(frame)==2 && !CVPixelBufferLockBaseAddress(frame,kCVPixelBufferLock_ReadOnly)) {
        const void *light=CVPixelBufferGetBaseAddressOfPlane(frame,0);
        const size_t row=CVPixelBufferGetBytesPerRowOfPlane(frame,0);
        const int w=(int)CVPixelBufferGetWidth(frame), h=(int)CVPixelBufferGetHeight(frame);
        if (light) wants=ten ? _asides.wants((const uint16_t *)light,row/2,w,h) : _asides.wants((const uint8_t *)light,row,w,h);
        CVPixelBufferUnlockBaseAddress(frame,kCVPixelBufferLock_ReadOnly);
    }
    if (wants) {
        const int shot=_asides.shot();
        __weak SMPVEnhancedHDR *weakSelf=self;
        [SMPVEnhancedHDR measure:frame done:^(BOOL told,aside::Shift found) {
            SMPVEnhancedHDR *me=weakSelf;
            if (!me || !told || !me->_rights) return;
            me->_asides.add(found,shot);
            // It may have been paused since.
            [me rightStill];
        }];
    }
    return _asides.shift();
}
// Both planes of a picture as the shaders should see them.
- (void)right:(CVPixelBufferRef)frame light:(id<MTLTexture> __strong *)light colour:(id<MTLTexture> __strong *)colour on:(id<MTLCommandBuffer>)command {
    const aside::Shift shift=PPAsideOf(frame);
    if (!shift.any() || !*light || !*colour || !command) return;
    if (!_righter) _righter=[[PPRighter alloc] initWithDevice:command.device];
    if ([_righter right:*light colour:*colour as:SMPVVideoOf(frame) by:shift on:command]) { *light=_righter.light; *colour=_righter.colour; }
}
- (void)setColours:(SMPVColours)colours {
    if (!memcmp(&colours,&_colours,sizeof(colours))) return;
    _colours=colours; _dirty=YES;
}
// How long a change of tone takes. Middle greys are 15% darker here than on Apple's picture, and nobody notices that in half a second.
static const double Fade=.5;
- (void)setFilmGamma:(float)gamma {
    if (gamma==_filmGamma) return;
    if (_displaying && _base.player.rate>0) { _toneFrom=self.tone; _toneSince=CACurrentMediaTime(); } else _toneSince=0;
    _filmGamma=gamma; _dirty=YES;
}
// The gamma that it shows with now.
- (float)tone {
    const float wanted=_filmGamma>0 ? _filmGamma : _appleGamma;
    const double share=(CACurrentMediaTime()-_toneSince)/Fade;
    return _toneSince>0 && share<1 ? _toneFrom+(wanted-_toneFrom)*(float)share : wanted;
}
// Ours over Apple's, or away from it.
- (void)fadeFrom:(float)from to:(float)to {
    CABasicAnimation *fade=[CABasicAnimation animationWithKeyPath:@"opacity"];
    fade.fromValue=@(from); fade.toValue=@(to); fade.duration=Fade;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    _surface.opacity=to;
    _surface.hidden=NO;
    [_surface addAnimation:fade forKey:@"fade"];
    [CATransaction commit];
}
// The first picture of an ordinary film is there. Apple's shows already, a little lighter in its middle tones and softer. Where it doesn't, nothing
// may hold ours back.
- (void)appear {
    if (_base.readyForDisplay) return [self fadeFrom:0 to:1];
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    _surface.hidden=NO;
    [CATransaction commit];
}
- (void)leave {
    if (!_standard || !_displaying || !_output || _surface.hidden || !_base.readyForDisplay) return [self stop];
    if (_leaves) return;
    _leaves=YES;
    _onSize=nil;
    // Nobody waits for it any more, so what goes wrong now only ends it.
    __weak SMPVEnhancedHDR *weakSelf=self;
    _failure=[^{ [weakSelf stop]; } copy];
    [self fadeFrom:_surface.presentationLayer ? _surface.presentationLayer.opacity : 1 to:0];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,(int64_t)(Fade*NSEC_PER_SEC)),dispatch_get_main_queue(),^{ [self stop]; });
}
+ (float)gammaOf:(CGColorSpaceRef)space {
    const float usual=1.961f;
    if (!space || CGColorSpaceGetNumberOfComponents(space)!=3) return usual;
    CGColorSpaceRef light=CGColorSpaceCreateWithName(kCGColorSpaceExtendedLinearDisplayP3);
    const CGFloat grey[]={.5,.5,.5,1};
    CGColorRef from=CGColorCreate(space,grey), made=from ? CGColorCreateCopyByMatchingToColorSpace(light,kCGRenderingIntentRelativeColorimetric,from,NULL) : NULL;
    const double shown=made && CGColorGetNumberOfComponents(made)==4 ? CGColorGetComponents(made)[1] : 0;
    CGColorRelease(from); CGColorRelease(made); CGColorSpaceRelease(light);
    return shown>.05 && shown<.45 ? (float)(log(shown)/log(.5)) : usual;
}
// What the drawing needs of them. The powers and the turn are those of mpv.
- (void)giveColours:(id<MTLRenderCommandEncoder>)encoder on:(BOOL)on {
    static const SMPVColours none={};
    const SMPVColours c=_colours;
    const float depth=_standard ? self.tone/_appleGamma : 1;
    const struct { float brightness, contrast, saturation, gamma, across, up; uint32_t on; float grain; uint32_t picture; } by={c.brightness,1+c.contrast,1+c.saturation,expf(-logf(8)*c.gamma)*depth,
        cosf(c.hue*(float)M_PI),sinf(c.hue*(float)M_PI),on && (memcmp(&c,&none,sizeof(c))!=0 || depth!=1),on && _standard ? _grain : 0,(uint32_t)_number};
    [encoder setFragmentBytes:&by length:sizeof(by) atIndex:1];
}
// Where the film is in what is drawn. Where it fills the view it goes past the edges.
+ (CGRect)placeOf:(CGSize)film in:(CGSize)all gravity:(AVLayerVideoGravity)gravity {
    const CGRect whole=CGRectMake(0,0,all.width,all.height);
    if (film.width<=0 || film.height<=0 || [gravity isEqual:AVLayerVideoGravityResize]) return whole;
    CGRect place;
    if (![gravity isEqual:AVLayerVideoGravityResizeAspectFill]) place=AVMakeRectWithAspectRatioInsideRect(film,whole);
    else {
        const CGFloat by=MAX(all.width/film.width,all.height/film.height);
        const CGSize size=CGSizeMake(film.width*by,film.height*by);
        place=CGRectMake((all.width-size.width)/2,(all.height-size.height)/2,size.width,size.height);
    }
    return place;
}
// The same on whole dots of the screen. What the shaders made has exactly as many, and half a dot aside each would be a mix of two,
// which makes the whole film softer: 16:9 is 1361.25 dots high on an 11-inch iPad.
+ (CGRect)dotsOf:(CGSize)film in:(CGSize)all gravity:(AVLayerVideoGravity)gravity {
    const CGRect place=[self placeOf:film in:all gravity:gravity];
    return CGRectMake(round(place.origin.x),round(place.origin.y),MAX(1.,round(place.size.width)),MAX(1.,round(place.size.height)));
}
- (void)applyChain:(NSArray<NSString *> *)names {
    if (names.count || _standard) [self applySizes:@[names ?: @[]]];
}
// What played well last time, by set, film size and rate, so the next episode starts there.
static NSMutableDictionary<NSString *,NSNumber *> *settled(void) {
    static NSMutableDictionary *sizes;
    static dispatch_once_t once;
    dispatch_once(&once,^{ sizes=[NSMutableDictionary dictionary]; });
    return sizes;
}
- (NSString *)sizeKey {
    const CGSize size=_item.presentationSize;
    return [NSString stringWithFormat:@"%@ %.0f %.0f %.0f",[_sizes.lastObject componentsJoinedByString:@","],size.width,size.height,_fps];
}
// The same sets with only the film's own pictures.
static NSArray<NSArray<NSString *> *> *ownOnly(NSArray<NSArray<NSString *> *> *sizes) {
    NSMutableArray *all=[NSMutableArray array];
    for (NSArray<NSString *> *names in sizes) {
        NSMutableArray *own=[names mutableCopy];
        [own removeObject:@"In-between frames"];
        if (![all containsObject:own]) [all addObject:own];
    }
    return all;
}
- (void)applySizes:(NSArray<NSArray<NSString *> *> *)sizes {
    // Where the network for anime draws already, it is known how long that takes. So nothing has to change for what there can't be time for.
    const BOOL refuses=!_withoutBetween && !_keepsSize && _standard && [sizes.lastObject containsObject:@"In-between frames"] &&
        [SMPVFrameStage isForAnime:[SMPVFrameStage engineFor:sizes.lastObject]] && self.hopeless;
    if (refuses) _withoutBetween=YES;
    if (_withoutBetween) sizes=ownOnly(sizes);
    if (void (^said)(NSArray<NSString *> *,BOOL)=_onSize; refuses && said) said([_sizes isEqual:sizes] ? _chain : sizes.lastObject,YES);
    if (!_output || !sizes.count || ([_sizes isEqual:sizes] && !(_keepsSize && _size<(int)sizes.count-1))) return;
    // Shaders that are new take up to a second or more to compile. What is drawn goes on until then, or the picture would stand still.
    const BOOL goesOn=_standard && _graph && _displaying;
    if (!goesOn) self.effect=0;
    _sizes=[sizes copy];
    _follows=YES; _rested={};
    if (![SMPVFrameStage isForAnime:[SMPVFrameStage engineFor:sizes.lastObject]]) { _unfilled={}; _pausesBetween=NO; }
    // What was too much last time doesn't count for who wants all of it anyway.
    NSNumber *known=_keepsSize ? nil : settled()[self.sizeKey];
    [self useSize:known ? MIN(known.intValue,(int)sizes.count-1) : (int)sizes.count-1 another:goesOn];
}
// The set in use keeps drawing until the next one is ready. If that is another one, and not only lighter, its names count from then on.
- (void)useSize:(int)size another:(BOOL)another {
    _size=size;
    NSArray *names=_sizes[size];
    // A network that is a shader as well, which takes over when the neural engine can't.
    NSString *stage=_standard ? [SMPVFrameStage engineFor:names] : nil;
    for (NSString *name in names) if (_standard && ([name isEqual:@"Apple upscaler"] || [name hasPrefix:@"Neural model"])) stage=name;
    if (!another) { _chain=names; _wantedStage=stage; }
    _preparing=YES;
    _status=@"Preparing Metal shaders";
    NSUInteger ticket=++_ticket;
    id<MTLDevice> device=_surface.device;
    if (!_compiler) _compiler=dispatch_queue_create("app.smpv.hdr.compile",DISPATCH_QUEUE_SERIAL);
    __weak SMPVEnhancedHDR *weakSelf=self;
    dispatch_async(_compiler,^{
        if (!weakSelf) return;
        SMPVMetalGraph *graph=[[SMPVMetalGraph alloc] initWithDevice:device directory:SMPVEnhancedHDR.directory];
        BOOL ok=[graph prepare:names];
        dispatch_async(dispatch_get_main_queue(),^{
            SMPVEnhancedHDR *renderer=weakSelf;
            if (!renderer || !renderer->_output || renderer->_ticket!=ticket) return;
            renderer->_preparing=NO;
            if (another) { renderer->_chain=names; renderer->_wantedStage=stage; renderer->_heavy=renderer->_unable=NO; }
            if (!ok) { renderer->_status=@"Shader compilation failed"; [renderer fail]; return; }
            if (renderer->_hadShaders) renderer->_changes++;
            renderer->_hadShaders=YES;
            renderer->_graph=graph;
            if (![renderer onlyLinesChange]) [renderer dropStages];
            // It has had its rest, and another set starts from nothing anyway.
            if (renderer->_engineFailures>=3 && renderer.engineRested) [renderer->_failedEngines removeAllObjects];
            renderer->_dirty=YES;
            renderer->_adaptive={}; renderer->_adaptive.cooldown=1;
            renderer->_spent=0; renderer->_timed=0; renderer->_late=0;
        });
    });
}
// Once a second: is this set light enough for the film, and for the heat?
- (void)weigh {
    const double time=CACurrentMediaTime();
    // What is drawn until another set is ready says nothing about that one.
    if (_preparing || _leaves) return;
    if (!_graph || !_timed || _base.player.rate==0 || time-_checked<1) return;
    // With frames in between, each has half the time.
    // The neural engine works on the next one while this one is drawn, and nothing else keeps it, so it may be busy nearly all
    // the time. The rest share the graphics chip.
    const BOOL engine=[_enlarger.name hasPrefix:@"Neural engine"];
    const NSUInteger lateNow=_tardy+_drops, late=lateNow-MIN(lateNow,_lateThen), left=_drops-MIN(_drops,_leftThen);
    _lateThen=lateNow; _leftThen=_drops;
    if (_unfilled.ends(time,_base.player.rate)) [self keepPace];
    const double drawn=_spent/_timed, beside=self.besideAnime ? self.stageMilliseconds : _enlarger.milliseconds,
        budget=playback::timeFor(_fps>0 ? _fps : 30,_base.player.rate,_motion,self.besideAnime);
    const int times=_timed;
    _checked=time; _spent=0; _timed=0;
    _weighed++;
    if (_follows && _size+1==(int)_sizes.count && !self.waitsForEngine) _atBest++;
    if (drawn>budget*.15) _heavy=YES;
    if ([self shift:drawn times:times of:budget]) return;
    const BOOL hot=NSProcessInfo.processInfo.thermalState>=NSProcessInfoThermalStateSerious;
    // What the graphics chip does to the engine's pictures counts as well. Where none are made ahead, only those that came late tell that there are too few.
    const double chip=engine ? (drawn+_enlarger.finishing)/budget : (drawn+beside)/budget;
    double usage=engine ? playback::Adaptive::used(chip,beside*.95/budget,self.aheads ? (int)_ready.count : 2,(int)late) : chip;
    // The first thing to go when it gets too much for the graphics chip, because it is the least that anyone sees.
    const BOOL saves=hot || NSProcessInfo.processInfo.lowPowerModeEnabled;
    if (_follows && _graph.followed && (chip>.8 || saves)) { _follows=NO; _rested.stop(time,MAX(1.,_base.player.rate)); return; }
    if (!_follows && chip<.6 && !saves && _rested.ends(time,_base.player.rate)) _follows=YES;
    // Beside the network for anime, pictures in between are the next to go, before anything of the network does and before the film's own are left out.
    if (_motion.knows && self.besideAnime && !_keepsSize) {
        // Played slower, each picture has more time.
        const double slow=self.slowness, length=self.frameLength*1000/slow, most=playback::Between::most(length),
            all=MAX(playback::Between::used(_enlarger.delay,_motion.delay,length),chip>playback::Adaptive::Most ? chip : 0);
        const BOOL faster=_base.player.rate>1.01, much=all>most;
        // For a moment of double speed they only wait until that is over.
        if (faster) _pausesBetween=much;
        else if (_between.goes(all,most,(int)left,hot,slow<1)) { _stageNote=[NSString stringWithFormat:@"pictures in between need %.2f of the time",all]; _endsBetween=YES; }
        if (much || (hot && !faster)) return;
    }
    if (_motion && !self.besideAnime && !_keepsSize && _smoother.goes()) { [self fillsNoMore]; return; }
    // The neural engine may only have been busy with something else. Before the graphics chip drops frames, or the picture gets
    // worse, it is asked again.
    if (!hot && _frame && [_failedEngines containsObject:_wantedStage] &&
        [SMPVFrameStage can:_wantedStage width:(int)CVPixelBufferGetWidth(_frame) height:(int)CVPixelBufferGetHeight(_frame) bits:8]) {
        if (usage>.9 && _engineFailures<3) {
            if (time-_engineFailed>2) [_failedEngines removeObject:_wantedStage];
            return;
        }
        // Later it is asked beside the graphics chip, which goes on with all of the work, less and less often. Not when a lighter set is about to take over.
        if (usage>.5 && (usage<.93 || _keepsSize) && self.engineRested) [self askEngineAgain:usage<.93 ? .75 : .95];
    }
    // Far too heavy needs no second look.
    if (usage>1.5 && !_adaptive.cooldown && !_keepsSize) _adaptive.pressure=2;
    // Time that only slow play gives is none to spare.
    if (self.besideAnime && self.slowness<1) usage=MAX(usage,.5);
    // As if there were time to spare, so that all of it returns after the heat.
    if (_keepsSize) usage=.4;
    const int size=_adaptive.choose(_size,(int)_sizes.count-1,usage,0,hot);
    if (size==_size) return;
    if (size<0) {
        _status=hot ? @"Device too warm" : @"Shaders too slow for playback";
        if (_dolby) [self fallbackToHDR]; else [self fail];
        return;
    }
    _stageNote=nil;
    [self moveTo:size remember:!hot];
}
// The names in use that aren't shaders.
- (NSString *)stageName { return [_failedEngines containsObject:_wantedStage] ? nil : _wantedStage; }
// Preparing a network for the neural engine takes a while the first time. Until then its shader is left out, because the
// graphics chip would choke on it.
- (BOOL)waitsForEngine { return !_larger && !_alone && _number>_chipUntil && [self.stageName hasPrefix:@"Neural engine"]; }
// The same for a film that is paused, and also while its picture has the lines of another place of the slider.
- (BOOL)wantsEngine { return self.waitsForEngine || (_otherLines && _enlarger); }
- (void)engineFailed:(NSString *)name why:(NSString *)why {
    if (!_failedEngines) _failedEngines=[NSMutableSet set];
    [_failedEngines addObject:name];
    _engineFailures++; _engineFailed=CACurrentMediaTime(); _engineWhy=[why copy];
}
// Longer after each time that it couldn't.
- (BOOL)engineRested { return CACurrentMediaTime()-_engineFailed>30.*(1<<MIN(MAX(_engineFailures-3,0),5)); }
// For the log.
- (NSString *)engineNote {
    if (!_engineFailures) return nil;
    return [NSString stringWithFormat:@"neural engine gave up %d times and came back %d times: %@",_engineFailures,_engineReturns,_engineWhy ?: @"no reason given"];
}
- (NSUInteger)eased { return _eased; }
- (NSUInteger)easedByHeat { return _easedByHeat; }
- (void)dropStages {
    ++_stageTicket;
    [_enlarger stop]; [_motion stop];
    [_other stop];
    _enlarger=_motion=_shifted=_other=nil; _stageStarting=_askingEngine=_shifting=_trying=_otherStarting=_otherFailed=NO; _motionFailed=_otherLines=_endsBetween=_pausesBetween=NO;
    _between={};
    [_ready removeAllObjects]; [_out removeAllObjects]; _before=_unlike=nil; _larger=nil; _alone=NO; _whole=0; _filled={}; _work=_newest=nil; _fresh=YES; _flow++;
}
// The slider "Lines" was moved. The network goes on then, with what it has already, and what comes next gets the other lines. So it does where pictures in
// between begin with this set, but not where they end with it or didn't work before it.
- (BOOL)onlyLinesChange {
    if (_stageStarting || !_wantedStage || _motionFailed || (_motion && !self.inBetween) || ![_enlarger becomes:_wantedStage]) return NO;
    [_other becomes:_wantedStage];
    // A drawing that stays is made once more.
    _unlike=nil; _seen.clear(); _otherLines=YES; _linesFrom=[SMPVPicture new].number;
    return YES;
}
// Whether pictures in between are made beside PPlay's network for anime, which then isn't drawn by the graphics chip.
- (BOOL)besideAnime { return self.inBetween && [SMPVFrameStage isForAnime:_enlarger.name]; }
- (double)timeForPicture { return playback::timeFor(_fps,_base.player.rate,self.inBetween,self.besideAnime); }
- (BOOL)pausesBetween { return _unfilled.on && self.wantsBetween; }
- (BOOL)leavesBetween {
    if (!_standard || ![_sizes.lastObject containsObject:@"In-between frames"]) return NO;
    return ![_sizes[_size] containsObject:@"In-between frames"] || ((_unfilled.on || _motionFailed) && self.wantsBetween);
}
// Below 1 while the film plays slower than usual.
- (double)slowness { const double rate=_base.player.rate; return rate>0 && rate<1 ? MAX(rate,.1) : 1; }
// Whether there can't be time for them, by what the network takes without.
- (BOOL)hopeless {
    const double each=1000/((_fps>0 ? _fps : 24)*self.slowness);
    if (_motion || !_enlarger.knows || ![SMPVFrameStage isForAnime:_enlarger.name] || !playback::Between::hopeless(_enlarger.delay,each)) return NO;
    _stageNote=[NSString stringWithFormat:@"pictures in between would need %.2f of the time",playback::Between::used(_enlarger.delay,0,each)];
    return YES;
}
// Too much of them, or they can't be made. The network goes on with all that it has, and the clock, the work ahead and the time for each picture are those of
// the film's own pictures again.
- (void)leaveBetween {
    _endsBetween=NO;
    if (!self.wantsBetween) return;     // the switch was turned off meanwhile
    NSArray<NSString *> *now=ownOnly(@[_sizes[_size]]).firstObject;
    _sizes=ownOnly(_sizes); _size=(int)[_sizes indexOfObject:now];
    _chain=now; _withoutBetween=YES;
    [_motion stop]; _motion=nil; _before=nil;
    _between={}; _unfilled={}; _pausesBetween=NO;
    _adaptive={}; _adaptive.cooldown=1; _spent=0; _timed=0;
    [self keepPace];
    void (^said)(NSArray<NSString *> *,BOOL)=_onSize;
    if (said) said(_chain,YES);
}
// The same while the film plays faster. They begin anew after that (`weigh`).
- (void)pauseBetween {
    _pausesBetween=NO;
    if (!_motion || _base.player.rate<=1.01) return;
    _unfilled.stop(CACurrentMediaTime(),_base.player.rate);
    [_motion stop]; _motion=nil; _before=nil;
    _spent=0; _timed=0;
    [self keepPace];
}
static BOOL shares(NSString *name) { return [name hasPrefix:@"Neural engine Anime4K"]; }
// How much of a picture's time either chip may take before it matters. Getting another share ready keeps the neural engine for a moment.
static const double Calm=.55;
// What the neural engine took for each share of a picture, with these shaders and for films of this size, and the share that was used last.
- (NSString *)triedKey:(int)w by:(int)h { return [NSString stringWithFormat:@"EngineTimes 2 %@ %dx%d",[_chain componentsJoinedByString:@","],w,h]; }
- (double)shareOf:(NSString *)name width:(int)w height:(int)h {
    _tried.clear(); _toldTimes=nil;
    if (!shares(name) || self.inBetween) return 1;
    const double time=self.frameLength*1000;
    NSDictionary<NSString *,NSNumber *> *known=[NSUserDefaults.standardUserDefaults dictionaryForKey:[self triedKey:w by:h]];
    for (NSString *share in known) if (share.doubleValue>0) _tried.engine[share.doubleValue]=known[share].doubleValue;
    if (const double last=known[@"last"].doubleValue; last>0) return last;
    // Only where to begin. A phone's graphics chip has enough to do with the rest.
    if ([_surface.device.name hasPrefix:@"Apple A"]) return 1;
    const double whole=28.*w*h/(1920*1080)/MAX(.1,SMPVFrameStage.engineSpeed);
    return MIN(1,MAX(.5,.48*time/whole));
}
// The neural engine restores the lower part of a picture, and the graphics chip the rest of it and all that follows. Both should be
// done at the same time. Whether what each of them does changes now.
- (BOOL)shift:(double)drawn times:(int)times of:(double)budget {
    if (_shifting || _shifted) return YES;
    SMPVFrameStage *stage=_enlarger;
    if (!shares(stage.name) || self.inBetween || !_frame || times<8 || stage.milliseconds<=0) return NO;
    const int h=stage.height;
    const double share=stage.share, time=CACurrentMediaTime();
    // Restore is about this much of all that the shaders do.
    const double wanted=_tried.better(share,drawn,stage.milliseconds,[stage.name hasSuffix:@"UL"] ? .58 : .42,Calm*budget,[SMPVFrameStage sharesOf:h]);
    [self keepTimes:share for:stage];
    // Pictures that are made ahead come in time until either chip needs nearly all of a picture's time.
    const BOOL urgent=MAX(drawn,stage.milliseconds)>.8*budget || _drops!=_dropsThen;
    _dropsThen=_drops;
    if (!_tried.goes(share,wanted,time,urgent)) return NO;
    _shifting=YES;
    const int bits=CVPixelBufferGetPixelFormatType(_frame)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange ? 10 : 8;
    const NSUInteger ticket=_stageTicket;
    __weak SMPVEnhancedHDR *weakSelf=self;
    dispatch_async(_compiler,^{
        SMPVFrameStage *next=[[SMPVFrameStage alloc] initAfter:stage share:wanted bits:bits];
        dispatch_async(dispatch_get_main_queue(),^{
            SMPVEnhancedHDR *me=weakSelf;
            if (!me || !me->_output || me->_stageTicket!=ticket) return;
            me->_shifting=NO;
            if (next && me->_enlarger==stage) { me->_shifted=next; me->_shiftedAt=CACurrentMediaTime(); }
        });
    });
    return YES;
}
// For the next film, and only when they say something new.
- (void)keepTimes:(double)share for:(SMPVFrameStage *)stage {
    NSMutableDictionary<NSString *,NSNumber *> *known=[NSMutableDictionary dictionaryWithObject:@(share) forKey:@"last"];
    for (auto &[each,took]:_tried.engine) known[[NSString stringWithFormat:@"%.4f",each]]=@(took);
    BOOL same=_toldTimes.count==known.count;
    for (NSString *each in known) if (fabs([_toldTimes[each] doubleValue]-known[each].doubleValue)>known[each].doubleValue*([each isEqual:@"last"] ? .001 : .1)) same=NO;
    if (same) return;
    _toldTimes=known;
    [NSUserDefaults.standardUserDefaults setObject:known forKey:[self triedKey:stage.width by:stage.height]];
}
// The next share takes over in the middle of the film. What the neural engine still has to do for the one before comes back first, so no
// picture waits for it. Only its first picture takes longer, which nobody sees while others are ready.
- (void)shiftWhile:(BOOL)ahead {
    if (!_shifted || _trying || (ahead && _ready.count<(NSUInteger)_ahead && CACurrentMediaTime()-_shiftedAt<2)) return;
    _trying=YES;
    SMPVFrameStage *next=_shifted, *stage=_enlarger;
    const NSUInteger ticket=_stageTicket;
    __weak SMPVEnhancedHDR *weakSelf=self;
    [next tryOut:^(BOOL works) {
        SMPVEnhancedHDR *me=weakSelf;
        if (!me || me->_stageTicket!=ticket || me->_shifted!=next) return;
        me->_trying=NO; me->_shifted=nil;
        if (!works || me->_enlarger!=stage) return;
        me->_leaving=stage; me->_enlarger=next;
        [me timeAgain];
    }];
}
// What the pictures took until now says nothing about the next ones.
- (void)timeAgain { _checked=CACurrentMediaTime(); _spent=0; _timed=0; }
- (NSUInteger)tardy { return _tardy; }
- (double)atBest { return _weighed ? (double)_atBest/_weighed : 1; }
- (NSUInteger)covered { return _covered; }
- (NSUInteger)uneven { return _uneven; }
- (NSUInteger)slightlyUneven { return _slight; }
- (NSUInteger)hurries { return _hurries; }
- (double)hurried { return _went>0 ? _often/_went : 0; }
- (double)still { return _taken ? (double)_stills/_taken : 0; }
- (double)inPart { return _taken ? (double)_parts/_taken : 0; }
- (NSUInteger)without { return _without; }
- (double)clock { return _clock; }
- (double)stocked { return _calls ? (double)_stocked/_calls : 0; }
// A picture came to the screen at that time, or never where that is 0. Half a refresh of a screen that shows 60 a second is seen by nobody.
- (void)shown:(double)time place:(double)place rate:(double)rate {
    if (time<=0) { _covered++; return; }
    const double meant=(place-_shownFor)/rate, stayed=time-_shownAt;
    if (const double off=fabs(stayed-meant); meant>0 && meant<1 && off>.006) { if (off>.012) _uneven++; else _slight++; }
    _shownAt=time; _shownFor=place;
}
- (NSUInteger)waiting { return _ready.count; }
- (NSUInteger)waitingBytes {
    NSUInteger all=0;
    NSMutableSet<SMPVLarger *> *seen=[NSMutableSet set];        // pictures that are alike share one
    for (SMPVPicture *picture in _ready) {
        if (picture.frame) all+=CVPixelBufferGetDataSize(picture.frame);
        SMPVLarger *larger=picture.larger;
        if (!larger || [seen containsObject:larger]) continue;
        [seen addObject:larger];
        all+=(larger.luma.width*larger.luma.height+larger.tint.width*larger.tint.height)*2;
    }
    return all;
}
- (NSUInteger)changes { return _changes; }
- (double)engineShare { return _enlarger ? _enlarger.share : 0; }
- (BOOL)wantsBetween { return _standard && [_chain containsObject:@"In-between frames"]; }
- (BOOL)inBetween { return !_unfilled.on && !(_motionFailed && !_motion) && self.wantsBetween; }
- (BOOL)usesNeuralEngine { return [_enlarger.name hasPrefix:@"Neural"]; }
// For each picture that shows. Of those, every other one is in between.
- (double)stageMilliseconds { return _enlarger.milliseconds+_motion.milliseconds/2; }
- (double)finishMilliseconds { return _enlarger.finishing; }
- (double)frameLength { return 1/((_fps>0 ? _fps : 24)*MAX(1.,(double)_base.player.rate)); }
// Less of each picture where that much of it takes too long, if it can be done in parts.
static SMPVFrameStage *stageOf(NSString *name,int w,int h,BOOL ten,BOOL parts,double share,id<MTLDevice> device,double limit,NSString **why) {
    SMPVFrameStage *stage=nil;
    for (double part=share;!stage && part>.3;part*=.6) {
        stage=[[SMPVFrameStage alloc] initWithName:name width:w height:h bits:ten ? 10 : 8 share:part device:device limit:limit reason:why];
        if (!parts) break;
    }
    return stage;
}
// While the graphics chip goes on with all of the work. What it has made or begun by then stays as it is. The neural engine may take that much of
// a picture's time: where the graphics chip does well by itself, it has to be clearly quick enough.
- (void)askEngineAgain:(double)part {
    NSString *name=_wantedStage;
    if (_askingEngine || _enlarger || _stageStarting || self.inBetween || ![name hasPrefix:@"Neural engine"]) return;
    _askingEngine=YES;
    // Not in front of a lighter set that may be needed meanwhile.
    if (!_asker) _asker=dispatch_queue_create("app.smpv.hdr.ask",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL,QOS_CLASS_UTILITY,0));
    const int w=(int)CVPixelBufferGetWidth(_frame), h=(int)CVPixelBufferGetHeight(_frame);
    const BOOL ten=CVPixelBufferGetPixelFormatType(_frame)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, parts=shares(name);
    const double share=[self shareOf:name width:w height:h], limit=self.frameLength*1000*part;
    const NSUInteger ticket=_stageTicket;
    id<MTLDevice> device=_surface.device;
    __weak SMPVEnhancedHDR *weakSelf=self;
    dispatch_async(_asker,^{
        if (!weakSelf) return;
        NSString *why=nil;
        SMPVFrameStage *stage=stageOf(name,w,h,ten,parts,share,device,limit,&why);
        dispatch_async(dispatch_get_main_queue(),^{
            SMPVEnhancedHDR *me=weakSelf;
            if (!me || !me->_output || me->_stageTicket!=ticket) { [stage stop]; return; }
            me->_askingEngine=NO;
            if (!stage) return [me engineFailed:name why:why];
            // Other bars or another size since. It is asked again for that.
            CVPixelBufferRef now=me->_unlike ? me->_unlike.frame : me->_frame;
            if (me->_enlarger || me->_stageStarting || !now || (int)CVPixelBufferGetWidth(now)!=w || (int)CVPixelBufferGetHeight(now)!=h) { [stage stop]; return; }
            me->_chipUntil=[SMPVPicture new].number;
            [me->_failedEngines removeObject:name];
            me->_enlarger=stage; me->_engineReturns++;
            [me timeAgain];
        });
    });
}
// Starts what the set asks for once the size of the film is known. Until then, and after a change of size, frames
// are drawn without it.
- (void)startStagesFor:(CVPixelBufferRef)frame {
    if (!_standard || _stageStarting || !_graph || _preparing) return;
    const int w=(int)CVPixelBufferGetWidth(frame), h=(int)CVPixelBufferGetHeight(frame);
    const BOOL ten=CVPixelBufferGetPixelFormatType(frame)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
    NSString *name=self.stageName, *motion=@"In-between frames";
    BOOL larger=name && !([_enlarger.name isEqual:name] && _enlarger.width==w && _enlarger.height==h), between=self.inBetween && !_motionFailed && !_endsBetween && !(_motion.width==w && _motion.height==h);
    // One for another size of the film makes nothing of this one.
    if (_motion && between) { [_motion stop]; _motion=nil; [_out removeAllObjects]; }
    if (!larger && !between) return;
    if (!larger && _enlarger && self.besideAnime && !_keepsSize) {
        // The network works by itself for some pictures first. That tells where there can't be time for both, before anything of the film is left out for it.
        if (!_enlarger.knows) return;
        if (self.hopeless) { _endsBetween=YES; return; }
    }
    if (!larger) name=motion;
    // Pictures that it still has don't come back, and nothing may wait for them.
    if (_enlarger && larger) { [self stopEnlarging]; }
    _stageStarting=YES;
    const NSUInteger ticket=_stageTicket;
    const BOOL parts=shares(name) && !self.inBetween;
    const double share=[self shareOf:name width:w height:h], limit=self.frameLength*1000*(self.inBetween && ![SMPVFrameStage isForAnime:name] ? .4 : larger && [name hasPrefix:@"Neural engine"] ? .95 : .8);
    id<MTLDevice> device=_surface.device;
    __weak SMPVEnhancedHDR *weakSelf=self;
    dispatch_async(_compiler,^{
        NSString *why=nil;
        SMPVFrameStage *stage=stageOf(name,w,h,ten,parts,share,device,limit,&why);
        dispatch_async(dispatch_get_main_queue(),^{
            SMPVEnhancedHDR *me=weakSelf;
            if (!me || !me->_output || me->_stageTicket!=ticket) return;
            me->_stageStarting=NO;
            if (stage) {
                if (larger) { me->_enlarger=stage; [me timeAgain]; } else { me->_motion=stage; me->_between={}; me->_smoother={}; me->_leftThen=me->_drops; }
                return;
            }
            if (!larger) { [me betweenFailed]; return; }
            if ([name hasPrefix:@"Neural engine"]) { [me engineFailed:name why:why]; me->_dirty=YES; return; }
            [me stageFailed:why];
        });
    });
}
// Too much by themselves. For a moment of double speed they only wait until that is over. Otherwise they end once the one that is being made is there.
- (void)fillsNoMore { if (_base.player.rate>1.01) _pausesBetween=YES; else _motionFailed=YES; }
// From here on the film is drawn like one without them, which the clock comes for less often and earlier.
- (void)endBetween { [_motion stop]; _motion=nil; _before=nil; _spent=0; _timed=0; [self keepPace]; }
- (void)betweenFailed { if ([SMPVFrameStage isForAnime:_wantedStage]) _endsBetween=YES; else _motionFailed=YES; }
- (void)stopEnlarging {
    [_leaving stop]; [_enlarger stop]; [_other stop];
    _enlarger=_shifted=_other=nil; _trying=NO; _unlike=nil; [_out removeAllObjects];
}
// Whether pictures of this size can go through the shaders now. What the neural engine does is prepared for one size, and until it is there for
// another one the film stays as it was.
- (BOOL)takes:(int)w by:(int)h deep:(BOOL)deep {
    if (!_enlarger) return YES;         // then it is made for this one
    if (_enlarger.width==w && _enlarger.height==h) return YES;
    if (_other.width==w && _other.height==h && [_other.name isEqual:_enlarger.name]) {
        SMPVFrameStage *before=_enlarger;
        _enlarger=_other; _other=_leaving=before;
        _shifted=nil; _trying=NO;
        if (shares(before.name)) (void)[self shareOf:before.name width:w height:h];
        [self timeAgain];
        return YES;
    }
    [self readyFor:w by:h deep:deep];
    return NO;
}
- (void)readyFor:(int)w by:(int)h deep:(BOOL)deep {
    if (_otherStarting || _otherFailed || _stageStarting || _shifting || _shifted || !_displaying || !_enlarger || (_other.width==w && _other.height==h)) return;
    [_other stop]; _other=nil;
    _otherStarting=YES;
    SMPVFrameStage *stage=_enlarger;
    const NSUInteger ticket=_stageTicket;
    __weak SMPVEnhancedHDR *weakSelf=self;
    dispatch_async(_compiler,^{
        SMPVFrameStage *next=[[SMPVFrameStage alloc] initBeside:stage width:w height:h bits:deep ? 10 : 8];
        const BOOL works=[next warmUp];
        dispatch_async(dispatch_get_main_queue(),^{
            SMPVEnhancedHDR *me=weakSelf;
            if (!me || !me->_output || me->_stageTicket!=ticket) return;
            me->_otherStarting=NO;
            if (works) { me->_other=next; [next becomes:me->_enlarger.name]; } else me->_otherFailed=YES;
        });
    });
}
// The same picture without the black bars that are part of it, where the shaders have enough to do. Takes the one that it is given.
- (CVPixelBufferRef)narrowed:(CVPixelBufferRef)frame cut:(bars::Cut *)cut CF_RETURNS_RETAINED {
    const size_t w=CVPixelBufferGetWidth(frame), h=CVPixelBufferGetHeight(frame);
    const OSType format=CVPixelBufferGetPixelFormatType(frame);
    const BOOL ten=format==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
#if TARGET_OS_SIMULATOR
    const BOOL much=YES;        // the simulator doesn't say what the graphics chip took
#else
    const BOOL much=self.stageName || _gpuMilliseconds>2;
#endif
    // A film in HDR by what is in each picture would get brighter without its black. A few shaders of the viewer's own ask where a dot is.
    const BOOL can=!_keepsBars && _standard && _graph && !_graph.moves && _chain.count && !self.inBetween && !_dolby && !_raw && (!_lifting || _lifting.converts) &&
        w*h>=1280*720 && w*h<=1920*1088 && CVPixelBufferGetPlaneCount(frame)==2 && (ten || format==kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange) &&
        (_bars.cut().any() || much);
    if (!can || CVPixelBufferLockBaseAddress(frame,kCVPixelBufferLock_ReadOnly)) {
        _bars.clear();
        (void)[self takes:(int)w by:(int)h deep:ten];
        return frame;
    }
    changes::Plane planes[2];
    for (size_t i=0;i<2;i++) planes[i]={(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(frame,i),CVPixelBufferGetBytesPerRowOfPlane(frame,i),w,CVPixelBufferGetHeightOfPlane(frame,i)};
    const CGSize place=[SMPVEnhancedHDR dotsOf:_item.presentationSize in:_surface.drawableSize gravity:_base.videoGravity].size;
    bars::Cut now=planes[0].dots && planes[1].dots ? _bars.see(planes,ten,place.width/w,place.height/h) : bars::Cut();
    const size_t wide=w-now.left-now.right, high=h-now.top-now.bottom;
    CVPixelBufferRef made=NULL;
    // Without a word on their colours, those of small pictures are taken to be old television's.
    if (now.any() && (wide>=1280 || high>576) && [self takes:(int)wide by:(int)high deep:ten]) made=[self narrow:format width:wide height:high];
    if (made && !CVPixelBufferLockBaseAddress(made,0)) {
        const size_t each=ten ? 2 : 1;
        for (size_t i=0;i<2;i++) {
            uint8_t *to=(uint8_t *)CVPixelBufferGetBaseAddressOfPlane(made,i);
            const size_t row=CVPixelBufferGetBytesPerRowOfPlane(made,i), top=now.top/(i+1), rows=high/(i+1);
            for (size_t y=0;y<rows;y++) memcpy(to+y*row,planes[i].dots+(top+y)*planes[i].row+now.left*each,wide*each);
        }
        CVPixelBufferUnlockBaseAddress(made,0);
        CVBufferPropagateAttachments(frame,made);
    } else if (made) { CVPixelBufferRelease(made); made=NULL; }
    CVPixelBufferUnlockBaseAddress(frame,kCVPixelBufferLock_ReadOnly);
    if (!made) { (void)[self takes:(int)w by:(int)h deep:ten]; return frame; }
    CVPixelBufferRelease(frame);
    // For when there is something in the bars.
    [self readyFor:(int)w by:(int)h deep:ten];
    *cut=now;
    return made;
}
- (CVPixelBufferRef)narrow:(OSType)format width:(size_t)w height:(size_t)h CF_RETURNS_RETAINED {
    if (!_narrow || _narrowSize.width!=w || _narrowSize.height!=h || _narrowForm!=format) {
        if (_narrow) { CVPixelBufferPoolRelease(_narrow); _narrow=NULL; }
        if (CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)@{(__bridge id)kCVPixelBufferWidthKey:@(w),(__bridge id)kCVPixelBufferHeightKey:@(h),
            (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(format),(__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES},&_narrow)) return NULL;
        _narrowSize=CGSizeMake(w,h); _narrowForm=format;
    }
    CVPixelBufferRef made=NULL;
    CVPixelBufferPoolCreatePixelBuffer(NULL,_narrow,&made);
    return made;
}
// Where a picture is in the place of the whole film, on whole dots.
static CGRect partOf(CGRect place,const bars::Cut &cut,CVPixelBufferRef frame) {
    if (!cut.any()) return place;
    const double w=CVPixelBufferGetWidth(frame), h=CVPixelBufferGetHeight(frame), across=place.size.width/(w+cut.left+cut.right), down=place.size.height/(h+cut.top+cut.bottom);
    const double left=round(cut.left*across), top=round(cut.top*down);
    return CGRectMake(place.origin.x+left,place.origin.y+top,MAX(1.,round((cut.left+w)*across)-left),MAX(1.,round((cut.top+h)*down)-top));
}
- (double)leftOut { return _frame ? 1-CVPixelBufferGetWidth(_frame)*CVPixelBufferGetHeight(_frame)/(double)((CVPixelBufferGetWidth(_frame)+_cut.left+_cut.right)*(CVPixelBufferGetHeight(_frame)+_cut.top+_cut.bottom)) : 0; }
- (void)stageFailed:(NSString *)why {
    if (_preparing) { [self stopEnlarging]; return; }
    if ([_enlarger.name hasPrefix:@"Neural engine"]) { [self engineFailed:_enlarger.name why:why]; [self stopEnlarging]; return; }
    _stageNote=why;
    if (_size>0) [self moveTo:_size-1 remember:YES]; else [self dropStages];
}
- (void)moveTo:(int)size remember:(BOOL)remember {
    const BOOL lighter=size<_size;
    if (lighter) { _eased++; if (NSProcessInfo.processInfo.thermalState>=NSProcessInfoThermalStateSerious) _easedByHeat++; }
    if (remember) settled()[self.sizeKey]=@(size);
    [self useSize:size another:NO];
    void (^said)(NSArray<NSString *> *,BOOL)=_onSize;
    if (said) said(_chain,lighter);
}
- (BOOL)dolbyEnabled { return _dolby!=nil || _nativeDetail; }
- (BOOL)sourceMetadata { return _raw!=nil; }
- (void)enableNativeDetail {
    [self disableDolby];
    if (!_mask || !_output) return;
    _nativeDetail=YES;
    _surface.opaque=NO;
    _surface.hidden=YES;
    _item.appliesPerFrameHDRDisplayMetadata=YES;
}
- (void)enableSourceMetadataWithFallback:(void (^)(void))fallback {
    [self disableDolby];
    [self enableDolbyWithFallback:fallback];
    if (!_dolby) return;
    _raw=[[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:@{
        (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
        (__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES}];
    [_item addOutput:_raw];
    // These frames are whole, and the others only what can be seen.
    _dolbyLayer.videoGravity=_base.videoGravity;
    _surface.hidden=YES;
}
- (BOOL)dolbyReady {
    if (@available(iOS 18.0,macOS 15.0,*))
        return _dolbyLayer && !_dolbyLayer.hidden && _dolbyLayer.readyForDisplay;
    return NO;
}
- (void)disableDolby {
    ++_modeGeneration;
    if (_nativeDetail || _raw) _surface.hidden=YES;
    _nativeDetail=NO;
    _surface.opaque=YES;
    if (_raw) { [_item removeOutput:_raw]; _raw=nil; }
    if (_rawFrame) { CVPixelBufferRelease(_rawFrame); _rawFrame=NULL; }
    _syncDeadline=0;
    [_dolbyLayer removeFromSuperlayer];
    _dolbyLayer=nil; _dolby=nil; _dolbyFallback=nil;
    _late=_waiting=0;
    _dirty=YES;
}
// Stopping lets go of the block and of this object, both of which are still running here.
- (void)fail {
    void (^failure)(void)=_failure;
    __strong SMPVEnhancedHDR *keep=self;
    if (failure) failure();
    (void)keep;
}
- (void)fallbackToHDR {
    __strong SMPVEnhancedHDR *keep=self;
    (void)keep;
    void (^notify)(void)=_dolbyFallback;
    [self disableDolby];
    if (notify) notify();
}
- (void)enableDolbyWithFallback:(void (^)(void))fallback {
    if (_dolby || _nativeDetail) [self disableDolby];
    _dolbyFallback=[fallback copy];
    if (@available(iOS 18.0,macOS 15.0,*)) {
        if (_surface && _surface.superlayer) {
            _dolby=[[SMPVDolbyOutput alloc] initWithDevice:_surface.device fps:_fps];
            if (_dolby) {
                _dolbyLayer=[(SMPVDolbyOutput *)_dolby layer];
                _dolbyLayer.bounds=_surface.bounds; _dolbyLayer.position=_surface.position; _dolbyLayer.affineTransform=_surface.affineTransform;
                        [_surface.superlayer insertSublayer:_dolbyLayer above:_surface];
                self.shownIn=_shownIn;
                _dirty=YES;
                return;
            }
        }
    }
    [self fallbackToHDR];
}
// What this covers of the film. The rest shows Apple's own picture underneath.
- (void)setShownIn:(CGRect)rect {
    _shownIn=rect;
    for (CALayer *layer in self.layers) {
        if (CGRectIsNull(rect)) { layer.mask=nil; continue; }
        CALayer *mask=layer.mask;
        if (!mask) { mask=[CALayer layer]; mask.backgroundColor=CGColorGetConstantColor(kCGColorBlack); layer.mask=mask; }
        mask.frame=[layer convertRect:rect fromLayer:layer.superlayer];
    }
}
- (CGFloat)scale { return _surface.contentsScale; }
- (void)setScale:(CGFloat)scale {
    if (!_surface || fabs(scale-_surface.contentsScale)<.001) return;
    _surface.contentsScale=scale;
    [self resize];
}
- (NSArray<CALayer *> *)layers { return _dolbyLayer ? @[_surface,_dolbyLayer] : _surface ? @[_surface] : @[]; }
- (double)averageMilliseconds { return _counted ? _worked/_counted : 0; }
- (BOOL)settled { return _displaying && (!_chain || _graph) && !_preparing && !_status && !self.waitsForEngine; }
- (void)followScreen:(double)fastest {
    _fastest=fastest; _rest={};
    [self keepPace];
}
- (BOOL)rests { return _rest.on; }
- (double)shownAt { return _displaying && _frame ? CMTimeGetSeconds(_frameTime) : NAN; }
// Whether the clock comes only once for each picture. After a moment in which the neural engine was busy it comes more often, until that is made up for.
- (BOOL)onePerCall { return _inParts && _oneEach && !_behind.on; }
// Whether the clock comes no more often than there are pictures: on an iPad, and on a Mac for films of 50 or 60 pictures a second. A picture that one
// call misses has to be made up for by the next one there.
- (BOOL)tight { return playback::oncePerPicture(_fps*MAX(1.,(double)_base.player.rate),_inParts); }
- (void)keepPace {
    // A film needs the clock only as often as it has pictures. An iPad has no 48, so when it has to come more often there, it comes for each refresh.
    const playback::Range pace=playback::screenRange(_fps*(self.inBetween ? 2 : 1)*MAX(1.,(double)_base.player.rate),_fastest,_inParts,!self.onePerCall);
    if (!_link || (pace.best<23 && !_rest.on)) return;
    const CAFrameRateRange range=_rest.on ? CAFrameRateRangeMake(8,15,10) : CAFrameRateRangeMake((float)pace.least,(float)pace.most,(float)pace.best);
    if (!CAFrameRateRangeIsEqualToRange(_link.preferredFrameRateRange,range)) _link.preferredFrameRateRange=range;
}
- (void)resize {
    // The film can be turned, so copy the parts of the frame instead of the frame.
    for (CALayer *layer in self.layers) {
        layer.bounds=CGRectMake(0,0,_base.bounds.size.width,_base.bounds.size.height);
        layer.position=_base.position;
        layer.affineTransform=_base.affineTransform;
    }
    if (_raw) _dolbyLayer.videoGravity=_base.videoGravity;
    CGSize size=_base.bounds.size;
    _surface.drawableSize=CGSizeMake(round(size.width*_surface.contentsScale),round(size.height*_surface.contentsScale));
    self.shownIn=_shownIn;
    _dirty=YES;
    if (_rest.on) { _rest={}; [self keepPace]; }
}
- (BOOL)startAbove:(AVPlayerLayer *)layer scale:(CGFloat)scale failure:(void (^)(void))failure {
    if (@available(iOS 16.0,macOS 13.0,*)) {
        id<MTLDevice> device=MTLCreateSystemDefaultDevice();
        if (!device || !layer.player.currentItem || !layer.superlayer || _output) return NO;
        _pipeline=[SMPVEnhancedHDR drawing:@"enhance" as:_standard ? MTLPixelFormatBGR10A2Unorm : MTLPixelFormatRGBA16Float on:device];
        // Only over a film in HDR.
        _mask=[SMPVEnhancedHDR drawing:@"edgeMask" as:MTLPixelFormatRGBA16Float on:device];
        _queue=[device newCommandQueue]; _shows=[device newCommandQueue];
        // Tests ask for another number of them, and for that with every shader.
        NSNumber *ahead=[NSUserDefaults.standardUserDefaults objectForKey:@"PicturesAhead"];
        _ahead=ahead ? ahead.intValue : 3; _always=ahead!=nil;
        NSNumber *parts=[NSUserDefaults.standardUserDefaults objectForKey:@"PicturesInPart"];
        _inPart=!parts || parts.boolValue;
        if (NSNumber *screen=[NSUserDefaults.standardUserDefaults objectForKey:@"ScreenInParts"]) _inParts=screen.boolValue;
        _textures=[[PPFrameTextures alloc] initWithDevice:device];
        if (!_queue || !_shows || !_pipeline || !_mask || !_textures) return NO;
        if (_standard && _lift>1) _lifting=[[SMPVLift alloc] initWithDevice:device];
        _lifting.peak=_lift;
        _lifting.converts=_converts;
        _lifting.drawn=_drawn;
        if (_recipe.gamma>0) _lifting.recipe=_recipe;
        _lifting.tints=_tints;
        const BOOL wide=!_standard || _lifting;
        _base=layer;
        _item=layer.player.currentItem;
        _failure=[failure copy];
        _surface=[CAMetalLayer layer];
        _surface.device=device;
#ifdef SMPV_TEST_HDR
        _surface.framebufferOnly=NO;
#endif
        _surface.pixelFormat=wide ? MTLPixelFormatRGBA16Float : MTLPixelFormatBGR10A2Unorm;
        _surface.contentsScale=scale;
        _surface.wantsExtendedDynamicRangeContent=wide;
        // AVFoundation's linear output maps reference white to 100 nits.
        // Ask Core Animation to roll highlights into the available display headroom.
        if (!_standard) _surface.EDRMetadata=[CAEDRMetadata HDR10MetadataWithDisplayInfo:nil contentInfo:nil opticalOutputScale:100];
        // What an HDR release says of itself, so that the system treats this the same.
        if (_lifting.converts) _surface.EDRMetadata=[CAEDRMetadata HDR10MetadataWithMinLuminance:.0001 maxLuminance:1000 opticalOutputScale:100];
        // An ordinary film brings its own with the first frame.
        CGColorSpaceRef space=CGColorSpaceCreateWithName(wide ? kCGColorSpaceExtendedLinearDisplayP3 : kCGColorSpaceITUR_709);
        _surface.colorspace=space;
        CGColorSpaceRelease(space);
        _surface.hidden=YES;
        [self resize];
        [layer.superlayer insertSublayer:_surface above:layer];
        // More bits than the film has would come out slightly brighter.
        if (_standard) _output=[[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:@{
            (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(_bits>8 ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange),
            (__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES}];
        else _output=[[AVPlayerItemVideoOutput alloc] initWithOutputSettings:@{
            (__bridge NSString *)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_64RGBAHalf),
            (__bridge NSString *)kCVPixelBufferMetalCompatibilityKey:@YES,
            AVVideoAllowWideColorKey:@YES,
            AVVideoColorPropertiesKey:@{AVVideoColorPrimariesKey:AVVideoColorPrimaries_P3_D65,
                AVVideoTransferFunctionKey:AVVideoTransferFunction_Linear,
                AVVideoYCbCrMatrixKey:AVVideoYCbCrMatrix_ITU_R_2020}}];
        [_item addOutput:_output];
        _lastTime=CMTimeGetSeconds(_item.currentTime);
        #if TARGET_OS_IPHONE
        { UIScreen *screen=self.screen; _link=screen ? [screen displayLinkWithTarget:self selector:@selector(draw:)] : [CADisplayLink displayLinkWithTarget:self selector:@selector(draw:)]; }
#else
        _link=[self.view displayLinkWithTarget:self selector:@selector(draw:)];
        if (!_link) return NO;
#endif
        [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
        return YES;
    }
    return NO;
}
#ifdef SMPV_TEST_HDR
// The colour in the middle of the picture, as the screen gets it.
- (BOOL)shows:(const double *)colour within:(double)limit {
    if (_surface.hidden || !_pixels || !_standard) return NO;
    const uint32_t dot=((const uint32_t *)_pixels.contents)[200];
    const double seen[]={((dot>>20)&1023)/1023.,((dot>>10)&1023)/1023.,(dot&1023)/1023.};
    for (int i=0;i<3;i++) if (fabs(seen[i]-colour[i])>limit) {
        fprintf(stderr,"Saw %.4f %.4f %.4f\n",seen[0],seen[1],seen[2]); return NO;
    }
    return YES;
}
#endif
- (BOOL)takePicture:(void (^)(CGImageRef))done {
    if (!_standard || !_displaying || !_graph || !_frame || _asked) return NO;
    _asked=[done copy];
    _dirty=YES;
    return YES;
}
// The picture once more, beside the one for the screen, whose own dots nobody may read.
- (id<MTLBuffer>)copyOf:(id<MTLTexture>)frame at:(CGSize)size part:(CGRect)part command:(id<MTLCommandBuffer>)command {
    const NSUInteger w=(NSUInteger)MAX(1,llround(size.width)), h=(NSUInteger)MAX(1,llround(size.height)), row=w*4;
    if (w>16384 || h>16384) return nil;
    MTLTextureDescriptor *desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGR10A2Unorm width:w height:h mipmapped:NO];
    desc.usage=MTLTextureUsageRenderTarget; desc.storageMode=MTLStorageModePrivate;
    id<MTLTexture> copy=[_queue.device newTextureWithDescriptor:desc];
    id<MTLBuffer> dots=[_queue.device newBufferWithLength:row*h options:MTLResourceStorageModeShared];
    if (!copy || !dots) return nil;
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=copy;
    pass.colorAttachments[0].loadAction=MTLLoadActionClear;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> encoder=[command renderCommandEncoderWithDescriptor:pass];
    const uint32_t effect=5;
    [encoder setViewport:(MTLViewport){part.origin.x,part.origin.y,part.size.width,part.size.height,0,1}];
    [encoder setRenderPipelineState:_pipeline];
    [encoder setFragmentTexture:frame atIndex:0];
    const float step=0;
    [encoder setFragmentBytes:&effect length:sizeof(effect) atIndex:0];
    [encoder setFragmentBytes:&step length:sizeof(step) atIndex:2];
    [self giveColours:encoder on:!_comparing];
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [encoder endEncoding];
    id<MTLBlitCommandEncoder> blit=[command blitCommandEncoder];
    [blit copyFromTexture:copy sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0) sourceSize:MTLSizeMake(w,h,1)
                 toBuffer:dots destinationOffset:0 destinationBytesPerRow:row destinationBytesPerImage:row*h];
    [blit endEncoding];
    return dots;
}
// What the screen shows, in the colours of an ordinary PNG.
static CGImageRef PictureFrom(id<MTLBuffer> dots,size_t w,size_t h,CGColorSpaceRef space) {
    CFMutableDataRef data=CFDataCreateMutable(NULL,(CFIndex)(w*h*4));
    CFDataSetLength(data,(CFIndex)(w*h*4));
    const uint32_t *from=(const uint32_t *)dots.contents;
    uint8_t *to=CFDataGetMutableBytePtr(data);
    // Blue is lowest, ten bits each.
    for (size_t i=0;i<w*h;i++) for (int c=0;c<4;c++) to[i*4+c]=c==3 ? 255 : (uint8_t)(((from[i]>>(20-10*c)&1023)*255+511)/1023);
    CGDataProviderRef provider=CGDataProviderCreateWithCFData(data);
    CFRelease(data);
    CGImageRef shown=CGImageCreate(w,h,8,32,w*4,space,(CGBitmapInfo)kCGImageAlphaNoneSkipLast|kCGBitmapByteOrder32Big,provider,NULL,false,kCGRenderingIntentDefault);
    CGDataProviderRelease(provider);
    CGColorSpaceRef usual=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef page=CGBitmapContextCreate(NULL,w,h,8,0,usual,(CGBitmapInfo)kCGImageAlphaNoneSkipLast|kCGBitmapByteOrder32Big);
    CGColorSpaceRelease(usual);
    CGImageRef picture=NULL;
    if (page && shown) { CGContextDrawImage(page,CGRectMake(0,0,w,h),shown); picture=CGBitmapContextCreateImage(page); }
    CGContextRelease(page); CGImageRelease(shown);
    return picture;
}

- (void)stop {
    if (auto asked=_asked) { _asked=nil; asked(NULL); }
    [self dropStages];
    [self disableDolby];
    self.effect=0;
    [_link invalidate]; _link=nil;
    if (_output) [_item removeOutput:_output];
    [_surface removeFromSuperlayer];
    _displaying=NO; _surface=nil; _base=nil; _output=nil; _item=nil; _failure=nil; _onSize=nil; _target=nil; _scaler=nil; _scaled=nil; _lifting=nil; _room=nil; _textures=nil;
    if (_space) { CGColorSpaceRelease(_space); _space=NULL; }
    if (_frame) { CVPixelBufferRelease(_frame); _frame=NULL; }
    if (_narrow) { CVPixelBufferPoolRelease(_narrow); _narrow=NULL; }
}
// Nil where MetalFX has nothing to do or isn't there. Then the usual sizing follows.
- (id)scalerFrom:(NSUInteger)w by:(NSUInteger)h to:(CGSize)size {
#if __has_include(<MetalFX/MetalFX.h>)
    if (@available(iOS 16.0,macOS 13.0,*)) {
        const NSUInteger width=llround(size.width), height=llround(size.height);
        if (width<=w || height<=h || !NSClassFromString(@"MTLFXSpatialScalerDescriptor")) return nil;
        id<MTLFXSpatialScaler> known=_scaler;
        if (known && known.inputWidth==w && known.inputHeight==h && known.outputWidth==width && known.outputHeight==height) return known;
        MTLFXSpatialScalerDescriptor *d=[MTLFXSpatialScalerDescriptor new];
        d.inputWidth=w; d.inputHeight=h; d.outputWidth=width; d.outputHeight=height;
        d.colorTextureFormat=d.outputTextureFormat=MTLPixelFormatRGBA16Float;
        d.colorProcessingMode=MTLFXSpatialScalerColorProcessingModePerceptual;
        if (![MTLFXSpatialScalerDescriptor supportsDevice:_surface.device]) return nil;
        return _scaler=[d newSpatialScalerWithDevice:_surface.device];
    }
#endif
    return nil;
}
- (id<MTLTexture>)scale:(id<MTLTexture>)frame with:(id)fx on:(id<MTLCommandBuffer>)command {
#if __has_include(<MetalFX/MetalFX.h>)
    if (@available(iOS 16.0,macOS 13.0,*)) {
        id<MTLFXSpatialScaler> scaler=fx;
        _scaled=[self texture:_scaled width:scaler.outputWidth height:scaler.outputHeight usage:MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite|MTLTextureUsageRenderTarget|scaler.outputTextureUsage];
        if (!_scaled) return nil;
        scaler.colorTexture=frame; scaler.outputTexture=_scaled;
        [scaler encodeToCommandBuffer:command];
        return _scaled;
    }
#endif
    return nil;
}
- (id<MTLTexture>)texture:(id<MTLTexture>)old width:(NSUInteger)w height:(NSUInteger)h usage:(MTLTextureUsage)usage {
    if (old.width==w && old.height==h) return old;
    MTLTextureDescriptor *desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA16Float width:w height:h mipmapped:NO];
    desc.usage=usage;
    desc.storageMode=MTLStorageModePrivate;
    return [_surface.device newTextureWithDescriptor:desc];
}
// Whether the shaders work on pictures before they are due. On an iPad also where only the neural engine has much to do: with one picture in hand, each
// time it is busy with something else for a moment would be seen. Not in a drawn film, whose colour would lose more by that (`follows`).
- (BOOL)aheads {
    return _ahead>0 && (_heavy || _always || (_inParts && !_unable && !_holds && self.usesNeuralEngine)) && _standard && _graph && !_graph.moves && !_comparing && !_motion && !self.inBetween && !_dolby && !_raw && !_nativeDetail && ![_chain containsObject:@"MetalFX"];
}
// Whether colour gets the fine detail that only light still has (PPFollower.h). Not where only parts of a drawing are made anew, because colour would
// change a little beyond those.
- (BOOL)follows { return _follows && _standard && !(self.aheads && _holds && _inPart && _graph.reach!=NSNotFound); }
// How many pictures are asked for before they are due. The system uses the neural engine as well, and while it does a picture can take ten
// times as long, again and again. So a few more go through that than the shaders have made by then: those only take the room of the film.
- (int)reach { return _ahead+(self.usesNeuralEngine ? 3 : 0); }
- (CGSize)sizeOf:(CVPixelBufferRef)frame cut:(const bars::Cut &)cut {
    const CGSize size=partOf([SMPVEnhancedHDR dotsOf:_item.presentationSize in:_surface.drawableSize gravity:_base.videoGravity],cut,frame).size;
    return CGSizeMake(MAX(1,llround(size.width)),MAX(1,llround(size.height)));
}
- (BOOL)work:(SMPVWork *)work fits:(SMPVPicture *)picture as:(CGSize)size {
    return work && !work.failed && work->fill.serves([self fillOf:picture.number larger:picture.larger alone:picture.alone]) && work.texture.width==size.width && work.texture.height==size.height;
}
- (Filled)fillOf:(NSUInteger)number larger:(SMPVLarger *)larger alone:(BOOL)alone {
    return {number,(__bridge const void *)_graph,(__bridge const void *)larger,NULL,NULL,false,(bool)(!larger && !alone && number>_chipUntil && [self.stageName hasPrefix:@"Neural engine"]),(bool)self.follows};
}
// The film goes on from another place, so what was made ready isn't needed.
- (void)flow {
    ++_flow; [_ready removeAllObjects]; _unlike=_before=nil; _fresh=YES;
}
// Lets the shaders make the next pictures. One can be worked on while another waits its turn.
- (void)workAhead {
    if (!self.aheads || !_ready.count || _surface.drawableSize.width<1 || _surface.drawableSize.height<1) return;
    int count=0;
    for (SMPVPicture *picture in _ready) {
        const CGSize size=[self sizeOf:picture.frame cut:picture.cut];
        // Each of them is as large as the screen.
        if (++count>_ahead) return;
        if ([self work:picture.work fits:picture as:size]) continue;
        if ([self work:_newest fits:picture as:size]) { picture.work=_newest; continue; }
        if (_working>=2) return;
        NSMutableArray *held=[NSMutableArray array];
        const BOOL ten=CVPixelBufferGetPixelFormatType(picture.frame)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
        id<MTLTexture> luma=[self textureOf:picture.frame format:ten ? MTLPixelFormatR16Unorm : MTLPixelFormatR8Unorm plane:0 keep:held],
            chroma=[self textureOf:picture.frame format:ten ? MTLPixelFormatRG16Unorm : MTLPixelFormatRG8Unorm plane:1 keep:held], to=nil;
        if (!_spare) _spare=[NSMutableArray array];
        @synchronized(_spare) {
            while (_spare.count && !to) {
                to=_spare.lastObject; [_spare removeLastObject];
                if (to.width!=size.width || to.height!=size.height) to=nil;
            }
        }
        to=[self texture:to width:size.width height:size.height usage:MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite|MTLTextureUsageRenderTarget];
        SMPVMetalGraph *graph=_graph;
        SMPVWork *work=[SMPVWork new];
        work.others=_spare; work.texture=to;
        work->fill=[self fillOf:picture.number larger:picture.larger alone:picture.alone];
        id<MTLCommandBuffer> command=[_queue commandBuffer];
        // Where only a part is new, the rest is what was made before. Without that it is all drawn once more.
        SMPVWork *on=picture.areas && _newest && _newest.texture!=to && !_newest.failed && _newest->fill.number==picture.on && _newest->fill.graph==work->fill.graph && !_newest->fill.waits && _newest->fill.follows==work->fill.follows &&
            _newest.texture.width==size.width && _newest.texture.height==size.height ? _newest : nil;
        if (on && to && command) {
            id<MTLBlitCommandEncoder> rest=[command blitCommandEncoder];
            [rest copyFromTexture:on.texture sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,0,0) sourceSize:MTLSizeMake(to.width,to.height,1)
                        toTexture:to destinationSlice:0 destinationLevel:0 destinationOrigin:MTLOriginMake(0,0,0)];
            [rest endEncoding];
        }
        graph.larger=picture.larger; graph.waitsForLarger=work->fill.waits; graph.bypass=NO; graph.follows=work->fill.follows; graph.sharper=_sharper; graph.drawn=_drawn; graph.areas=on ? picture.areas : nil;
        [self right:picture.frame light:&luma colour:&chroma on:command];
        // It is tried once more when it is due, and what goes wrong then is dealt with there.
        const BOOL encoded=luma && chroma && to && command && [graph encodeVideo:luma chroma:chroma as:SMPVVideoOf(picture.frame) to:to command:command];
        graph.areas=nil;
        if (!encoded) { _heavy=_always=NO; _unable=YES; return; }
        if (on) _parts++;
        const double part=graph.part;
        if (picture.larger) [held addObject:picture.larger];
        [held addObject:work];
        picture.work=_newest=work;
        _working++;
        const double began=CACurrentMediaTime();
        [command addCompletedHandler:^(id<MTLCommandBuffer> buffer) {
            const double from=buffer.GPUStartTime, until=buffer.GPUEndTime, took=CACurrentMediaTime()-began;
            const BOOL failed=buffer.status==MTLCommandBufferStatusError || on.failed;
            dispatch_async(dispatch_get_main_queue(),^{
                [held removeAllObjects];
                self->_working--;
                work.done=YES; work.failed=failed;
                // It may begin while the last steps of the one before are drawn. Nothing counts twice.
                const double spent=MAX(0.,until-MAX(from,self->_drawnUntil))*1000.;
                self->_drawnUntil=MAX(until,self->_drawnUntil);
                if (!self->_output) return;
                if (failed) { self->_heavy=self->_always=NO; self->_unable=YES; return; }
                self->_worked+=spent; self->_counted++;
                // Those that the graphics chip did by itself say nothing about the others.
                if (picture.alone) self->_whole+=(spent/part-self->_whole)*(self->_whole ? .1 : 1);
                else self->_workDelay+=(MIN(.15,took)-self->_workDelay)*(self->_workDelay ? .1 : 1);
                if (graph==self->_graph) self->_gpuMilliseconds=spent;
                // Of most of a picture, what all of it would have taken. Less says little about that.
                if (!picture.alone && part>.5 && graph==self->_graph) {
                    self->_spent+=spent/part; self->_timed++;
                    [self weigh];
                }
                [self workAhead];
            });
        }];
        [command commit];
    }
}
// The first of them that is due by now, and what is over by then is left out: the one after it should be on the screen already.
- (void)showDue:(double)now screen:(double)screen {
    const double length=_fps>0 ? 1/_fps : .04;
    auto made=[&](SMPVPicture *picture) { return picture.work.done && [self work:picture.work fits:picture as:[self sizeOf:picture.frame cut:picture.cut]]; };
    while (SMPVPicture *first=_ready.firstObject) {
        const double at=CMTimeGetSeconds(first.time);
        SMPVPicture *second=_ready.count>1 ? _ready[1] : nil;
        const BOOL left=!first.soon && at>now+length*(self.reach+3)+.3;     // the film was there before, and isn't any longer
        if (left || (second && !first.soon && CMTimeGetSeconds(second.time)<=screen+.001 && made(second))) {
            if (!left && _base.player.rate>0 && second.number!=first.number) _drops++;
            [_ready removeObjectAtIndex:0];
            continue;
        }
        // As in showInTurn. The clock may come only once for each picture; scale the slack with frame duration so 50/60 fps doesn't over-queue drawables.
        if (!first.soon && at>now+(self.tight ? MIN(.009,length*.25) : .001)) return;
        // Too late to wait for it any longer, as while the window changes its size.
        if (!made(first) && at>screen-.15) return;
        [self showNext];
        return;
    }
}
// The one after the last picture, as long as there is time to make it, and up to a few ahead. Otherwise the first one that can be ready
// when it is due.
- (CMTime)nextAfter:(CMTime)time {
    const double length=_fps>0 ? 1/_fps : .04, soonest=CMTimeGetSeconds(time), last=CMTimeGetSeconds(_takenTime);
    if (_base.player.rate<=0 || !isfinite(soonest)) return time;
    if (!isfinite(last) || soonest-last>1 || last-soonest>length*(self.reach+2)+.3) [self flow];
    if (_fresh || last+length*1.5<soonest) return time;
    for (double at=last+length*1.5;at<=soonest+length*self.reach;at+=length) {
        const CMTime next=CMTimeMakeWithSeconds(at,90000);
        if ([_output hasNewPixelBufferForItemTime:next]) return next;
    }
    return kCMTimeInvalid;
}
// Whether pictures go past the neural engine, because something else has it. One that is paused waits for it.
- (BOOL)passesEngine { return _held.on && _base.player.rate>0; }
// What the neural engine should have given back long ago is shown without that (playback::Held). What it makes of them comes too late and isn't used.
- (void)passEngine {
    const double waited=MAX(MAX(_enlarger.waiting,_leaving.waiting),_motion.waiting);
    if (!_held.goesOn(CACurrentMediaTime(),_held.on || _base.player.rate>0 ? waited : 0,MAX(_enlarger.delay,_motion.delay)/1000,(int)_ready.count) || !self.passesEngine) return;
    NSArray<SMPVPicture *> *out=[_out copy];
    [_out removeAllObjects];
    for (SMPVPicture *first in out) for (SMPVPicture *picture in [@[first] arrayByAddingObjectsFromArray:first.behind ?: @[]]) {
        // Those like it that wait for it have nothing to go on from either, so none of them is only a small part.
        NSMutableArray<SMPVPicture *> *all=[NSMutableArray arrayWithObject:picture];
        for (NSUInteger i=0;i<all.count;i++) {
            all[i].passed=YES; all[i].alone=NO; all[i].areas=nil;
            [all addObjectsFromArray:all[i].repeats ?: @[]];
        }
        [self add:picture];
    }
}
// The next frame that is due, looked for early by as long as drawing takes, so that it is on time when done.
- (void)takeFrame:(CMTime)time {
    const BOOL ahead=self.aheads;
    if (!_ready) _ready=[NSMutableArray array];
    [self shiftWhile:ahead];
    const CMTime now=time;
    if (self.tight && _byPicture && _fps>0 && _base.player.rate>0 && !_fresh && CMTIME_IS_NUMERIC(time)) {
        AVPlayerItemVideoOutput *film=_output;
        const double next=playback::inTurn(CMTimeGetSeconds(time),CMTimeGetSeconds(_takenTime),_fps,
            [film](double at) { return (bool)[film hasNewPixelBufferForItemTime:CMTimeMakeWithSeconds(at,90000)]; });
        time=isfinite(next) ? CMTimeMakeWithSeconds(next,90000) : kCMTimeInvalid;
    }
    // With pictures in between it is taken in its turn as well. Beside the network for anime they have a rule of their own (playback::Between).
    const BOOL fills=_motion && !self.besideAnime;
    BOOL away=NO, alone=NO;
    const double asked=CMTimeGetSeconds(time);
    if (fills && _fps>0 && _base.player.rate>0 && !_fresh && CMTIME_IS_NUMERIC(time)) {
        AVPlayerItemVideoOutput *film=_output;
        const double taken=CMTimeGetSeconds(_takenTime), next=playback::Smoother::turn(asked,taken,1/_fps,_screenTime,
            [film](double at) { return (bool)[film hasNewPixelBufferForItemTime:CMTimeMakeWithSeconds(at,90000)]; });
        away=playback::Smoother::away(taken,1/_fps,_screenTime);
        if (next!=asked) time=CMTimeMakeWithSeconds(next,90000);
    }
    // Frames that are still being worked on hold back the next, unless the film goes on without them.
    [self passEngine];
    const BOOL passes=self.passesEngine;
    const NSUInteger pending=passes ? 0 : _enlarger.pending+_leaving.pending;
    if ((!_enlarger || pending<(_motion ? 1 : _enlarger.room)) && (passes || !_motion.pending) && (ahead ? _ready.count+pending<(NSUInteger)self.reach+2 : _ready.count<(fills ? playback::Smoother::Room : 2)) &&
        (!ahead || CMTIME_IS_NUMERIC(time=[self nextAfter:time])) && CMTIME_IS_NUMERIC(time) && [_output hasNewPixelBufferForItemTime:time]) {
        CMTime pts=kCMTimeInvalid;
        CVPixelBufferRef next=[_output copyPixelBufferForItemTime:time itemTimeForDisplay:&pts];
        if (next) {
            const double length=_fps>0 ? 1/_fps : .04, gap=CMTimeGetSeconds(CMTimeSubtract(pts,_takenTime));
            if (_base.player.rate>0 && _frame && !_fresh && gap>length*1.6 && gap<1) { const int left=(int)round(gap/length)-1; _drops+=(NSUInteger)left; if (away) _smoother.missed+=left; }
            if (fills && _base.player.rate>0 && !_fresh && playback::Smoother::alone(asked,CMTimeGetSeconds(pts),_call*_base.player.rate)) { alone=YES; _smoother.missed+=.5; }
            if (gap<=0 || gap>1) [self flow];
            _takenTime=pts; _taken++;
            SMPVPicture *picture=[SMPVPicture new];
            picture.flow=_flow; picture.soon=ahead && _fresh; _fresh=NO;
            bars::Cut cut;
            next=[self narrowed:next cut:&cut];
            picture.frame=next; picture.time=pts; picture.cut=cut;
            CVPixelBufferRelease(next);
            [self startStagesFor:next];
            const aside::Shift shift=[self shiftOf:next];
            PPSetAside(next,shift);
            // What was made before its colours went back can't be used for this one.
            if (_unlike && !(PPAsideOf(_unlike.frame)==shift)) _unlike=nil;
            // In a drawn film a picture often stands still for a while. Nothing is worked out twice for that.
            SMPVPicture *like=_unlike;
            const BOOL follows=!_motion && _standard && !_graph.moves && like && like.cut==cut && (like.alone || (like.done ? (like.larger!=nil)==(_enlarger!=nil) : like.worker && (like.worker==_enlarger || like.worker==_leaving)));
            changes::Drawn::Answer fresh=changes::Drawn::All;
            NSData *areas=nil;
            BOOL little=NO;
            if (ahead && _holds && _inPart && _graph.reach!=NSNotFound) {
                if (!follows) _seen.clear();
                // The rest can only come from a picture that has everything, also what the neural engine does.
                fresh=[self changes:next cut:cut parts:like.alone || like.larger || like.worker || ![self.stageName hasPrefix:@"Neural engine"] areas:&areas little:&little];
            } else if (_holds && _inPart && _enlarger && [SMPVFrameStage isForAnime:_enlarger.name] && changes::Drawn::takes(CVPixelBufferGetWidth(next),CVPixelBufferGetHeight(next))) {
                // Here the network makes the picture, and it can do that for a part as well.
                if (!follows || like.passed) _seen.clear();
                NSData *windows=nil;
                fresh=[self changes:next windows:&windows];
                if (fresh==changes::Drawn::Parts) { picture.windows=windows; picture.base=like; _parts++; fresh=changes::Drawn::All; }
            } else {
                _seen.clear();
                if (follows && [SMPVEnhancedHDR repeats:next of:like.frame drawn:_holds]) fresh=changes::Drawn::Same;
            }
            if (fresh==changes::Drawn::Parts) { picture.areas=areas; picture.on=like.number; picture.alone=little; }
            if (picture.alone) {
                _unlike=picture;
                if (like.done) [self add:picture];
                else { if (!like.repeats) like.repeats=[NSMutableArray array]; [like.repeats addObject:picture]; }
                return;
            }
            if (fresh==changes::Drawn::Same) {
                picture.number=like.number; picture.again=YES; picture.alone=like.alone; _stills++; _counted++;
                if (like.done) { picture.larger=like.larger; [_ready addObject:picture]; }
                else { if (!like.repeats) like.repeats=[NSMutableArray array]; [like.repeats addObject:picture]; }
                if (!ahead) [self showInTurn:now];
                return;
            }
            _unlike=picture;
            SMPVPicture *before=_before;
            _before=_motion ? picture : nil;
            const BOOL smooth=_motion && !passes && !alone && before && _base.player.rate>0 && gap>length*.6 && gap<length*1.5 &&
                CVPixelBufferGetWidth(before.frame)==CVPixelBufferGetWidth(next) && ![SMPVEnhancedHDR cutFrom:before.frame to:next];
            if (!smooth) [self finish:@[picture]];
            else {
                __weak SMPVEnhancedHDR *weakSelf=self;
                const NSUInteger ticket=_stageTicket;
                [self out:picture then:nil];
                [_motion between:before.frame time:before.time and:next time:pts done:^(CVPixelBufferRef middle) {
                    SMPVEnhancedHDR *me=weakSelf;
                    if (!me || me->_stageTicket!=ticket) return;
                    [me->_out removeObject:picture];
                    if (!middle) { [me betweenFailed]; [me->_motion stop]; me->_motion=nil; if (!picture.passed) [me finish:@[picture]]; return; }
                    if (picture.passed) return;
                    SMPVPicture *half=[SMPVPicture new];
                    half.flow=picture.flow; half.frame=middle; half.time=CMTimeMultiplyByFloat64(CMTimeAdd(before.time,pts),.5);
                    // It was made of the two as the film has them.
                    PPSetAside(middle,PPAsideOf(picture.frame));
                    me->_made++;
                    // Too slow for its own good: then the film as it is. Beside the network for anime both count together (`weigh`).
                    if (!me.besideAnime && me->_smoother.goes(me->_motion.milliseconds/1000,me.frameLength,me->_call)) [me fillsNoMore];
                    [me finish:@[half,picture]];
                    if (me->_motionFailed) [me endBetween];
                }];
            }
        }
    }
    // While the film is paused no other frame comes, so the one that shows goes there too. Where the slider "Lines" was moved, what was made ahead has the
    // lines from before, and it comes again when the film goes on.
    if (_otherLines && _enlarger && _base.player.rate==0 && _ready.count) [self flow];
    if (_frame && _base.player.rate==0 && (ahead || !_ready.count || self.waitsForEngine) && !_enlarger.pending && !_motion.pending && self.wantsEngine) {
        const int w=(int)CVPixelBufferGetWidth(_frame), h=(int)CVPixelBufferGetHeight(_frame);
        const BOOL takes=[self takes:w by:h deep:CVPixelBufferGetPixelFormatType(_frame)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange];
        if (takes || _otherFailed || _shifted) [self startStagesFor:_frame];
        if (_enlarger.width==w && _enlarger.height==h) {
            SMPVPicture *same=[SMPVPicture new];
            same.frame=_frame; same.time=_frameTime; same.cut=_cut; same.flow=_flow; same.soon=same.once=YES;
            _otherLines=NO;
            [self finish:@[same]];
        }
    }
    if (!ahead) [self showInTurn:now];
}
// What was made ready ahead still waits until it is due.
- (void)showInTurn:(CMTime)time {
    SMPVPicture *first=_ready.firstObject;
    const double early=first ? CMTimeGetSeconds(CMTimeSubtract(first.time,time)) : 0;
    // One that is a few milliseconds early waits for its moment on the way to the screen (playback::momentOf).
    if (first.soon || !(early>(self.tight ? .009 : .001) && early<(self.reach+3)/(_fps>0 ? _fps : 25)+.3)) [self showNext];
}
// One that is due and still waits needs a clock that comes more often than there are pictures. So does one that the neural engine should have been done
// with, and an engine that needs nearly all the time there is: what is done just after the clock came would wait for the time of another picture. Where
// pictures are made ahead the engine doesn't matter, because there are others until it is done.
- (void)keepUp:(double)now {
    SMPVPicture *first=_ready.firstObject;
    const double length=self.frameLength;
    const BOOL waits=_oneEach && _base.player.rate>0 && ((first && !first.soon && CMTimeGetSeconds(first.time)<=now) ||
        (_byPicture && (_enlarger.waiting>length*.9 || _enlarger.delay>length*700)));
    if (!_behind.changes(CACurrentMediaTime(),waits)) return;
    if (_behind.on) _hurries++;
    [self keepPace];
}
- (void)showNext {
    SMPVPicture *picture=_ready.firstObject;
    if (!picture) return;
    [_ready removeObjectAtIndex:0];
    // What is on the screen already stays there. In HDR its brightness may still be settling, so there it is drawn once more.
    const BOOL shown=picture.again && !_dirty && (!_lifting || _lifting.converts) && _displaying && picture.number==_number && picture.larger==_larger;
    const BOOL other=_frame!=picture.frame;
    if (_frame) CVPixelBufferRelease(_frame);
    _frame=CVPixelBufferRetain(picture.frame); _cut=picture.cut; _frameTime=picture.time; _place=_beat.of(CMTimeGetSeconds(picture.time),_fps>0 ? 1/_fps : 0); _larger=picture.larger; _number=picture.number; _work=picture.work; _alone=picture.alone;
    if (_number>_linesFrom) _otherLines=NO;
    _without+=picture.passed;
    if (shown) _stale=0; else _dirty=YES;
    if (other) [self rightStill];
}
// Whether a drawing is still the one before, as changes::Drawn tells it.
static BOOL stays(const uint8_t *x,size_t rx,const uint8_t *y,size_t ry,size_t across,size_t rows,bool deep) {
    const size_t wide=deep ? 2 : 1, bands=(rows+7)/8, most=(size_t)(across*rows*changes::Mean);
    size_t all=0;
    if (across<16 || rows<8) return NO;
    // Bands far from each other first, because a new drawing is told by one of those.
    for (size_t from=0;from<11;from++) for (size_t band=(from+5)%11;band<bands;band+=11) {
        const size_t row=MIN(band*8,rows-8);
        for (size_t i=0;i<across;i+=16) {
            const size_t at=MIN(i,across-16)*wide;
            uint32_t apart[2];
            changes::fieldsApart(x+row*rx+at,rx,y+row*ry+at,ry,deep,apart);
            if (apart[0]>changes::Most || apart[1]>changes::Most) return NO;
            all+=apart[0]+apart[1];
        }
        if (all>most) return NO;
    }
    return YES;
}
// Whether two pictures have the same values everywhere, or for a drawn film, look the same. Those that differ do so in the first rows
// that are looked at. Only up to 1080p, because larger ones take too long to go through.
+ (BOOL)repeats:(CVPixelBufferRef)a of:(CVPixelBufferRef)b drawn:(BOOL)drawn {
    const size_t h=CVPixelBufferGetHeight(a), w=CVPixelBufferGetWidth(a), planes=CVPixelBufferGetPlaneCount(a);
    if (a==b) return YES;
    if (planes!=2 || CVPixelBufferGetPlaneCount(b)!=2 || w!=CVPixelBufferGetWidth(b) || h!=CVPixelBufferGetHeight(b) || w*h>1920*1088 ||
        CVPixelBufferGetPixelFormatType(a)!=CVPixelBufferGetPixelFormatType(b)) return NO;
    const size_t bytes=CVPixelBufferGetPixelFormatType(a)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange ? 2 : 1;
    if (CVPixelBufferLockBaseAddress(a,kCVPixelBufferLock_ReadOnly)) return NO;
    BOOL same=CVPixelBufferLockBaseAddress(b,kCVPixelBufferLock_ReadOnly)==kCVReturnSuccess;
    const BOOL locked=same;
    for (size_t plane=0;plane<2 && same;plane++) {
        const uint8_t *x=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(a,plane), *y=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(b,plane);
        const size_t rx=CVPixelBufferGetBytesPerRowOfPlane(a,plane), ry=CVPixelBufferGetBytesPerRowOfPlane(b,plane), rows=CVPixelBufferGetHeightOfPlane(a,plane);
        const size_t across=CVPixelBufferGetWidthOfPlane(a,plane)*(plane+1);
        same=x && y;
        if (same && drawn) { same=stays(x,rx,y,ry,across,rows,bytes==2); continue; }
        // Every 61st row first, and then those between.
        for (size_t from=0;from<61 && same;from++) for (size_t row=(from+30)%61;row<rows && same;row+=61) same=!memcmp(x+row*rx,y+row*ry,across*bytes);
    }
    if (locked) CVPixelBufferUnlockBaseAddress(b,kCVPixelBufferLock_ReadOnly);
    CVPixelBufferUnlockBaseAddress(a,kCVPixelBufferLock_ReadOnly);
    return same;
}
// Where a picture of a drawn film differs from the one before, and whether that is little enough for the graphics chip alone, so that the
// neural engine can rest. Everywhere, if parts aren't wanted.
- (changes::Drawn::Answer)changes:(CVPixelBufferRef)frame cut:(const bars::Cut &)cut parts:(BOOL)parts areas:(NSData **)areas little:(BOOL *)little {
    const OSType format=CVPixelBufferGetPixelFormatType(frame);
    if (CVPixelBufferGetPlaneCount(frame)!=2 || CVPixelBufferLockBaseAddress(frame,kCVPixelBufferLock_ReadOnly)) { _seen.clear(); return changes::Drawn::All; }
    changes::Plane planes[2];
    for (size_t i=0;i<2;i++) planes[i]={(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(frame,i),CVPixelBufferGetBytesPerRowOfPlane(frame,i),CVPixelBufferGetWidthOfPlane(frame,i)*(i+1),CVPixelBufferGetHeightOfPlane(frame,i)};
    std::vector<PPArea> found;
    const CGSize size=[self sizeOf:frame cut:cut];
    if (size.width<planes[0].across || size.height<planes[0].rows || PPAsideOf(frame).any()) parts=NO;
    // Half of the time that there is for a picture, and never more than half of the picture. Without a figure for that yet, a quarter.
    const double most=_whole>0 ? MIN(.5,500*self.frameLength/_whole) : .25;
    const int around=(int)_graph.reach*2;
    const auto answer=planes[0].dots && planes[1].dots ? _seen.look(planes,format==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,around,parts ? .9 : 0,found) : changes::Drawn::All;
    *little=changes::Drawn::sizeOf(found,around,(int)planes[0].across,(int)planes[0].rows)<=most;
    CVPixelBufferUnlockBaseAddress(frame,kCVPixelBufferLock_ReadOnly);
    *areas=[NSData dataWithBytes:found.data() length:found.size()*sizeof(PPArea)];
    return answer;
}
// The same for the network for anime, which does the picture in windows where one or two of them hold what is new (PPWindows.h).
- (changes::Drawn::Answer)changes:(CVPixelBufferRef)frame windows:(NSData **)windows {
    if (!_enlarger.hasWindows) [self readyWindows];
    if (CVPixelBufferGetPlaneCount(frame)!=2 || CVPixelBufferLockBaseAddress(frame,kCVPixelBufferLock_ReadOnly)) { _seen.clear(); return changes::Drawn::All; }
    changes::Plane planes[2];
    for (size_t i=0;i<2;i++) planes[i]={(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(frame,i),CVPixelBufferGetBytesPerRowOfPlane(frame,i),CVPixelBufferGetWidthOfPlane(frame,i)*(i+1),CVPixelBufferGetHeightOfPlane(frame,i)};
    const BOOL ten=CVPixelBufferGetPixelFormatType(frame)==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, parts=_enlarger.hasWindows && !PPAsideOf(frame).any();
    std::vector<PPArea> found;
    auto answer=planes[0].dots && planes[1].dots ? _seen.look(planes,ten,windows::Spread+windows::Around,parts ? .6 : 0,found) : changes::Drawn::All;
    if (answer==changes::Drawn::Parts) {
        const CGSize whole=_enlarger.windowsFor;
        const auto all=windows::over(found,(int)planes[0].across,(int)planes[0].rows,(int)whole.width,(int)whole.height);
        if (all.empty()) { _seen.take(planes,ten); answer=changes::Drawn::All; }
        else *windows=[NSData dataWithBytes:all.data() length:all.size()*sizeof(windows::Window)];
    }
    CVPixelBufferUnlockBaseAddress(frame,kCVPixelBufferLock_ReadOnly);
    return answer;
}
// That takes a second one of the network, which is made ready meanwhile, once the first one runs.
- (void)readyWindows {
    SMPVFrameStage *stage=_enlarger;
    if (stage.windowsAsked || !stage.knows || _stageStarting || _otherStarting || _shifting) return;
    stage.windowsAsked=YES;
    dispatch_async(_compiler,^{
        SMPVFrameStage *small=[stage stageForWindows];
        dispatch_async(dispatch_get_main_queue(),^{ [stage useWindowsOf:small]; });
    });
}
- (void)add:(SMPVPicture *)picture {
    picture.done=YES;
    if (picture.flow!=_flow || (picture.once && CMTimeCompare(picture.time,_frameTime)<0)) { picture.repeats=nil; return; }
    if (picture.soon) [_ready insertObject:picture atIndex:0]; else [_ready addObject:picture];
    NSArray<SMPVPicture *> *later=picture.repeats;
    picture.repeats=nil;
    for (SMPVPicture *next in later) {
        if (!next.again) { [self add:next]; continue; }
        next.larger=picture.larger; [_ready addObject:next];
    }
}
// The neural engine has that one now, and gets those behind it afterwards.
- (void)out:(SMPVPicture *)picture then:(NSArray<SMPVPicture *> *)behind {
    if (!_out) _out=[NSMutableArray array];
    picture.behind=behind;
    [_out addObject:picture];
}
// Enlarged one after another where that is asked for, then ready.
- (void)finish:(NSArray<SMPVPicture *> *)pictures {
    SMPVFrameStage *enlarger=_enlarger;
    SMPVPicture *first=pictures.firstObject;
    if (!first) return;
    NSArray *rest=[pictures subarrayWithRange:NSMakeRange(1,pictures.count-1)];
    NSData *windows=first.windows;
    SMPVPicture *base=first.base;
    first.windows=nil; first.base=nil;
    if (enlarger && self.passesEngine) first.passed=YES;
    if (!enlarger || first.passed || enlarger.width!=(int)CVPixelBufferGetWidth(first.frame) || enlarger.height!=(int)CVPixelBufferGetHeight(first.frame)) {
        [self add:first]; [self finish:rest];
        return;
    }
    __weak SMPVEnhancedHDR *weakSelf=self;
    const NSUInteger ticket=_stageTicket;
    first.worker=enlarger;
    const aside::Shift was=PPAsideOf(first.frame);
    [self out:first then:rest];
    void (^made)(SMPVLarger *)=^(SMPVLarger *larger) {
        SMPVEnhancedHDR *me=weakSelf;
        if (!me || me->_stageTicket!=ticket) return;
        [me->_out removeObject:first]; first.behind=nil;
        if (!larger) { if (!first.passed) [me add:first]; [me stageFailed:@"It stopped working"]; return; }
        if (first.passed) return;
        // Its colours were put back meanwhile, as in a paused picture, and this was made without that. So once more.
        if (first.flow==me->_flow && !(PPAsideOf(first.frame)==was)) { [me finish:pictures]; return; }
        first.larger=larger;
        [me add:first];
        [me finish:rest];
    };
    if (windows && base) [enlarger enlarge:first.frame windows:windows on:base.frame done:made]; else [enlarger enlarge:first.frame time:first.time done:made];
}
// Between two shots there is nothing to put in the middle. Compares brightness on a coarse grid.
+ (BOOL)cutFrom:(CVPixelBufferRef)a to:(CVPixelBufferRef)b {
    if (!CVPixelBufferIsPlanar(a) || CVPixelBufferGetPixelFormatType(a)!=kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange || CVPixelBufferGetPixelFormatType(b)!=CVPixelBufferGetPixelFormatType(a)) return YES;
    CVPixelBufferLockBaseAddress(a,kCVPixelBufferLock_ReadOnly); CVPixelBufferLockBaseAddress(b,kCVPixelBufferLock_ReadOnly);
    const uint8_t *x=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(a,0), *y=(const uint8_t *)CVPixelBufferGetBaseAddressOfPlane(b,0);
    const size_t w=CVPixelBufferGetWidth(a), h=CVPixelBufferGetHeight(a), rx=CVPixelBufferGetBytesPerRowOfPlane(a,0), ry=CVPixelBufferGetBytesPerRowOfPlane(b,0);
    int before[32]={}, after[32]={}, count=0;
    for (size_t j=0;j<36;j++) for (size_t i=0;i<64;i++) {
        const size_t px=(i*2+1)*w/128, py=(j*2+1)*h/72;
        before[x[py*rx+px]>>3]++; after[y[py*ry+px]>>3]++; count++;
    }
    CVPixelBufferUnlockBaseAddress(b,kCVPixelBufferLock_ReadOnly); CVPixelBufferUnlockBaseAddress(a,kCVPixelBufferLock_ReadOnly);
    // Movement leaves about as much of each brightness as there was. Another shot doesn't.
    int moved=0;
    for (int i=0;i<32;i++) moved+=abs(before[i]-after[i]);
    return moved>count*.7;
}
- (BOOL)takeRawFrame:(CMTime)time {
    if (!_rawFrame || !CMTIME_IS_NUMERIC(_frameTime) || CMTimeCompare(_rawTime,_frameTime)!=0) {
        CMTime pts=kCMTimeInvalid;
        CVPixelBufferRef next=[_raw copyPixelBufferForItemTime:time itemTimeForDisplay:&pts];
        if (next) {
            if (_rawFrame) CVPixelBufferRelease(_rawFrame);
            _rawFrame=next; _rawTime=pts;
        }
    }
    if (!_rawFrame || !CMTIME_IS_NUMERIC(_rawTime) || !CMTIME_IS_NUMERIC(_frameTime) ||
        CMTimeCompare(_rawTime,_frameTime)!=0) {
        if (!_syncDeadline) _syncDeadline=CACurrentMediaTime()+.35;
        _dolbyLayer.hidden=YES;
        if (CACurrentMediaTime()>_syncDeadline) [self fallbackToHDR];
        return NO;
    }
    _syncDeadline=0;
    return YES;
}
// The frame, or one plane of it, for as long as the graphics chip needs it.
- (id<MTLTexture>)textureOf:(CVPixelBufferRef)buffer format:(MTLPixelFormat)format plane:(size_t)plane keep:(NSMutableArray *)held {
    return [_textures textureOf:buffer plane:plane format:format usage:MTLTextureUsageShaderRead keep:held];
}
- (void)useColoursOf:(CVPixelBufferRef)frame {
    NSMutableDictionary *tags=[CFBridgingRelease(CVBufferCopyAttachments(frame,kCVAttachmentMode_ShouldPropagate)) mutableCopy];
    NSString *primaries=tags[(__bridge id)kCVImageBufferColorPrimariesKey], *matrix=tags[(__bridge id)kCVImageBufferYCbCrMatrixKey];
    // Some frames of a film say that nobody knows its colours (2), and Apple's player fills that in on others. Always the same way here.
    if (primaries && CVColorPrimariesGetIntegerCodePointForString((__bridge CFStringRef)primaries)==2) {
        const BOOL old=[matrix isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_ITU_R_601_4];
        if (old || [matrix isEqual:(__bridge id)kCVImageBufferYCbCrMatrix_ITU_R_709_2]) {
            tags[(__bridge id)kCVImageBufferColorPrimariesKey]=(__bridge id)(!old ? kCVImageBufferColorPrimaries_ITU_R_709_2
                : CVPixelBufferGetHeight(frame)==576 ? kCVImageBufferColorPrimaries_EBU_3213 : kCVImageBufferColorPrimaries_SMPTE_C);
            [tags removeObjectForKey:(__bridge id)kCVImageBufferCGColorSpaceKey];
        }
    }
    CGColorSpaceRef space=tags ? CVImageBufferCreateColorSpaceFromAttachments((__bridge CFDictionaryRef)tags) : NULL;
    if (space && !(_space && CFEqual(space,_space))) {
        if (_lifting) [_lifting useColoursOf:space]; else _surface.colorspace=space;
        if (_space) CGColorSpaceRelease(_space);
        _space=CGColorSpaceRetain(space);
        _appleGamma=[SMPVEnhancedHDR gammaOf:space];
    }
    if (space) CGColorSpaceRelease(space);
}
- (void)draw:(CADisplayLink *)link {
    // Once nothing of the film's own is being worked on, so that nothing of it gets lost.
    if ((_endsBetween || _pausesBetween) && !_preparing && (!_motion || (!_enlarger.pending && !_leaving.pending && !_motion.pending))) {
        if (_endsBetween) [self leaveBetween]; else [self pauseBetween];
    }
    if (_motionFailed && _motion && !_motion.pending) [self endBetween];
    // Nothing moves, nothing was changed, and nothing is still being worked on.
    const BOOL still=_base.player.rate==0 && !_dirty && !_waiting && _started.empty() && !_enlarger.pending && !_motion.pending && !self.wantsEngine;
    if (_rest.changes(CACurrentMediaTime(),still)) [self keepPace];
    // A frame between two others can only be made once the second is there.
    const double made=(_enlarger.delay*(_motion ? 2 : 1)+_motion.delay)/1000, apart=self.frameLength/self.slowness,
        outside=!_motion ? made : self.besideAnime ? made+apart/2+.004 : playback::Smoother::lead(made,apart,_call>0 ? _call : 1/60.);
    _smoother.plays(_base.player.rate);
    const BOOL ahead=self.aheads;
    // An ordinary film that takes little time to draw is drawn picture by picture, when each is due, also where the neural engine enlarged it before.
    // It too is handed over a little before that and waits for its moment, or it would be late whenever the app is busy or the engine needs longer.
    const BOOL soon=!ahead && _standard && _graph && !_motion && !self.inBetween && !_comparing && !_dolby && !_raw && !_nativeDetail;
    if (const BOOL each=ahead || soon; soon!=_byPicture || each!=_oneEach) { _byPicture=soon; _oneEach=each; [self keepPace]; }
    if (_base.player.rate>0) { _calls++; _stocked+=ahead; if (const double wait=link.targetTimestamp-link.timestamp; wait>0) { _call=MIN(wait,_clock>0 ? 1/_clock : 1/60.); _clock=1/wait; _went+=wait; if (_inParts && !self.onePerCall) _often+=wait; } }
    const double lead=_base.player.rate>0 ? _lead+outside+(ahead ? _workDelay : soon ? self.frameLength*.75 : 0) : 0;
    double due=link.targetTimestamp+lead;
    CMTime time=[_output itemTimeForHostTime:due];
    if (!CMTIME_IS_NUMERIC(time)) time=_item.currentTime;
    double now=CMTimeGetSeconds(time);
    // Shaders take as long to compile as they need, and until then an ordinary film has nothing drawn over it. That isn't being stuck.
    const double screen=CMTimeGetSeconds([_output itemTimeForHostTime:link.targetTimestamp]);
    // Someone went back a little. A film that is paused is back by one step of the clock, and nothing of what is ready is wrong for that.
    if (ahead && screen<_screenTime-.05-_screenStep) [self flow];
    if (isfinite(screen)) { _screenTime=screen; _screenStep=MAX(0,link.targetTimestamp-link.timestamp)*_base.player.rate; }
    if (_standard && !_graph) _stale=0;
    else if (isfinite(now) && isfinite(_lastTime)) _stale+=MIN(.1,fabs(now-_lastTime));
    _lastTime=now;
    if (@available(iOS 18.0,macOS 15.0,*)) {
        if (_dolby && _waiting && _dolbyLayer.readyForDisplay) [self showDolby];
    }
    const double oldest=_started.empty() ? 0 : _started.front();
    if (_dolby && ((oldest && CACurrentMediaTime()-oldest>.35) ||
        (_waiting && CACurrentMediaTime()-_lastPicture>.35) ||
        _dolbyLayer.status==AVQueuedSampleBufferRenderingStatusFailed)) [self fallbackToHDR];
    if (_nativeDetail && _stale>MAX(.08,2./MAX(1.,_fps))) _surface.hidden=YES;
    if (_stale>2) {
        // While another set is compiled its status is still there, and that would pass for a reason. No pictures came, so it is tried again.
        if (_preparing) _status=nil;
        [self fail]; return;
    }
    if (NSProcessInfo.processInfo.thermalState==NSProcessInfoThermalStateCritical && !_leaves && (_graph || _dolby)) {
        _status=@"Device too warm";
        if (_dolby) [self fallbackToHDR]; else { [self fail]; return; }
    }
    // One can be drawn while the next waits its turn. More would only add delay.
    if ((!ahead && _started.size()>=2) || _surface.drawableSize.width<1 || _surface.drawableSize.height<1) return;
    [self takeFrame:time];
    // The clock comes only once for each picture, so without a second one there would never be more of them in hand.
    if (self.tight && ahead && _base.player.rate>0) [self takeFrame:time];
    if (_inParts && !ahead) [self keepUp:now];
    if (ahead) {
        [self workAhead];
        if (_started.size()>=2) return;
        // Showing what is there takes much less time than making it. It is handed over a little before that and waits for its moment,
        // in case the app itself is busy then.
        const double rate=_base.player.rate, early=rate>0 ? self.frameLength*.75 : 0;
        due=link.targetTimestamp+(rate>0 ? _lead+early : 0);
        time=[_output itemTimeForHostTime:due];
        if (!CMTIME_IS_NUMERIC(time)) time=_item.currentTime;
        now=CMTimeGetSeconds(time);
        [self showDue:now screen:now-early*rate];
        if (_inParts) [self keepUp:now];
    }
    [self followRoom];
    if (_toneSince>0) {
        _dirty=YES;
        if (CACurrentMediaTime()-_toneSince>=Fade) _toneSince=0;
    }
    if (!_frame || !_dirty) return;
    if (_raw && ![self takeRawFrame:time]) return;
    // Without its shaders an ordinary film looks as Apple shows it. Wait for them.
    if (_standard && !_graph) return;
    NSMutableArray *held=[NSMutableArray array];
    const OSType format=CVPixelBufferGetPixelFormatType(_frame);
    id<MTLTexture> frame=nil, chroma=nil;
    if (_standard) {
        const BOOL ten=format==kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
        frame=[self textureOf:_frame format:ten ? MTLPixelFormatR16Unorm : MTLPixelFormatR8Unorm plane:0 keep:held];
        chroma=[self textureOf:_frame format:ten ? MTLPixelFormatRG16Unorm : MTLPixelFormatRG8Unorm plane:1 keep:held];
        if (!frame || !chroma) { [self fail]; return; }
        [self useColoursOf:_frame];
    } else if (format!=kCVPixelFormatType_64RGBAHalf || !(frame=[self textureOf:_frame format:MTLPixelFormatRGBA16Float plane:0 keep:held])) { [self fail]; return; }
    id<MTLTexture> linear=frame;
    // Under a Dolby Vision picture nothing of the surface shows. Only until that one is ready.
    const BOOL seen=!_dolby || (!_raw && _dolbyLayer.hidden);
    id<CAMetalDrawable> drawable=seen ? [_surface nextDrawable] : nil;
    if (seen && !drawable) return;
    const CGSize full=_surface.drawableSize;
    const NSUInteger width=seen ? drawable.texture.width : (NSUInteger)full.width, height=seen ? drawable.texture.height : (NSUInteger)full.height;
    if (_dolby) {
        _target=[self texture:_target width:width height:height usage:MTLTextureUsageShaderRead|MTLTextureUsageRenderTarget];
        if (!_target) { [self fallbackToHDR]; return; }
    }
    id<MTLTexture> target=_dolby ? _target : drawable.texture;
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=target;
    pass.colorAttachments[0].loadAction=MTLLoadActionClear;
    NSUInteger mode=_modeGeneration;
    pass.colorAttachments[0].clearColor=MTLClearColorMake(0,0,0,_nativeDetail ? 0 : 1);
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    SMPVWork *work=nil;
    if (ahead && _work.done && _work->fill.serves([self fillOf:_number larger:_larger alone:_alone])) work=_work;

    // What only goes over Apple's own picture has to be where that is, to a part of a dot.
    const BOOL detail=_nativeDetail || _raw;
    const CGRect whole=detail ? [SMPVEnhancedHDR placeOf:_item.presentationSize in:CGSizeMake(width,height) gravity:_base.videoGravity] :
        [SMPVEnhancedHDR dotsOf:_item.presentationSize in:CGSizeMake(width,height) gravity:_base.videoGravity], rect=partOf(whole,_cut,_frame);
    SMPVMetalGraph *graph=_comparing && !_standard ? nil : _graph;
    BOOL kept=NO;       // the shaders' work is there already
    if (work.failed || work.texture.width!=(NSUInteger)MAX(1,llround(rect.size.width)) || work.texture.height!=(NSUInteger)MAX(1,llround(rect.size.height))) work=nil;
    id<MTLCommandBuffer> command=[work ? _shows : _queue commandBuffer];
    if (work) {
        kept=YES; frame=work.texture;
        [held addObject:work];
        _filtered=nil; _filled={};
    } else if (graph) {
        // MetalFX does the sizing itself, so the shaders stop at the size of the film.
        id fx=[_chain containsObject:@"MetalFX"] && _standard && !_comparing ? [self scalerFrom:CVPixelBufferGetWidth(_frame) by:CVPixelBufferGetHeight(_frame) to:rect.size] : nil;
        graph.larger=_larger;
        graph.waitsForLarger=self.waitsForEngine;
        _filtered=[self texture:_filtered width:fx ? CVPixelBufferGetWidth(_frame) : MAX(1,llround(rect.size.width)) height:fx ? CVPixelBufferGetHeight(_frame) : MAX(1,llround(rect.size.height))
                          usage:MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite|MTLTextureUsageRenderTarget];
        graph.bypass=_comparing; graph.follows=!fx && self.follows; graph.sharper=_sharper; graph.drawn=_drawn;
        const Filled fill={_number,(__bridge const void *)graph,(__bridge const void *)_larger,(__bridge const void *)_filtered,(__bridge const void *)fx,(bool)_comparing,(bool)graph.waitsForLarger,(bool)graph.follows};
        kept=_standard && !graph.moves && _filtered && fill==_filled;
        if (_standard && !kept && !_comparing) [self right:_frame light:&frame colour:&chroma on:command];
        const BOOL encoded=kept || (_filtered && (_standard ? [graph encodeVideo:frame chroma:chroma as:SMPVVideoOf(_frame) to:_filtered command:command] :
            [graph encodeHDR:frame to:_filtered command:command]));
        _filled=encoded && _standard ? fill : Filled{};
        if (!encoded) {
            if (_preparing) return;
            // A smaller set may still fit in memory.
            if (_size>0 && _sizes.count) { [self moveTo:_size-1 remember:YES]; return; }
            _status=@"Shader stack exceeds Metal limits";
            [self fail]; return;
        }
        if (_standard || graph.executedPasses) frame=_filtered;
        if (_larger) [held addObject:_larger];
        if (fx) frame=(kept ? _scaled : [self scale:_filtered with:fx on:command]) ?: frame;
    }
    _lifting.pace=self.frameLength;
    const BOOL eightBits=format!=kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
    _lifting.eightBits=eightBits;
    [_lifting measure:frame on:command];
    id<MTLRenderCommandEncoder> encoder=[command renderCommandEncoderWithDescriptor:pass];
    if (!encoder) { [self fail]; return; }
    [encoder setViewport:(MTLViewport){rect.origin.x,rect.origin.y,rect.size.width,rect.size.height,0,1}];
    if (_lifting) [_lifting prepare:encoder original:_comparing]; else [encoder setRenderPipelineState:detail ? _mask : _pipeline];
    if (detail) [encoder setFragmentTexture:linear atIndex:1];
    [encoder setFragmentTexture:frame atIndex:0];
    uint32_t effect=_standard ? 5 : (_chain.count || _comparing) ? 3 : (uint32_t)_effect;
    if (detail && (_comparing || (_chain.count && (!graph || !graph.executedPasses)))) effect=4;
    if (_raw) effect+=8;
    [encoder setFragmentBytes:&effect length:sizeof(effect) atIndex:0];
    if (!detail) {
        const float step=_standard && _smooths && eightBits && !_comparing ? 2.1f/255 : 0;
        [self giveColours:encoder on:!_comparing];
        if (!_lifting) [encoder setFragmentBytes:&step length:sizeof(step) atIndex:2];
    }
    [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [encoder endEncoding];
    if (_asked) {
        void (^asked)(CGImageRef)=_asked;
        _asked=nil;
        // With its bars, as the film has them.
        const size_t w=(size_t)MAX(1,llround(whole.size.width)), h=(size_t)MAX(1,llround(whole.size.height));
        id<MTLBuffer> dots=_standard ? [self copyOf:frame at:whole.size part:CGRectOffset(rect,-whole.origin.x,-whole.origin.y) command:command] : nil;
        // A picture that is saved is an ordinary one, also of a film that shows in HDR.
        id space=_space ? (__bridge id)_space : CFBridgingRelease(CGColorSpaceCreateWithName(kCGColorSpaceITUR_709));
        [command addCompletedHandler:^(id<MTLCommandBuffer> buffer) {
            CGImageRef picture=dots && buffer.status==MTLCommandBufferStatusCompleted ? PictureFrom(dots,w,h,(__bridge CGColorSpaceRef)space) : NULL;
            dispatch_async(dispatch_get_main_queue(),^{ asked(picture); CGImageRelease(picture); });
        }];
    }
    id dolby=_dolby, dolbyFrame=nil;
    if (@available(iOS 18.0,macOS 15.0,*)) {
        if (dolby) dolbyFrame=_raw ? [(SMPVDolbyOutput *)dolby encodeOriginal:_rawFrame linear:linear filtered:target rect:rect command:command] :
            [(SMPVDolbyOutput *)dolby encode:target rect:CGRectIntersection(rect,CGRectMake(0,0,width,height)) command:command];
        if (dolby && !dolbyFrame) { [self fallbackToHDR]; dolby=nil; }
        // The HDR picture shows until the first Dolby Vision frame does.
        if (drawable && target!=drawable.texture) {
            pass.colorAttachments[0].texture=drawable.texture;
            id<MTLRenderCommandEncoder> copy=[command renderCommandEncoderWithDescriptor:pass];
            uint32_t plain=3;
            const float none=0;
            [copy setFragmentBytes:&none length:sizeof(none) atIndex:2];
            [copy setRenderPipelineState:_pipeline];
            [copy setFragmentTexture:target atIndex:0];
            [copy setFragmentBytes:&plain length:sizeof(plain) atIndex:0];
            [self giveColours:copy on:NO];
            [copy drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
            [copy endEncoding];
        }
    }
#ifdef SMPV_TEST_HDR
    id<MTLBuffer> pixels=[_surface.device newBufferWithLength:4096 options:MTLResourceStorageModeShared];
    id<MTLBlitCommandEncoder> blit=[command blitCommandEncoder];
    [blit copyFromTexture:target sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0,150,0)
               sourceSize:MTLSizeMake(400,1,1) toBuffer:pixels destinationOffset:0
   destinationBytesPerRow:4096 destinationBytesPerImage:4096];
    [blit endEncoding];
#endif
    if (drawable) {
        // Early frames wait for their moment, so that each is on screen for as long as it should be.
        const double rate=_base.player.rate, place=_place, moment=playback::momentOf(place,now,due,rate);
#if !TARGET_OS_SIMULATOR
        // The simulator doesn't say when a picture was shown.
        if (moment>0) {
            // On a screen that shows 60 pictures a second, this is one of those too late. One that shows each of the film's once has fewer moments.
            const double most=MAX(.025,link.targetTimestamp-link.timestamp+.008);
            __weak SMPVEnhancedHDR *weakSelf=self;
            [drawable addPresentedHandler:^(id<MTLDrawable> shown) {
                const double late=shown.presentedTime-moment;
                BOOL missed=late>most && late<5;
#if TARGET_OS_IPHONE
                // Another one covered it before it was seen. On a Mac this can also be a window that nobody sees.
                missed=missed || shown.presentedTime==0;
#endif
                const double time=shown.presentedTime;
                dispatch_async(dispatch_get_main_queue(),^{
                    SMPVEnhancedHDR *me=weakSelf;
                    if (missed && me) me->_tardy++;
                    [me shown:time place:place rate:rate];
                });
            }];
        }
#endif
        if (moment>CACurrentMediaTime()) [command presentDrawable:drawable atTime:moment];
        else [command presentDrawable:drawable];
    }
    _started.push_back(CACurrentMediaTime());
    _dirty=mode!=_modeGeneration;
    [command addCompletedHandler:^(id<MTLCommandBuffer> buffer){
        [held removeAllObjects];
        BOOL success=NO;
        if (@available(iOS 18.0,macOS 15.0,*)) {
            if (dolby && buffer.status==MTLCommandBufferStatusCompleted)
                success=[(SMPVDolbyOutput *)dolby generate:dolbyFrame atTime:now];
        }
        dispatch_async(dispatch_get_main_queue(),^{
            if (!self->_output) return;
            const double began=self->_started.front(), took=CACurrentMediaTime()-began;
            self->_started.pop_front();
            self->_lastPicture=CACurrentMediaTime();
            if (mode!=self->_modeGeneration) { self->_dirty=YES; return; }
            if (buffer.status==MTLCommandBufferStatusError) {
                if (dolby) {
                    if (self->_dolby==dolby) [self fallbackToHDR];
                    return;
                }
                [self fail]; return;
            }
            double spent=MAX(0.,(buffer.GPUEndTime-buffer.GPUStartTime)*1000.);
#ifdef SMPV_TEST_HDR
            if (getenv("SMPV_SIMULATE_SLOW") && self->_chain.count) spent=[[self->_chain componentsJoinedByString:@" "] containsString:@(getenv("SMPV_SIMULATE_SLOW"))] ? 80 : 10;
#endif
            // How long the shaders take is only seen when they had something to do.
            if (!kept) {
                self->_gpuMilliseconds=spent;
                self->_spent+=spent; self->_timed++;
            }
            if (!kept || work) self->_lead+=(MIN(.1,took)-self->_lead)*.1;
            if (@available(iOS 18.0,macOS 15.0,*)) {
                if (dolby && dolby==self->_dolby) {
                    double limit=1./((self->_fps>0 ? self->_fps : 30)*MAX(1.,self->_base.player.rate));
                    self->_late=spent/1000>limit ? self->_late+1 : 0;
                    // Lighter shaders before less than Dolby Vision.
                    if (self->_late>=8 && self->_graph && self->_size>0 && !self->_keepsSize) { self->_late=0; [self moveTo:self->_size-1 remember:YES]; }
                    if (!success || self->_late>=8 || ![(SMPVDolbyOutput *)dolby present:dolbyFrame]) {
                        [self fallbackToHDR];
                    } else if (self->_dolbyLayer.readyForDisplay) [self showDolby];
                    else if (++self->_waiting>=8) [self fallbackToHDR];
                }
            }
            if (graph && graph==self->_graph && !self->_preparing) {
                self->_status=graph.executedPasses || self->_standard || self->_comparing ? nil : @"Inactive at this resolution";
                [self weigh];
                if (!self->_output) return;
            }
            self->_stale=0;
            const BOOL hidden=self->_raw!=nil || mode!=self->_modeGeneration || (self->_dolby && !self->_dolbyLayer.hidden);
            if (self->_standard && !hidden && self->_surface.hidden) [self appear]; else self->_surface.hidden=hidden;
#ifdef SMPV_TEST_HDR
            self->_pixels=pixels;
#endif
            self->_displaying=YES;
        });
    }];
    [command commit];
}
- (void)showDolby {
    _dolbyLayer.hidden=NO;
    _surface.hidden=YES;
    _waiting=0;
}
@end
