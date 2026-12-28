#import "PPSecondLayer.h"
#import "PPSecondDecoder.h"
#import "PPFrameTextures.h"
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
    CVPixelBufferPoolRef _pool;
    size_t _width, _height;
    double _fps, _fastest;
    std::deque<Waiting> _waiting;
    NSUInteger _turn;               // changes when what is on its way doesn't count any more
    int _drawing, _looks;
    double _now, _seen;             // where the film was, and when that was
    double _lead, _given, _calm;    // how far ahead it asks, the last picture it gave, and when it may show again
    double _firstGiven;
    double _spent; int _timed;
    playback::Rest _rest;
    BOOL _odd, _stopped;
}
- (instancetype)initWithRemux:(SMPVRemux *)remux above:(AVPlayerLayer *)layer fps:(double)fps {
    if (!(self=[super init])) return nil;
    _device=MTLCreateSystemDefaultDevice();
    _queue=[_device newCommandQueue];
    _textures=[[PPFrameTextures alloc] initWithDevice:_device];
    if (!_queue || !_textures || !layer.superlayer || !layer.player.currentItem) return nil;
    _remux=remux; _base=layer; _item=layer.player.currentItem;
    _fps=fps>0 ? fps : 24; _lead=.1; _given=_firstGiven=NAN;
    _layer=[AVSampleBufferDisplayLayer layer];
    _layer.hidden=YES;
    [self resize];
    return self;
}
- (void)dealloc { if (_pool) CFRelease(_pool); }
- (CALayer *)layer { return _layer; }
- (BOOL)displaying { return !_stopped && _link && !_layer.hidden; }

