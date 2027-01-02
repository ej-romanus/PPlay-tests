#import "PPSecondLayer.h"
#import "PPSecondDecoder.h"
#import "PPFrameTextures.h"
#import "PPSmaller.h"
#import "PPQuieter.h"
#import "PPLarger.h"
#import "SMPVFrameStage.h"
#import "SMPVEnhancedHDR.h"
#import "../SMPVRemux.h"
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#include <deque>

// The sums are in DolbyLayers.h. These only read and write the dots.
NSString *PPSecondKernels(void) {
    return [NSString stringWithFormat:@"#include <metal_stdlib>\nusing namespace metal;\n%s%s",dolby::sums,R"metal(
struct Bright { texture2d<ushort,access::read> plane; };
struct Tint { texture2d<ushort,access::read> plane; };
inline int one(Bright p,int x,int y) { return int(p.plane.read(uint2(x,y)).r>>6); }
inline dolby::Two two(Tint p,int x,int y) {
    const ushort4 c=p.plane.read(uint2(x,y));
    dolby::Two both; both.u=int(c.r>>6); both.v=int(c.g>>6);
    return both;
}
kernel void lights(texture2d<ushort,access::read> first [[texture(0)]], texture2d<ushort,access::read> second [[texture(1)]],
                   texture2d<ushort,access::write> out [[texture(2)]], constant dolby::Tables &table [[buffer(0)]],
                   uint2 at [[thread_position_in_grid]]) {
    const uint2 size=uint2(out.get_width(),out.get_height());
    if (at.x>=size.x || at.y>=size.y) return;
    const Bright a={first}, b={second};
    out.write(ushort4(ushort(dolby::lightAt(&table,a,b,int(at.x),int(at.y),int(size.x),int(size.y))<<6)),at);
}
kernel void colours(texture2d<ushort,access::read> light [[texture(0)]], texture2d<ushort,access::read> first [[texture(1)]],
                    texture2d<ushort,access::read> second [[texture(2)]], texture2d<ushort,access::write> out [[texture(3)]],
                    constant dolby::Tables &table [[buffer(0)]], uint2 at [[thread_position_in_grid]]) {
    const uint2 size=uint2(out.get_width(),out.get_height());
    if (at.x>=size.x || at.y>=size.y) return;
    const Bright a={light};
    const Tint b={first}, c={second};
    const dolby::Two both=dolby::colourAt(&table,a,b,c,int(at.x),int(at.y),int(size.x),int(size.y));
    out.write(ushort4(ushort(both.u<<6),ushort(both.v<<6),0,0),at);
}
)metal"];
}

// One picture of the first layer, waiting for its other part.
struct Waiting { std::shared_ptr<__CVBuffer> buffer; CMTime time; };

@implementation PPSecondLayer {
    SMPVRemux *_remux;
    AVPlayerLayer *_base;
    AVPlayerItem *_item;
    AVPlayerItemVideoOutput *_output;
    AVSampleBufferDisplayLayer *_layer;
    PPSecondDecoder *_decoder;
    CADisplayLink *_link;
    NSTimer *_look;
    id<MTLDevice> _device;
    id<MTLCommandQueue> _queue;
    id<MTLComputePipelineState> _lights, _colours;
    PPFrameTextures *_textures;
    PPSmaller *_smaller;            // while this makes them as large as the screen
    PPQuieter *_quieter;            // takes the noise off before that, for who wants it
    PPLarger *_larger;              // or this, of what the network made of them
    SMPVFrameStage *_network;
    BOOL _asked, _learned;          // the network was asked for, and it makes the pictures that are being drawn
    CVPixelBufferPoolRef _pool;
    size_t _width, _height;
    double _fps, _fastest;
    std::deque<Waiting> _waiting, _made;    // to be drawn, and to be shown as soon as the layer takes more
    playback::Ahead _ahead;
    NSUInteger _saidFor;            // the turn that Apple's last answer was for
    NSUInteger _turn;               // changes when what is on its way doesn't count any more
    int _drawing, _looks;
    double _now, _seen, _step;      // where the film was, when that was, and how far ahead the clock looked for that
    NSInteger _shown, _missed; double _delay;       // what Apple says of the pictures it was given: how many were shown and weren't, and how much later in all
    double _least, _most; NSUInteger _dropped, _asks;   // of about two seconds, how much later each came at best and at worst, in seconds, and all it dropped
    double _leads; int _calls;      // how far ahead the newest picture was, for how many calls of the clock
    double _given, _calm;           // the last picture it gave, and when it may show again
    double _refused;                // when the layer took no more pictures
    double _away;                   // when it had stopped because the app was away
    int _refusals;                  // how often that was while they had full colour
    BOOL _grows;                    // the last one was made larger, or stayed as large as it was
    playback::Beat _beat;            // of the film
    playback::Breather _breather, _paler, _unsized, _unlearned;     // while all of this was too much, the full colour, the size beside a second layer, and the network
    PPSmaller *_spare;              // makes the pictures smaller again once there is time for it
    int _bare;                      // pictures in a row without the data of Dolby Vision
    double _firstGiven, _readyAt;   // and when the layer could have shown for the first time
    double _spent; int _timed;
    size_t _filmBytes, _madeBytes;  // of a picture of the film, and of one that is ready
    int _parts, _whole;             // of the film, 48 pictures each, and how many of them had all there is
    NSMutableArray<NSString *> *_losses; NSUInteger _told; double _came, _gap;      // what was said of those pictures, when the clock came last, and how long it hadn't
    NSUInteger _lost; int _behind;  // pictures that weren't on time when that was last looked at, and how often there were many
    playback::Rest _rest;
    BOOL _odd, _stopped;
    double _madeFor;
}
- (instancetype)initAbove:(AVPlayerLayer *)layer fps:(double)fps { return [self initWithRemux:nil above:layer fps:fps]; }
- (instancetype)initWithRemux:(SMPVRemux *)remux above:(AVPlayerLayer *)layer fps:(double)fps {
    if (!(self=[super init])) return nil;
    _device=MTLCreateSystemDefaultDevice();
    _queue=[_device newCommandQueue];
    _textures=[[PPFrameTextures alloc] initWithDevice:_device];
    if (!_queue || !_textures || !layer.superlayer || !layer.player.currentItem) return nil;
    _remux=remux; _base=layer; _item=layer.player.currentItem;
    _fps=fps>0 ? fps : 24; _sharper=1; _given=_firstGiven=NAN; _most=-1; _saidFor=NSNotFound;
    _layer=[AVSampleBufferDisplayLayer layer];
    _layer.hidden=YES;
    [self resize];
    return self;
}
- (void)dealloc { if (_pool) CFRelease(_pool); }
- (CALayer *)layer { return _layer; }
- (BOOL)sizes { return _smaller || _larger; }
- (double)engineMilliseconds { return _learned ? _network.milliseconds : 0; }
- (BOOL)adds { return _decoder!=nil; }
- (NSArray<NSString *> *)losses { return [_losses copy] ?: @[]; }
- (BOOL)lacksData { return _isDolby && _bare>24; }
- (double)madeFor { return _madeFor; }
- (NSString *)appleSays { return _most>=0 ? [NSString stringWithFormat:@"Apple's dropped %lu, %.1f to %.1f ms after their time",(unsigned long)_dropped,_least*1000,_most*1000] : nil; }
- (double)lead { return _calls ? _leads/_calls : 0; }
- (NSUInteger)given { return isfinite(_given) ? (NSUInteger)MAX(0.,round((_given-_now)*_fps)) : 0; }
- (NSUInteger)waiting { return _waiting.size()+(NSUInteger)MAX(0,_drawing)+_made.size()+self.given; }
- (NSUInteger)waitingBytes { return (_waiting.size()+(NSUInteger)MAX(0,_drawing))*_filmBytes+(_made.size()+self.given)*_madeBytes; }
- (double)atBest { return _parts ? (double)_whole/_parts : 1; }
- (BOOL)hasFullColour { return _learned || _smaller.full; }
- (BOOL)displaying { return !_stopped && _link && !_layer.hidden; }