- (void)start {
    if (_link || _look || _stopped) return;
    __weak PPSecondLayer *weakSelf=self;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{
        PPSecondLayer *me=weakSelf;
        if (!me) return;
        NSError *error=nil;
        id<MTLLibrary> library=[me->_device newLibraryWithSource:PPSecondKernels() options:nil error:&error];
        auto made=[&](NSString *name) -> id<MTLComputePipelineState> {
            id<MTLFunction> function=[library newFunctionWithName:name];
            return function ? [me->_device newComputePipelineStateWithFunction:function error:nil] : nil;
        };
        id<MTLComputePipelineState> lights=made(@"lights"), colours=made(@"colours");
#ifdef DEBUG
        if (!lights || !colours) NSLog(@"Second layer: %@",error);
#endif
        dispatch_async(dispatch_get_main_queue(),^{
            if (me->_stopped) return;
            if (!lights || !colours) return [me end:PPSecondEndBroken];
            me->_lights=lights; me->_colours=colours;
            [me lookAgain];
        });
    });
}
// Most films say in their first seconds whether the second layer has a picture. In the others it is empty.
- (void)lookAgain {
    [_look invalidate]; _look=nil;
    if (_stopped) return;
    if (const auto store=_remux.secondLayer) return [self beginWith:store];
    if (++_looks>120) return;
    __weak PPSecondLayer *weakSelf=self;
    _look=[NSTimer scheduledTimerWithTimeInterval:_looks<10 ? .25 : 2 repeats:NO block:^(NSTimer *) { [weakSelf lookAgain]; }];
}
- (void)beginWith:(std::shared_ptr<dolby::Store>)store {
    CMTimebaseRef source=_item.timebase, base=NULL;
    if (!source || CMTimebaseCreateWithSourceTimebase(NULL,source,&base)) return [self end:PPSecondEndBroken];
    // The same clock as the sound, so a picture shows at its moment however long it took to make.
    const CMTime now=CMTimebaseGetTime(source);
    CMTimebaseSetRateAndAnchorTime(base,1,now,now);
    _layer.controlTimebase=base;
    CFRelease(base);
    _decoder=[[PPSecondDecoder alloc] initWithRemux:_remux store:store];
    _output=[[AVPlayerItemVideoOutput alloc] initWithPixelBufferAttributes:@{
        (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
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
- (void)keepPace {
    const double rate=playback::screenRate(_fps*MAX(1.,(double)_base.player.rate),_fastest,false);
    if (!_link || (rate<24 && !_rest.on)) return;
    const CAFrameRateRange range=_rest.on ? CAFrameRateRangeMake(8,15,10) : CAFrameRateRangeMake((float)MIN(rate,48.),(float)MAX(rate,60.),(float)rate);
    if (!CAFrameRateRangeIsEqualToRange(_link.preferredFrameRateRange,range)) _link.preferredFrameRateRange=range;
}
- (void)resize {
    if (_stopped) return;
    _layer.bounds=CGRectMake(0,0,_base.bounds.size.width,_base.bounds.size.height);
    _layer.position=_base.position;
    _layer.affineTransform=_base.affineTransform;
    _layer.videoGravity=_base.videoGravity;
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
    [_layer removeFromSuperlayer];
    _waiting.clear();
    _output=nil; _decoder=nil; _item=nil; _base=nil; _remux=nil;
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
    _waiting.clear();
    [self show:NO];
    [_layer.sampleBufferRenderer flushWithRemovalOfDisplayedImage:YES completionHandler:nil];
    _given=_firstGiven=NAN;
}
- (void)show:(BOOL)on {
    if (_layer.hidden!=on) return;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    _layer.hidden=!on;
    [CATransaction commit];
}
- (void)draw:(CADisplayLink *)link {
    if (_stopped) return;
    if (_rest.changes(CACurrentMediaTime(),!_base.player.rate && !_drawing && _waiting.empty())) [self keepPace];
    const double host=link.targetTimestamp, rate=_base.player.rate;
    CMTime time=[_output itemTimeForHostTime:host];
    if (!CMTIME_IS_NUMERIC(time)) time=_item.currentTime;
    const double now=CMTimeGetSeconds(time);
    if (!isfinite(now)) return;
    const double passed=host-_seen;
    if (_seen && (now<_now-.02 || now>_now+passed*MAX(1.,rate)+.3)) {
        [self hide];
        [_decoder jump];
        _calm=0;
    }
    _now=now; _seen=host;
    if (_decoder.failed || _layer.sampleBufferRenderer.status==AVQueuedSampleBufferRenderingStatusFailed) return [self end:PPSecondEndBroken];
    [_decoder follow:now];
    [self take:now+(rate>0 ? _lead*rate : 0) rate:rate];
    [self make];
    [self place:host];
}
// Pictures of the first layer, before they are due.
- (void)take:(double)seconds rate:(double)rate {
    const CMTime time=CMTimeMakeWithSeconds(seconds,90000);
    if (_waiting.size()>=6 || ![_output hasNewPixelBufferForItemTime:time]) return;
    CMTime shown=kCMTimeInvalid;
    CVPixelBufferRef next=[_output copyPixelBufferForItemTime:time itemTimeForDisplay:&shown];
    if (!next) return;
    std::shared_ptr<__CVBuffer> held(next,[](CVPixelBufferRef b) { CVPixelBufferRelease(b); });
    if (!CMTIME_IS_NUMERIC(shown)) shown=time;
    const double at=CMTimeGetSeconds(shown), before=_waiting.empty() ? _given : CMTimeGetSeconds(_waiting.back().time);
    if (isfinite(before)) {
        if (at<=before) return;
        // One was left out, so it asked for more than there was.
        if (rate>0 && at-before>1.6/_fps) _lead=MAX(.02,_lead*.8);
    }
    _waiting.push_back({held,shown});
}
- (void)make {
    while (!_waiting.empty() && _drawing<3) {
        const Waiting one=_waiting.front();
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
        if (!other.adds()) {
            if (_drawing) { _waiting.push_front(one); return; }
            [self give:one.buffer.get() at:one.time];
            continue;
        }
        const BOOL drawn=[self draw:one with:other];
        if (_stopped) return;
        if (!drawn) return [self end:PPSecondEndBroken];
    }
}
- (id<MTLTexture>)plane:(size_t)plane of:(CVPixelBufferRef)buffer written:(BOOL)written keep:(NSMutableArray *)held {
    return [_textures textureOf:buffer plane:plane format:plane ? MTLPixelFormatRG16Uint : MTLPixelFormatR16Uint
                          usage:written ? MTLTextureUsageShaderWrite : MTLTextureUsageShaderRead keep:held];
}
- (BOOL)draw:(const Waiting &)one with:(const PPSecondPicture &)other {
    CVPixelBufferRef first=one.buffer.get(), second=other.buffer.get();
    const size_t w=CVPixelBufferGetWidth(first), h=CVPixelBufferGetHeight(first);
    const OSType form=kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange;
    // Every such film is made this way. Anything else would need other sums.
    if (CVPixelBufferGetPixelFormatType(first)!=form || CVPixelBufferGetPixelFormatType(second)!=form || (w|h)&3 || w<64 || h<64 ||
        CVPixelBufferGetWidth(second)!=w/2 || CVPixelBufferGetHeight(second)!=h/2) return NO;
    if (w!=_width || h!=_height) {
        if (_pool) { CFRelease(_pool); _pool=NULL; }
        NSDictionary *all=@{(__bridge id)kCVPixelBufferWidthKey:@(w),(__bridge id)kCVPixelBufferHeightKey:@(h),
            (__bridge id)kCVPixelBufferPixelFormatTypeKey:@(form),
            (__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{},(__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES};
        if (CVPixelBufferPoolCreate(NULL,NULL,(__bridge CFDictionaryRef)all,&_pool)) return NO;
        _width=w; _height=h;
    }
    CVPixelBufferRef out=NULL;
    NSDictionary *limit=@{(__bridge id)kCVPixelBufferPoolAllocationThresholdKey:@12};
    const CVReturn made=CVPixelBufferPoolCreatePixelBufferWithAuxAttributes(NULL,_pool,(__bridge CFDictionaryRef)limit,&out);
    if (made==kCVReturnWouldExceedAllocationThreshold) return YES;       // the screen is behind. This picture is left out
    if (made) return NO;
    std::shared_ptr<__CVBuffer> whole(out,[](CVPixelBufferRef b) { CVPixelBufferRelease(b); });
    // The colours, and what the film says about each scene. That was rewritten for a picture that isn't bent any more.
    CVBufferRemoveAllAttachments(out);
    CVBufferPropagateAttachments(first,out);
    NSMutableArray *held=[NSMutableArray array];
    id<MTLTexture> light=[self plane:0 of:first written:NO keep:held], colour=[self plane:1 of:first written:NO keep:held],
        moreLight=[self plane:0 of:second written:NO keep:held], moreColour=[self plane:1 of:second written:NO keep:held],
        outLight=[self plane:0 of:out written:YES keep:held], outColour=[self plane:1 of:out written:YES keep:held];
    id<MTLBuffer> table=[_device newBufferWithLength:sizeof(dolby::Tables) options:MTLResourceStorageModeShared];
    id<MTLCommandBuffer> command=[_queue commandBuffer];
    id<MTLComputeCommandEncoder> encoder=[command computeCommandEncoder];
    if (!light || !colour || !moreLight || !moreColour || !outLight || !outColour || !table || !encoder) { [encoder endEncoding]; return NO; }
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
    const NSUInteger turn=_turn;
    const CMTime time=one.time;
    const std::shared_ptr<__CVBuffer> a=one.buffer, b=other.buffer;
    __weak PPSecondLayer *weakSelf=self;
    _drawing++;
    [command addCompletedHandler:^(id<MTLCommandBuffer> done) {
        [held removeAllObjects];
        const double spent=(done.GPUEndTime-done.GPUStartTime)*1000;
        const BOOL worked=done.status==MTLCommandBufferStatusCompleted;
        // What the graphics chip read has to stay until here.
        (void)a; (void)b;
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
    return YES;
}
- (void)give:(CVPixelBufferRef)buffer at:(CMTime)time {
    AVSampleBufferVideoRenderer *renderer=_layer.sampleBufferRenderer;
    CMVideoFormatDescriptionRef format=NULL;
    CMSampleBufferRef sample=NULL;
    const CMSampleTimingInfo timing={kCMTimeInvalid,time,kCMTimeInvalid};
    if (renderer.readyForMoreMediaData && !CMVideoFormatDescriptionCreateForImageBuffer(NULL,buffer,&format) &&
        !CMSampleBufferCreateReadyWithImageBuffer(NULL,buffer,format,&timing,&sample)) {
        [renderer enqueueSampleBuffer:sample];
        _given=CMTimeGetSeconds(time);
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
    if (_gpuMilliseconds>600/(_fps*MAX(1.,(double)_base.player.rate))) [self end:PPSecondEndSlow];
}
- (void)place:(double)host {
    // The last picture has been up for longer than it should have, or was never on time.
    const double most=MAX(.12,3/_fps);
    if (!_layer.hidden && _base.player.rate>0 && isfinite(_given) && _now-_given>most) {
        [self hide];
        _calm=host+1;
        return;
    }
    if (_layer.hidden && isfinite(_firstGiven) && _firstGiven<=_now && _now-_given<=most && host>=_calm) {
        BOOL ready=YES;
        if (@available(iOS 17.4,macOS 14.4,*)) ready=_layer.readyForDisplay;
        if (ready) [self show:YES];
    }
}
@end