- (void)start {
    if (_link || _look || _stopped) return;
    __weak PPSecondLayer *weakSelf=self;
    const BOOL quiets=_quiets;
    _asked=_scale>0 && _enlarges.width>0 && !_remux;
    const BOOL sizes=_scale>0, learns=_asked, adds=_remux!=nil;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{
        PPSecondLayer *me=weakSelf;
        if (!me) return;
        NSError *error=nil;
        PPSmaller *smaller=sizes ? [[PPSmaller alloc] initWithDevice:me->_device] : nil;
        PPQuieter *quieter=sizes && quiets ? [[PPQuieter alloc] initWithDevice:me->_device] : nil;
        // Without it, or when it is too slow, the pictures still get larger in the plain way.
        if (learns) [me loadNetwork];
        id<MTLLibrary> library=adds ? [me->_device newLibraryWithSource:PPSecondKernels() options:nil error:&error] : nil;
        auto made=[&](NSString *name) -> id<MTLComputePipelineState> {
            id<MTLFunction> function=[library newFunctionWithName:name];
            return function ? [me->_device newComputePipelineStateWithFunction:function error:nil] : nil;
        };
        id<MTLComputePipelineState> lights=made(@"lights"), colours=made(@"colours");
#ifdef DEBUG
        if (adds && (!lights || !colours)) NSLog(@"Second layer: %@",error);
#endif
        dispatch_async(dispatch_get_main_queue(),^{
            if (me->_stopped) return;
            if ((adds ? !lights || !colours : !smaller) || (sizes && quiets && !quieter)) return [me end:PPSecondEndBroken];
            me->_lights=lights; me->_colours=colours; me->_smaller=smaller; me->_quieter=quieter; smaller.sharper=me->_sharper; smaller.drawn=me->_drawn;
            [me resize];
            [me lookAgain];
            // The film may have got more room in the meantime.
            if (!learns) me.enlarges=me->_enlarges;
        });
    });
}
// It takes a moment, so not on the main thread. Pictures go through it once it is there.
- (void)loadNetwork {
    __weak PPSecondLayer *weakSelf=self;
    const CGSize film=_enlarges;
    PPLarger *larger=[[PPLarger alloc] initWithDevice:_device];
    NSString *why=nil;
    SMPVFrameStage *network=larger ? [[SMPVFrameStage alloc] initWithName:PPLargerNetwork width:(int)film.width height:(int)film.height bits:10 device:_device limit:950/_fps reason:&why] : nil;
    if (network) dispatch_async(dispatch_get_main_queue(),^{
        PPSecondLayer *me=weakSelf;
        if (!me || me->_stopped || me->_network) return [network stop];
        me->_larger=larger; me->_network=network; larger.sharper=me->_sharper; larger.drawn=me->_drawn;
    });
}
- (void)setDrawn:(BOOL)drawn { _drawn=_smaller.drawn=_larger.drawn=drawn; }
- (void)setEnlarges:(CGSize)film {
    _enlarges=film;
    if (film.width<=0 || _asked || !_link || _remux) return;
    _asked=YES;
    __weak PPSecondLayer *weakSelf=self;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{ [weakSelf loadNetwork]; });
}
// Most films say in their first seconds whether the second layer has a picture. In the others it is empty.
- (void)lookAgain {
    [_look invalidate]; _look=nil;
    if (_stopped) return;
    // Without a second layer there is still the sizing. When there is one after all, it joins in.
    if (const auto store=_remux ? _remux.secondLayer : nullptr) {
        _decoder=[[PPSecondDecoder alloc] initWithRemux:_remux store:store];
        if (!_link) [self begin];
        return;
    }
    if (_smaller && !_link) [self begin];
    if (_stopped || !_remux || ++_looks>120) return;
    __weak PPSecondLayer *weakSelf=self;
    _look=[NSTimer scheduledTimerWithTimeInterval:_looks<10 ? .25 : 2 repeats:NO block:^(NSTimer *) { [weakSelf lookAgain]; }];
}
- (void)begin {
    CMTimebaseRef source=_item.timebase, base=NULL;
    if (!source || CMTimebaseCreateWithSourceTimebase(NULL,source,&base)) return [self end:PPSecondEndBroken];
    // The same clock as the sound, so a picture shows at its moment however long it took to make.
    const CMTime now=CMTimebaseGetTime(source);
    CMTimebaseSetRateAndAnchorTime(base,1,now,now);
    _layer.controlTimebase=base;
    CFRelease(base);
    _output=[[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:@{
        (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(_eightBits ? kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
        (__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES}];
    [_item addOutput:_output];
    [_base.superlayer insertSublayer:_layer above:_base];
    [self resize];
#if TARGET_OS_IPHONE
    { UIScreen *screen=self.screen; _link=screen ? [screen displayLinkWithTarget:self selector:@selector(draw:)] : [CADisplayLink displayLinkWithTarget:self selector:@selector(draw:)]; }
#else
    _link=[self.view displayLinkWithTarget:self selector:@selector(draw:)];
    if (!_link) return [self end:PPSecondEndBroken];
#endif
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    [self followScreen:_fastest];
}
- (void)followScreen:(double)fastest {
    _fastest=fastest; _rest={};
    [self keepPace];
}
- (BOOL)rests { return _rest.on; }
- (double)speed { return MAX(1.,(double)_base.player.rate); }
- (void)keepPace {
#if TARGET_OS_IPHONE
    const bool parts=UIDevice.currentDevice.userInterfaceIdiom==UIUserInterfaceIdiomPad;
#else
    const bool parts=false;
#endif
    // The layer shows each picture at its own moment, so the clock only has to come as often as there are pictures.
    const playback::Range pace=playback::screenRange(_fps*self.speed,_fastest,parts);
    const BOOL rests=_rest.on || _breather.on;
    if (!_link || (pace.best<23 && !rests)) return;
    const CAFrameRateRange range=rests ? CAFrameRateRangeMake(8,15,10) : CAFrameRateRangeMake((float)pace.least,(float)pace.most,(float)pace.best);
    if (!CAFrameRateRangeIsEqualToRange(_link.preferredFrameRateRange,range)) _link.preferredFrameRateRange=range;
}
// Pictures have an even number of dots each way. In the middle of an odd number, such as the 1179 rows of an iPhone, they would lie half a dot aside,
// and each dot of the screen would be a mix of two.
+ (CGPoint)middleOf:(CGSize)size near:(CGPoint)middle scale:(CGFloat)scale {
    auto whole=[&](CGFloat at,CGFloat length) { const CGFloat begin=(at-length/2)*scale; return at+(round(begin)-begin)/scale; };
    return CGPointMake(whole(middle.x,size.width),whole(middle.y,size.height));
}
- (void)resize {
    if (_stopped) return;
    CGSize size=_base.bounds.size;
    CGPoint middle=_base.position;
    // Exactly as large as its pictures, or Apple would size them once more.
    if (self.sizes) {
        const CGSize dots=[self dotsOf:_item.presentationSize].size;
        if (dots.width>0 && dots.height>0) { size=CGSizeMake(dots.width/_scale,dots.height/_scale); middle=[PPSecondLayer middleOf:size near:middle scale:_scale]; }
    }
    _layer.bounds=CGRectMake(0,0,size.width,size.height);
    _layer.position=middle;
    _layer.affineTransform=_base.affineTransform;
    // Sized pictures have this very shape. Whole ones that are still on their way look as Apple's do.
    _layer.videoGravity=_base.videoGravity;
}
- (void)setScale:(CGFloat)scale {
    if (_scale==scale) return;
    _scale=scale;
    [self resize];
}
// How many dots the pictures of a film have here, and in `origin` how many of the film's go into one of them, across and down. Those are as many, unless
// someone chose another shape for the picture.
- (CGRect)dotsOf:(CGSize)film {
    const CGSize view=_base.bounds.size, all=CGSizeMake(round(view.width*_scale),round(view.height*_scale));
    if (film.width<=0 || film.height<=0 || all.width<16 || all.height<16) return CGRectZero;
    const CGRect place=[SMPVEnhancedHDR placeOf:film in:all gravity:_base.videoGravity];
    const CGSize dots=[PPSmaller dotsFor:place.size in:all];
    return CGRectMake(film.width/place.size.width,film.height/place.size.height,dots.width,dots.height);
}
- (void)stop {
    if (_stopped) return;
    _stopped=YES;
    ++_turn;
    _onEnd=nil;
    [_look invalidate]; _look=nil;
    [_link invalidate]; _link=nil;
    if (_output) [_item removeOutput:_output];
    [_decoder stop];
    [_network stop];
    [_layer removeFromSuperlayer];
    _waiting.clear(); _made.clear();
    _output=nil; _decoder=nil; _item=nil; _base=nil; _remux=nil; _spare=nil;
}
- (void)end:(PPSecondEnd)why {
    void (^said)(PPSecondEnd)=_onEnd;
    [self stop];
    if (said) said(why);
}

// Apple's picture shows again at once. Ours comes back when it has kept up for a moment.
- (void)hide {
    ++_turn;
    _drawing=0;
    _waiting.clear(); _made.clear(); _ahead={};
    [self show:NO];
    [_layer.sampleBufferRenderer flushWithRemovalOfDisplayedImage:YES completionHandler:nil];
    _given=_firstGiven=NAN; _readyAt=0;
}
- (void)show:(BOOL)on {
    if (_layer.hidden!=on) return;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    _layer.hidden=!on;
    [CATransaction commit];
}
// Only for the log. A gap counts for a while after it, because a picture is only missed once those that were made ahead are gone.
- (void)tellLosses:(double)host {
    const double gap=_came ? host-_came : 0;
    _came=host;
    _gap=MAX(gap,_gap-gap/2);
    const NSUInteger all=_skipped+_late;
    if (all==_told) return;
    if (!_losses) _losses=[NSMutableArray new];
    if (_losses.count<10) [_losses addObject:[NSString stringWithFormat:@"%.0f s (%lu%@%@)",_now,(unsigned long)(all-_told),_gap>.15 ? [NSString stringWithFormat:@", gap %.0f ms",_gap*1000] : @"",_layer.hidden ? @", Apple's showed" : @""]];
    _told=all;
}
- (void)draw:(CADisplayLink *)link {
    if (_stopped) return;
    if (_rest.changes(CACurrentMediaTime(),!_base.player.rate && !_drawing && _waiting.empty())) [self keepPace];
    const double host=link.targetTimestamp, rate=_base.player.rate, wait=host-link.timestamp;
    [self tellLosses:link.timestamp];
    if (wait>0) _pace=1/wait;
    CMTime time=[_output itemTimeForHostTime:host];
    if (!CMTIME_IS_NUMERIC(time)) time=_item.currentTime;
    const double now=CMTimeGetSeconds(time);
    if (!isfinite(now)) return;
    const double passed=host-_seen;
    if (_seen && playback::jumped(now,_now,passed,rate,_step)) {
        [self hide];
        [_decoder jump];
        _calm=0; _behind=0; _lost=_skipped+_late;
    }
    _now=now; _seen=host;
    // By the film's own clock, which also stands still while it loads.
    const CMTimebaseRef clock=_item.timebase;
    _step=clock ? MAX(0,wait)*MAX(0,CMTimebaseGetRate(clock)) : 0;
    if (rate>0 && !_layer.hidden && isfinite(_given)) { _leads+=(_given-now)*_fps; _calls++; }
    if (_decoder.failed) {
        // The size and the colour of the first layer's pictures are worth having by themselves.
        if (!_smaller && _spare) { _smaller=_spare; _spare=nil; _unsized.on=false; [self resize]; }
        if (!_smaller) return [self end:PPSecondEndBroken];
        [_decoder stop];
        _decoder=nil; _remux=nil;
    }
    [self tryAgain:host speed:rate];
    if (_breather.on) return;
    // While the app is away the layer stops, and takes nothing more until it is emptied. That has nothing to do with the pictures.
    AVSampleBufferVideoRenderer *renderer=_layer.sampleBufferRenderer;
    const BOOL failed=renderer.status==AVQueuedSampleBufferRenderingStatusFailed;
    BOOL stopped=renderer.requiresFlushToResumeDecoding;
#if TARGET_OS_IPHONE
    if (failed && renderer.error.code==AVErrorOperationInterrupted && [renderer.error.domain isEqual:AVFoundationErrorDomain]) stopped=YES;
#endif
    if (stopped) {
        if (host<_away+1) return;
        _away=host;
        [self hide];
        return;
    }
    if (failed) {
        if (_refused && host<_refused+1) return;
        // Twice within a minute it isn't by chance. A film can last for hours, though.
        if (_refused && host<_refused+60) return [self end:PPSecondEndBroken];
        // Perhaps it doesn't take that much colour. It gets a moment to start again with less.
        _refused=host;
        // That can also be the app coming back from the background, so it gets full colour again, once.
        if (_smaller.full) {
            _smaller.full=NO;
            if (++_refusals>1) _paler.on=false; else { _paler.stop(host,1); _paler.until=host+90; }
        }
        [self hide];
        return;
    }
    [_decoder follow:now];
    // Two at a time, to catch up after a moment in which the app was busy.
    for (int i=0;i<2 && [self take:now rate:rate];i++);
    [self make];
    [self hand];
    [self place:host];
}
// What was too much comes back when the film plays slower again, or after a while.
- (void)tryAgain:(double)host speed:(double)speed {
    if (_breather.ends(host,speed)) {
        [_decoder jump];
        _ahead={}; _calm=0; _behind=0; _lost=_skipped+_late; _spent=0; _timed=0;
        [self keepPace];
    }
    if (_paler.ends(host,speed)) { for (PPSmaller *each : {_smaller,_spare}) { each.full=_refusals<2; each.follows=YES; } _larger.follows=YES; }
    // The next pictures go that way again (make).
    _unlearned.ends(host,speed);
    if (_unsized.ends(host,speed) && _spare) {
        _smaller=_spare; _spare=nil;
        [self resize];
    }
}
// Too much for now. Apple's picture shows until then. The output stays where it is, because without it the film's clock would jump.
- (void)takeBreath {
    _breather.stop(_seen,self.speed);
    _rested++;
    [self hide];
    [self keepPace];
}
// The next picture of the first layer, before it is due.
- (BOOL)take:(double)now rate:(double)rate {
    if (_waiting.size()>=6 || _waiting.size()+_drawing+_made.size()>=(size_t)playback::Ahead::most(_fps)+2) return NO;
    auto at=[](double seconds) { return CMTimeMakeWithSeconds(seconds,90000); };
    const double wanted=_ahead.next(now,_fps,rate,[&](double seconds) { return (bool)[_output hasNewPixelBufferForItemTime:at(seconds)]; });
    if (!isfinite(wanted)) return NO;
    CMTime shown=kCMTimeInvalid;
    CVPixelBufferRef next=[_output copyPixelBufferForItemTime:at(wanted) itemTimeForDisplay:&shown];
    if (!next) return NO;
    std::shared_ptr<__CVBuffer> held(next,[](CVPixelBufferRef b) { CVPixelBufferRelease(b); });
    if (!CMTIME_IS_NUMERIC(shown)) shown=at(wanted);
    const double seconds=CMTimeGetSeconds(shown), before=_ahead.taken;
    if (isfinite(before)) {
        if (seconds<=before) return NO;
        if (rate>0 && seconds-before<1) _skipped+=(NSUInteger)MAX(0.,round((seconds-before)*_fps)-1);
    }
    if (!isfinite(before)) {
        // Three colours and white come first, and then the brightest and the darkest, as ten thousandths of a nit.
        NSData *screen=CFBridgingRelease(CVBufferCopyAttachment(next,kCVImageBufferMasteringDisplayColorVolumeKey,NULL));
        uint32_t most=0;
        if ([screen isKindOfClass:NSData.class] && screen.length>=20) [screen getBytes:&most range:NSMakeRange(16,4)];
        _madeFor=CFSwapInt32BigToHost(most)/1e4;
    }
    _ahead.taken=seconds;
    _filmBytes=CVPixelBufferGetDataSize(next);
    _waiting.push_back({held,shown});
    return YES;
}
- (void)make {
    while (!_waiting.empty() && _drawing<3) {
        const Waiting one=_waiting.front();
        // One way is slower than the other, so that none comes before the one ahead of it they change over with nothing on its way.
        if (const BOOL learned=_network && _enlarges.width>0 && !_unlearned.on; learned!=_learned) {
            if (_drawing) return;
            _learned=learned; _spent=0; _timed=0; _behind=0;
        }
        if (_learned) {
            if (_network.pending>=_network.room) return;
            _waiting.pop_front();
            const BOOL begun=[self enlarge:one];
            if (_stopped) return;
            if (!begun) { [self forgetNetwork]; _waiting.push_front(one); }
            continue;
        }
        if (!_decoder) {
            _waiting.pop_front();
            const BOOL drawn=[self draw:one with:PPSecondPicture()];
            if (_stopped) return;
            if (!drawn) return [self end:PPSecondEndBroken];
            if (!_waiting.empty() && _waiting.front().buffer==one.buffer) return;
            continue;
        }
        const double at=CMTimeGetSeconds(one.time);
        PPSecondPicture other;
        if (![_decoder picture:other at:at within:.4/_fps]) {
            // Too late for this one. Apple's picture takes over when too many are. While the film stands still there is time.
            if (at>=_now-.02 || (!_base.player.rate && _waiting.size()==1)) return;
            _waiting.pop_front();
            continue;
        }
        _waiting.pop_front();
        // Some pictures of a film have nothing to add. Their metadata still says how the first layer is bent.
        if (!other.adds() && !_smaller) {
            if (_drawing) { _waiting.push_front(one); return; }
            [self give:one.buffer.get() at:one.time];
            continue;
        }
        const BOOL drawn=[self draw:one with:other];
        if (_stopped) return;
        if (!drawn && _smaller) {
            // The second layer may still work without that.
            _smaller=nil;
            [self resize];
            continue;
        }
        if (!drawn) return [self end:PPSecondEndBroken];
        if (!_waiting.empty() && _waiting.front().buffer==one.buffer) return;       // it waits for the ones before
    }
}
// The network first, on the neural engine, and then the graphics chip makes it as large as the screen.
- (BOOL)enlarge:(const Waiting &)one {
    CVPixelBufferRef film=one.buffer.get();
    const size_t w=CVPixelBufferGetWidth(film), h=CVPixelBufferGetHeight(film);
    const CGSize said=_item.presentationSize;
    if (CVPixelBufferGetPixelFormatType(film)!=kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange || w!=(size_t)_network.width || h!=(size_t)_network.height ||
        fabs(said.width*h-said.height*w)>.004*said.width*h) return NO;
    if (_isDolby && ![self hasData:film]) return _bare<=24;
    const NSUInteger turn=_turn;
    const std::shared_ptr<__CVBuffer> whole=one.buffer;
    const CMTime time=one.time;
    __weak PPSecondLayer *weakSelf=self;
    _drawing++;
    [_network enlarge:film time:time done:^(SMPVLarger *larger) {
        PPSecondLayer *me=weakSelf;
        if (!me || me->_stopped || me->_turn!=turn) return;
        const CGRect dots=[me dotsOf:CGSizeMake(w,h)];
        id<MTLCommandBuffer> command=larger && dots.size.width>0 ? [me->_queue commandBuffer] : nil;
        NSMutableArray *held=[NSMutableArray array];
        CVReturn result=kCVReturnError;
        me->_larger.down=dots.origin.y;
        CVPixelBufferRef made=command ? [me->_larger encode:larger like:whole.get() to:dots.size step:dots.origin.x on:command keep:held result:&result] : NULL;
        if (!made) {
            // The screen still has all the room there is, so this one is left out.
            if (result!=kCVReturnWouldExceedAllocationThreshold) [me forgetNetwork];
            me->_drawing--; me->_skipped++;
            return;
        }
        [me finish:command with:std::shared_ptr<__CVBuffer>(made,[](CVPixelBufferRef b) { CVPixelBufferRelease(b); }) at:time turn:turn keep:held];
    }];
    return YES;
}
// It can't make this film's pictures, which go the plain way from now on.
- (void)forgetNetwork { _unlearned.on=true; _unlearned.at=1; _unlearned.until=INFINITY; }
// Dolby Vision without its data would have the wrong brightness, or even the wrong colours. A film can lack it for a picture or two: those are left
// out, and the one before stays for as long. When a second has gone by without any, it never comes.
- (BOOL)hasData:(CVPixelBufferRef)film {
    NSData *data=CFBridgingRelease(CVBufferCopyAttachment(film,CFSTR("DolbyVisionRPUData"),NULL));
    const BOOL has=[data isKindOfClass:NSData.class] && data.length;
    _bare=has ? 0 : _bare+1;
    return has;
}
// Shows a picture once the graphics chip has drawn it.
- (void)finish:(id<MTLCommandBuffer>)command with:(std::shared_ptr<__CVBuffer>)whole at:(CMTime)time turn:(NSUInteger)turn keep:(NSMutableArray *)held {
    __weak PPSecondLayer *weakSelf=self;
    [command addCompletedHandler:^(id<MTLCommandBuffer> done) {
        [held removeAllObjects];
        const double spent=(done.GPUEndTime-done.GPUStartTime)*1000;
        const BOOL worked=done.status==MTLCommandBufferStatusCompleted;
        dispatch_async(dispatch_get_main_queue(),^{
            PPSecondLayer *me=weakSelf;
            if (!me || me->_stopped || me->_turn!=turn) return;
            me->_drawing--;
            // On its way into the background an app may not draw any more.
            if (!worked) return [me hide];
            [me give:whole.get() at:time];
            [me weigh:spent];
        });
    }];
    [command commit];
}
- (id<MTLTexture>)plane:(size_t)plane of:(CVPixelBufferRef)buffer written:(BOOL)written keep:(NSMutableArray *)held {
    const BOOL eight=CVPixelBufferGetPixelFormatType(buffer)==kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange;
    const MTLPixelFormat format=eight ? (plane ? MTLPixelFormatRG8Uint : MTLPixelFormatR8Uint) : (plane ? MTLPixelFormatRG16Uint : MTLPixelFormatR16Uint);
    return [_textures textureOf:buffer plane:plane format:format
                          usage:written ? MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite : MTLTextureUsageShaderRead keep:held];
}
- (BOOL)draw:(const Waiting &)one with:(const PPSecondPicture &)other {
    CVPixelBufferRef first=one.buffer.get(), second=other.buffer.get();
    const size_t w=CVPixelBufferGetWidth(first), h=CVPixelBufferGetHeight(first);
    const OSType form=kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, pixel=CVPixelBufferGetPixelFormatType(first);
    const BOOL adds=other.adds(), eight=pixel==kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange;
    // Every such film is made this way. Anything else would need other sums.
    if ((pixel!=form && (adds || !eight)) || (w|h)&1 || w<64 || h<64) return NO;
    if (adds && (CVPixelBufferGetPixelFormatType(second)!=form || (w|h)&3 ||
        CVPixelBufferGetWidth(second)!=w/2 || CVPixelBufferGetHeight(second)!=h/2)) return NO;
    if (adds && (w!=_width || h!=_height)) {
        if (_pool) { CFRelease(_pool); _pool=NULL; }
        NSDictionary *all=@{(__bridge id)kCVPixelBufferWidthKey:@(w),(__bridge id)kCVPixelBufferHeightKey:@(h),
            (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(form),
            (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES};
        if (CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)all,&_pool)) return NO;
        _width=w; _height=h;
    }
    // Only for as long as what the player says of its shape is true.
    const CGSize said=_item.presentationSize;
    const CGRect dots=_smaller ? [self dotsOf:CGSizeMake(w,h)] : CGRectZero;
    const BOOL sizes=_smaller && dots.origin.x>0 && fabs(said.width*h-said.height*w)<=.004*said.width*h;
    if (sizes) _grows=dots.origin.x<=1;
    if (!adds && !sizes) return [self passOn:one];
    NSMutableArray *held=[NSMutableArray array];
    id<MTLTexture> light=[self plane:0 of:first written:NO keep:held], colour=[self plane:1 of:first written:NO keep:held];
    id<MTLCommandBuffer> command=[_queue commandBuffer];
    if (!light || !colour || !command) return NO;
    std::shared_ptr<__CVBuffer> whole=one.buffer;
    if (adds) {
        CVPixelBufferRef out=NULL;
        NSDictionary *limit=@{(__bridge id)kCVPixelBufferPoolAllocationThresholdKey:@12};
        const CVReturn made=CVPixelBufferPoolCreatePixelBufferWithAuxAttributes(NULL,_pool,(__bridge CFDictionaryRef)limit,&out);
        if (made==kCVReturnWouldExceedAllocationThreshold) return [self wait:one];
        if (made) return NO;
        whole=std::shared_ptr<__CVBuffer>(out,[](CVPixelBufferRef b) { CVPixelBufferRelease(b); });
        // The colours, and what the film says about each scene. That was rewritten for a picture that isn't bent any more.
        CVBufferRemoveAllAttachments(out);
        CVBufferPropagateAttachments(first,out);
        id<MTLTexture> moreLight=[self plane:0 of:second written:NO keep:held], moreColour=[self plane:1 of:second written:NO keep:held],
            outLight=[self plane:0 of:out written:YES keep:held], outColour=[self plane:1 of:out written:YES keep:held];
        id<MTLBuffer> table=[_device newBufferWithLength:sizeof(dolby::Tables) options:MTLResourceStorageModeShared];
        id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
        if (!moreLight || !moreColour || !outLight || !outColour || !table || !encoder) { [encoder endEncoding]; return NO; }
        dolby::fill(*other.recipe,_odd,*(dolby::Tables *)table.contents);
        _odd=!_odd;
        [encoder setBuffer:table offset:0 atIndex:0];
        [encoder setComputePipelineState:_lights];
        [encoder setTexture:light atIndex:0]; [encoder setTexture:moreLight atIndex:1]; [encoder setTexture:outLight atIndex:2];
        [encoder dispatchThreadgroups:MTLSizeMake((w+15)/16,(h+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
        [encoder setComputePipelineState:_colours];
        [encoder setTexture:light atIndex:0]; [encoder setTexture:colour atIndex:1]; [encoder setTexture:moreColour atIndex:2]; [encoder setTexture:outColour atIndex:3];
        [encoder dispatchThreadgroups:MTLSizeMake((w/2+15)/16,(h/2+7)/8,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
        [encoder endEncoding];
        light=outLight; colour=outColour;
    }
    const std::shared_ptr<__CVBuffer> large=whole;
    if (sizes) {
        if (_isDolby && ![self hasData:whole.get()]) return _bare<=24;
        if (_quieter) {
            id<MTLTexture> planes[2];
            for (size_t i=0;i<2;i++) planes[i]=[_textures textureOf:whole.get() plane:i format:i ? MTLPixelFormatRG16Unorm : MTLPixelFormatR16Unorm usage:MTLTextureUsageShaderRead keep:held];
            if (![_quieter quiet:planes[0] colour:planes[1] on:command]) return NO;
            light=_quieter.light; colour=_quieter.colour;
        }
        CVReturn result=kCVReturnSuccess;
        _smaller.down=dots.origin.y;
        CVPixelBufferRef small=[_smaller encode:light colour:colour like:whole.get() to:dots.size step:dots.origin.x on:command keep:held result:&result];
        if (result==kCVReturnWouldExceedAllocationThreshold) return [self wait:one];
        if (!small) return NO;
        whole=std::shared_ptr<__CVBuffer>(small,[](CVPixelBufferRef b) { CVPixelBufferRelease(b); });
    }
    const NSUInteger turn=_turn;
    const CMTime time=one.time;
    _drawing++;
    // What the graphics chip reads has to stay until it is done.
    for (CVPixelBufferRef read : {first,second,large.get()}) if (read) [held addObject:(__bridge id)read];
    [self finish:command with:whole at:time turn:turn keep:held];
    return YES;
}
// The screen still has all the room there is. It is drawn once that comes back, or left out when it is over by then.
- (BOOL)wait:(const Waiting &)one {
    if (CMTimeGetSeconds(one.time)>=_now) _waiting.push_front(one); else _skipped++;
    return YES;
}
// Nothing is done to it, so it goes on as it is, after those that are still being drawn.
- (BOOL)passOn:(const Waiting &)one {
    if (_drawing) _waiting.push_front(one); else [self give:one.buffer.get() at:one.time];
    return YES;
}
- (void)give:(CVPixelBufferRef)buffer at:(CMTime)time {
    if (_base.player.rate>0 && CMTimeGetSeconds(time)<_now) _late++;
    _made.push_back({std::shared_ptr<__CVBuffer>(CVPixelBufferRetain(buffer),[](CVPixelBufferRef b) { CVPixelBufferRelease(b); }),time});
    [self hand];
}
// In their order, and as many as the layer takes.
- (void)hand {
    while (!_made.empty() && _layer.sampleBufferRenderer.readyForMoreMediaData) {
        const Waiting one=_made.front();
        _made.pop_front();
        [self enqueue:one.buffer.get() at:one.time];
    }
}
- (void)enqueue:(CVPixelBufferRef)buffer at:(CMTime)time {
    // The times of a film in whole milliseconds are uneven, and where the screen shows one picture for each refresh some would be lost for that.
    time=CMTimeMakeWithSeconds(_beat.of(CMTimeGetSeconds(time),_fps>0 ? 1/_fps : 0),240000);
    AVSampleBufferVideoRenderer *renderer=_layer.sampleBufferRenderer;
    CMVideoFormatDescriptionRef format=NULL;
    CMSampleBufferRef sample=NULL;
    const CMSampleTimingInfo timing={kCMTimeInvalid,time,kCMTimeInvalid};
    if (!CMVideoFormatDescriptionCreateForImageBuffer(NULL,buffer,&format) &&
        !CMSampleBufferCreateReadyWithImageBuffer(NULL,buffer,format,&timing,&sample)) {
        [renderer enqueueSampleBuffer:sample];
        _given=CMTimeGetSeconds(time);
        _madeBytes=CVPixelBufferGetDataSize(buffer);
#ifdef DEBUG
        if (_onPicture) _onPicture(buffer,_given);
#endif
        if (!isfinite(_firstGiven)) _firstGiven=_given;
    }
    if (sample) CFRelease(sample);
    if (format) CFRelease(format);
}
// Is this light enough for the film?
- (void)weigh:(double)milliseconds {
    _spent+=milliseconds;
    if (++_timed<48) return;
    _gpuMilliseconds=_spent/_timed;
    _spent=0; _timed=0;
    _parts++;
    [self askApple];
    if (_learned ? _larger.follows : _smaller.full && _smaller.follows) _whole++;
    const NSUInteger lost=_skipped+_late;
    const BOOL behind=lost-_lost>4;
    _lost=lost;
    // One step at a time, and what is left is measured first.
    if (!behind) _behind=0; else if ([self fallBehind:NO]) return;
    // The network has all of a picture's time, because the graphics chip works beside it.
    if (_learned && _network.milliseconds>950/(_fps*self.speed)) return _unlearned.stop(_seen,self.speed);
    if (_gpuMilliseconds<=600/(_fps*self.speed)) return;
    // A steady film matters more than its finest colour.
    if ([self goPaler]) return;
    // The second layer matters more than the size.
    if (!_smaller || !_decoder) return [self takeBreath];
    _unsized.stop(_seen,self.speed);
    _spare=_smaller; _smaller=nil;
    [self resize];
}
// The only one who knows when each picture really came to the screen. Whether they stay equally long is seen by the least and the most over the film: on
// a screen of exactly 24 a film of 23.976 slides from 0 to 42 ms and then keeps one picture for two, and among 120 only from 0 to 8.
- (void)askApple {
    if (@available(iOS 17.4,macOS 14.4,*)) {
        const NSUInteger turn=_turn, asks=++_asks;
        __weak PPSecondLayer *weakSelf=self;
        [_layer.sampleBufferRenderer loadVideoPerformanceMetricsWithCompletionHandler:^(AVVideoPerformanceMetrics *all) {
            if (!all) return;
            const NSInteger missed=all.numberOfDroppedFrames, shown=all.totalNumberOfFrames-missed;
            const double delay=all.totalAccumulatedFrameDelay;
            dispatch_async(dispatch_get_main_queue(),^{
                PPSecondLayer *me=weakSelf;
                if (!me || me->_asks!=asks) return;
                // Only between two answers of which nothing was thrown away, while ours showed all the time.
                if (me->_saidFor==turn && me->_turn==turn && !me->_layer.hidden && shown>me->_shown+24 && missed>=me->_missed && delay>=me->_delay) {
                    const double each=(delay-me->_delay)/(shown-me->_shown);
                    me->_least=me->_most<0 ? each : MIN(me->_least,each); me->_most=MAX(me->_most,each);
                    me->_dropped+=missed-me->_missed;
                }
                me->_shown=shown; me->_missed=missed; me->_delay=delay; me->_saidFor=me->_layer.hidden ? NSNotFound : turn;
            });
        }];
    }
}
// Whether there was any colour to leave out.
- (BOOL)goPaler {
    // First without what follows light, and then with less colour altogether, which only a film that gets smaller can.
    if (_learned ? !_larger.follows : !_smaller.full || (_grows && !_smaller.follows)) return NO;
    if (_learned) _larger.follows=NO; else if (_smaller.follows) _smaller.follows=NO; else _smaller.full=NO;
    _paler.stop(_seen,self.speed);
    return YES;
}
// One busy moment can happen to any film. The second in a row, or one after which Apple's picture had to show, means that it is too much. Not where
// both chips have most of their time left: then the app itself was busy, as with a panel that opens, and less colour wouldn't help. Whether
// anything is left out now. When nothing but the size and the second layer is left, ours would come and go again and again (`hidden`), so it rests.
- (BOOL)fallBehind:(BOOL)hidden {
    const double each=1000/(_fps*self.speed);
    const bool idle=_gpuMilliseconds<.25*each && (!_learned || _network.milliseconds<.7*each);
    if (++_behind<(!idle ? 2 : hidden ? 3 : 6)) return NO;
    _behind=0;
    // Where the network has hardly any time left, it is what is late.
    if (_learned && _network.milliseconds>700/(_fps*self.speed)) { _unlearned.stop(_seen,self.speed); return YES; }
    if ([self goPaler]) return YES;
    if (_learned) { _unlearned.stop(_seen,self.speed); return YES; }
    if (!hidden) return NO;
    [self takeBreath];
    return YES;
}
- (void)place:(double)host {
    // The last picture has been up for longer than it should have, or was never on time.
    const double most=MAX(.12,3/_fps);
    if (!_layer.hidden && _base.player.rate>0 && isfinite(_given) && _now-_given>most) {
        [self hide];
        [self fallBehind:YES];
        _calm=host+1;
        return;
    }
    if (_layer.hidden && isfinite(_firstGiven) && _firstGiven<=_now && _now-_given<=most && host>=_calm) {
        BOOL ready=YES;
        if (@available(iOS 17.4,macOS 14.4,*)) ready=_layer.readyForDisplay;
        if (!ready) return;
        // The first pictures take the longest, so while the film plays ours only take over once a few are waiting. Until then Apple's are there. A
        // device that never gets so far ahead shows them all the same.
        if (!_readyAt) _readyAt=host;
        const double speed=_base.player.rate;
        if (speed<=0 || _given-_now>=2.5/_fps*speed || host>_readyAt+2) [self show:YES];
    }
}
@end
