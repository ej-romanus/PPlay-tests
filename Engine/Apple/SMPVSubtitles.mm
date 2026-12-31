#import "SMPVSubtitles.h"
#import "SMPVRemux.h"
#import "../MPVConfigManager.h"
#import <Accelerate/Accelerate.h>
#import <QuartzCore/QuartzCore.h>
#include "BridgeCalls.h"
#include <algorithm>
#include <atomic>
#include <string>
#include <utility>
#include <vector>

@implementation SMPVSubtitleChoice
- (instancetype)init { if ((self=[super init])) { _embedded=-1; _rate=1; } return self; }
- (double)momentAt:(double)film {
    struct Pair { double film,file; };
    const auto *first=(const Pair *)_places.bytes, *end=first+_places.length/sizeof(Pair);
    const auto *next=std::upper_bound(first,end,film,[](double moment,const Pair &pair) { return moment<pair.film; });
    if (next==first || next==end) return (film-_delay)/_rate;
    const Pair &from=next[-1];
    return from.file+(film-from.film)*(next->file-from.file)/(next->film-from.film);
}
@end

namespace {
struct Screen { int w=0,h=0,top=0,bottom=0,left=0,right=0,videoW=0,videoH=0; double scale=1; };
}
uint32_t SMPVColour(NSString *hex,double alpha) {
    unsigned v=0xFFFFFF;
    [[NSScanner scannerWithString:[hex stringByReplacingOccurrencesOfString:@"#" withString:@""]] scanHexInt:&v];
    return v<<8 | (uint32_t)lrint(MAX(0,MIN(1,alpha))*255);
}

// One track. The drawing queue owns it, except for the first four: those belong to the main thread.
@interface SMPVSubtitleTrack : NSObject {
@public
    SMPVSubtitleChoice *choice;
    int plain;                               // as in MediaBridge: 1 opened for its words only, 2 without sounds and names
    CALayer *layer;
    unsigned round;                          // counts how often the layer was emptied
    smpv_subs *subs;
    NSMutableDictionary<NSNumber *,NSNumber *> *seen;        // how much was read of each piece of the film
    std::string font;
    double gauss;
    smpv_look look; BOOL looked;
    BOOL live;                               // fed by Apple's player
    std::vector<std::pair<int64_t,NSData *>> said;       // what it said, and from when
    NSData *shown;                           // the one of those that is drawn
    std::atomic<bool> stale;
}
@end
@implementation SMPVSubtitleTrack
- (void)dealloc { if (subs) MediaBridge::get().subs_close(subs); }
@end

/// A file that doesn't come is asked for once more, unless the server says that there is none, or nothing at all.
static void fetch(NSURL *file,bool again,void (^then)(NSData *)) {
    NSURLRequest *request=[NSURLRequest requestWithURL:file cachePolicy:NSURLRequestUseProtocolCachePolicy timeoutInterval:playback::subtitlePatience];
    [[NSURLSession.sharedSession dataTaskWithRequest:request completionHandler:^(NSData *data,NSURLResponse *response,NSError *error) {
        const NSInteger code=[response isKindOfClass:NSHTTPURLResponse.class] ? ((NSHTTPURLResponse *)response).statusCode : 200;
        if (!error && code<400) return then(data);
        if (!again || error.code==NSURLErrorTimedOut || (!error && code<500 && code!=429)) return then(nil);
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,2*NSEC_PER_SEC),dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0),^{ fetch(file,false,then); });
    }] resume];
}

@interface SMPVSubtitles () <AVPlayerItemLegibleOutputPushDelegate>
- (void)tick:(CADisplayLink *)link;
@end

// A display link keeps its target alive, so it gets one that doesn't keep the rest.
@interface SMPVSubtitleTicker : NSObject
@property(nonatomic,weak) SMPVSubtitles *owner;
@end
@implementation SMPVSubtitleTicker
+ (instancetype)to:(SMPVSubtitles *)owner { SMPVSubtitleTicker *t=[self new]; t.owner=owner; return t; }
- (void)tick:(CADisplayLink *)link { if (self.owner) [self.owner tick:link]; else [link invalidate]; }
@end

@implementation SMPVSubtitles {
    AVPlayer *_player;
    SMPVRemux *_remux;
    NSString *_folder;
    dispatch_queue_t _work;
    CADisplayLink *_link;
    SMPVSubtitleTrack *_tracks[2];
    MPVSubtitleStyle *_style;
    Screen _screen;
    double _fps;
    std::atomic<bool> _busy;
    NSDictionary<NSString *,NSData *> *_fonts;   // from the file. nil until they were asked for
    BOOL _fontsAsked;
    AVPlayerItemLegibleOutput *_output;
    __weak AVPlayerItem *_outputItem;
    CFTimeInterval _fed;
    double _last;
    BOOL _rests;                                 // the display link runs slowly
    double _speed;                               // of the film, that it was last set for
}

- (instancetype)initWithPlayer:(AVPlayer *)player remux:(SMPVRemux *)remux fonts:(NSString *)folder {
    if ((self=[super init])) {
        _player=player; _remux=remux; _folder=[folder copy];
        _work=dispatch_queue_create("subtitles",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL,QOS_CLASS_USER_INTERACTIVE,0));
        _layer=[CALayer layer];
        _layer.masksToBounds=YES;
        _brightness=1;
        _busy=false;
        _style=[MPVSubtitleStyle new];
    }
    return self;
}
- (void)dealloc { [_link invalidate]; }

- (void)show:(SMPVSubtitleChoice *)first second:(SMPVSubtitleChoice *)second {
    SMPVSubtitleChoice *wanted[]={first,second};
    for (int i=0;i<2;i++) {
        SMPVSubtitleChoice *now=_tracks[i] ? _tracks[i]->choice : nil, *next=wanted[i];
        const BOOL plainer=now && next && [self strips:next]!=_tracks[i]->plain;
        if (now && next && !plainer && now.embedded==next.embedded && (now.file==next.file || [now.file isEqual:next.file])) {
            if (now.delay!=next.delay || now.rate!=next.rate || now.height!=next.height || now.hidden!=next.hidden || !(now.places==next.places || [now.places isEqual:next.places])) {
                _tracks[i]->choice=next;
                if (_tracks[i]->live) _output.advanceIntervalForDelegateInvocation=MAX(0,-next.delay);
                [self restyle:_tracks[i]];
                if (next.hidden) [self clear:_tracks[i]];
            }
            continue;
        }
        if (!now && !next) continue;
        [self drop:i];
        if (next) [self open:next at:i];
    }
    if (_player && (_tracks[0] || _tracks[1]) && !_link) [self tickAlong];
    else if (!_tracks[0] && !_tracks[1]) { [_link invalidate]; _link=nil; }
}
- (void)tickAlong {
    SMPVSubtitleTicker *ticker=[SMPVSubtitleTicker to:self];
#if TARGET_OS_OSX
    _link=[_view displayLinkWithTarget:ticker selector:@selector(tick:)];
#else
    UIScreen *display=_display;
    _link=display ? [display displayLinkWithTarget:ticker selector:@selector(tick:)] : [CADisplayLink displayLinkWithTarget:ticker selector:@selector(tick:)];
#endif
    _rests=NO;
    _link.preferredFrameRateRange=[self pace];
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
}
#if !TARGET_OS_OSX
// A link stops with its screen, so the next one goes by the new one.
- (void)setDisplay:(UIScreen *)display {
    if (display==_display && display) return;
    _display=display;
    if (!_link) return;
    [_link invalidate];
    [self tickAlong];
}
#endif
/// Twice the film's own rate, or the rate itself above 30. Any other could make a 120 Hz screen show the film's
/// frames for uneven times. While paused only a skip or a setting changes anything. An iPad has no 48, and would show the film's frames
/// unevenly in 60 for as long as this asks for that. So there it asks for the same as the film's own clock.
- (CAFrameRateRange)pace {
    if (_rests) return CAFrameRateRangeMake(8,15,10);
    if (_fps<10 || _fps>60) return CAFrameRateRangeMake(30,60,60);
#if TARGET_OS_IPHONE
    if (UIDevice.currentDevice.userInterfaceIdiom==UIUserInterfaceIdiomPad) {
        const playback::Range all=playback::screenRange(_fps*MAX(1.,_speed),_display ? _display.maximumFramesPerSecond : 120,true);
        return CAFrameRateRangeMake((float)all.least,(float)all.most,(float)all.best);
    }
#endif
    const float best=(float)round(_fps>30 ? _fps : 2*_fps);
    return CAFrameRateRangeMake(best/2,60,best);
}
- (void)say:(NSString *)first second:(NSString *)second height:(NSInteger)height {
    NSString *lines[]={first,second};
    SMPVSubtitleChoice *places[2]={};
    // A place that was used once stays open, because opening one takes a moment.
    for (int i=0;i<2;i++) if (lines[i] || _tracks[i]) {
        places[i]=[SMPVSubtitleChoice new];
        if (i) { places[i].second=YES; places[i].height=height; }
    }
    [self show:places[0] second:places[1]];
    for (int i=0;i<2;i++) if (SMPVSubtitleTrack *track=_tracks[i]) {
        NSString *line=lines[i] ?: @"";
        dispatch_async(_work,^{ if (track->subs) MediaBridge::get().subs_say(track->subs,line.UTF8String); });
    }
    [self redraw];
}
- (void)stop {
    [self show:nil second:nil];
    if (_output) [_outputItem removeOutput:_output];
    _output=nil;
    [_layer removeFromSuperlayer];
}

- (int)strips:(SMPVSubtitleChoice *)choice { return (choice.second || [_style.assOverride isEqual:@"strip"] ? 1 : 0) | (_style.hidesSounds ? 2 : 0); }

- (void)drop:(int)place {
    SMPVSubtitleTrack *old=_tracks[place];
    _tracks[place]=nil;
    if (!old) return;
    [self clear:old];
    [CATransaction begin]; [CATransaction setDisableActions:YES];
    [old->layer removeFromSuperlayer];
    [CATransaction commit];
    old->layer=nil;
    if (old->live && _output) { [_outputItem removeOutput:_output]; _output=nil; }
    dispatch_async(_work,^{ (void)old; });     // closes on its own queue
}
- (void)clear:(SMPVSubtitleTrack *)track {
    [CATransaction begin]; [CATransaction setDisableActions:YES];
    for (CALayer *each in track->layer.sublayers) { each.contents=nil; each.hidden=YES; }
    [CATransaction commit];
    track->round++;
    track->stale=true;
}

- (void)open:(SMPVSubtitleChoice *)choice at:(int)place {
    const auto &m=MediaBridge::get();
    SMPVSubtitleTrack *track=[SMPVSubtitleTrack new];
    track->choice=choice;
    track->seen=[NSMutableDictionary dictionary];
    track->layer=[CALayer layer];
    track->layer.frame=_layer.bounds;
    track->stale=true;
    _tracks[place]=track;
    [CATransaction begin]; [CATransaction setDisableActions:YES];
    [_layer addSublayer:track->layer];
    [CATransaction commit];
    const int plain=track->plain=[self strips:choice];
    NSString *folder=_folder, *family=_style.fontFamily.length ? _style.fontFamily : @"sans-serif";
    __weak SMPVSubtitles *weak=self;
    auto ready=^(smpv_subs *subs) {            // on the drawing queue
        track->subs=subs;
        track->stale=true;
        if (subs && track->looked) m.subs_look(subs,&track->look);      // chosen while this was loading
        const BOOL isThere=subs!=NULL;
        dispatch_async(dispatch_get_main_queue(),^{
            SMPVSubtitles *host=weak;
            if (!host || host->_tracks[place]!=track) return;
            void (^tell)(BOOL)=isThere ? host.onReady : host.onProblem;
            if (tell) tell(place==1);
        });
    };
    if (choice.file) {
        NSURL *file=choice.file;
        dispatch_queue_t work=_work;
        void (^parse)(NSData *)=^(NSData *data) {      // on the drawing queue
            ready(data.length ? m.subs_file((const uint8_t *)data.bytes,(int64_t)data.length,file.lastPathComponent.UTF8String,plain,folder.fileSystemRepresentation,family.UTF8String) : NULL);
        };
        if (file.isFileURL) dispatch_async(work,^{ parse([NSData dataWithContentsOfURL:file]); });
        else fetch(file,true,^(NSData *data) { dispatch_async(work,^{ parse(data); }); });
    } else if (_remux) {
        NSData *setup=nil;
        NSString *codec=[_remux subtitleCodec:choice.embedded setup:&setup];
        NSDictionary *fonts=_fonts;
        const BOOL styled=!(plain&1) && ([codec containsString:@"ASS"] || [codec containsString:@"SSA"]);
        dispatch_async(_work,^{
            smpv_subs *subs=codec ? m.subs_open(codec.UTF8String,(const uint8_t *)setup.bytes,(int)setup.length,plain,folder.fileSystemRepresentation,family.UTF8String) : NULL;
            if (subs && styled) for (NSString *name in fonts) m.subs_font(subs,name.UTF8String,(const uint8_t *)[fonts[name] bytes],(int)[fonts[name] length]);
            ready(subs);
        });
        if (styled) [self askForFonts];
    } else {
        // Apple's player reads this one. It says each line as it begins.
        track->live=YES;
        dispatch_async(_work,^{ ready(m.subs_open("S_TEXT/UTF8",NULL,0,plain|1,folder.fileSystemRepresentation,family.UTF8String)); });
        AVPlayerItem *item=_player.currentItem;
        AVMediaSelectionGroup *group=[item.asset mediaSelectionGroupForMediaCharacteristic:AVMediaCharacteristicLegible];
        if (choice.embedded>=0 && choice.embedded<(NSInteger)group.options.count) {
            _output=[AVPlayerItemLegibleOutput new];
            _output.suppressesPlayerRendering=YES;
            _output.advanceIntervalForDelegateInvocation=MAX(0,-choice.delay);     // to show a line earlier, it has to come earlier
            [_output setDelegate:self queue:dispatch_get_main_queue()];
            _outputItem=item;
            [item addOutput:_output];
            [item selectMediaOption:group.options[(NSUInteger)choice.embedded] inMediaSelectionGroup:group];
        }
    }
    [self restyle:track];
}

- (void)askForFonts {
    if (_fontsAsked) return;
    _fontsAsked=YES;
    __weak SMPVSubtitles *weak=self;
    [_remux loadFonts:^(NSDictionary<NSString *,NSData *> *fonts) {
        SMPVSubtitles *host=weak;
        if (!host) return;
        host->_fonts=fonts;
        for (SMPVSubtitleTrack *track : host->_tracks) if (track && fonts.count && !track->choice.file && !([host strips:track->choice]&1)) dispatch_async(host->_work,^{
            if (!track->subs || MediaBridge::get().subs_kind(track->subs)!=SMPV_STYLED) return;
            for (NSString *name in fonts) MediaBridge::get().subs_font(track->subs,name.UTF8String,(const uint8_t *)fonts[name].bytes,(int)fonts[name].length);
            track->stale=true;
        });
    }];
}

/// The words with their slant and their underlines as a subtitle file writes them, which is what reads them next.
static NSString *Written(NSAttributedString *line) {
    NSString *text=line.string;
    NSMutableString *all=[NSMutableString string];
    [line enumerateAttributesInRange:NSMakeRange(0,text.length) options:0 usingBlock:^(NSDictionary<NSAttributedStringKey,id> *look,NSRange range,BOOL *) {
        const auto has=[&](CFStringRef name) { id value=look[(__bridge NSString *)name]; return [value respondsToSelector:@selector(boolValue)] && [value boolValue]; };
        const BOOL slanted=has(kCMTextMarkupAttribute_ItalicStyle), underlined=has(kCMTextMarkupAttribute_UnderlineStyle);
        NSString *open=slanted ? (underlined ? @"<i><u>" : @"<i>") : underlined ? @"<u>" : @"", *close=slanted ? (underlined ? @"</u></i>" : @"</i>") : underlined ? @"</u>" : @"";
        BOOL isOpen=NO;
        for (NSUInteger i=range.location;i<NSMaxRange(range);i++) {
            const unichar letter=[text characterAtIndex:i], next=i+1<text.length ? [text characterAtIndex:i+1] : 0;
            // Each line is written by itself.
            const BOOL isBreak=letter=='\n' || letter=='\r';
            if (isBreak==isOpen) { [all appendString:isOpen ? close : open]; isOpen=!isOpen; }
            CFStringAppendCharacters((__bridge CFMutableStringRef)all,&letter,1);
            // What the film itself writes with these signs isn't a mark. This one can't be seen.
            if ((letter=='<' && (next=='/' || (next>='A' && next<='Z') || (next>='a' && next<='z'))) || (letter=='{' && next=='\\')) [all appendString:@"\u2060"];
        }
        if (isOpen) [all appendString:close];
    }];
    return all;
}
/// Lines go up when a name stands on the picture below.
static BOOL StandsAbove(NSAttributedString *line) {
    id place=line.length ? [line attribute:(__bridge NSString *)kCMTextMarkupAttribute_OrthogonalLinePositionPercentageRelativeToWritingDirection atIndex:0 effectiveRange:NULL] : nil;
    return [place respondsToSelector:@selector(doubleValue)] && [place doubleValue]<40;
}

- (void)legibleOutput:(AVPlayerItemLegibleOutput *)output didOutputAttributedStrings:(NSArray<NSAttributedString *> *)strings nativeSampleBuffers:(NSArray *)buffers forItemTime:(CMTime)time {
    SMPVSubtitleTrack *track=nil;
    for (SMPVSubtitleTrack *each : _tracks) if (each && each->live) track=each;
    if (output!=_output || !track) return;
    NSMutableArray *lines=[NSMutableArray array];
    BOOL above=YES;
    for (NSAttributedString *line in strings) if (line.length) { [lines addObject:Written(line)]; above=above && StandsAbove(line); }
    NSString *words=[lines componentsJoinedByString:@"\n"];
    if (words.length && above) words=[@"{\\an8}" stringByAppendingString:words];
    NSData *text=[words dataUsingEncoding:NSUTF8StringEncoding];
    const int64_t at=llround(CMTimeGetSeconds(time)*1000);
    dispatch_async(_work,^{
        auto &said=track->said;
        while (!said.empty() && said.back().first>=at) said.pop_back();
        if (said.size()>200) said.erase(said.begin(),said.begin()+100);
        said.push_back({at,text});
        track->stale=true;
    });
}
/// After a skip, what was said before no longer counts.
- (void)outputSequenceWasFlushed:(AVPlayerItemOutput *)output {
    SMPVSubtitleTrack *track=nil;
    for (SMPVSubtitleTrack *each : _tracks) if (each && each->live) track=each;
    if (output!=_output || !track) return;
    dispatch_async(_work,^{ track->said.clear(); track->stale=true; });
}
/// Apple's player says a line when it begins, and says nothing when it ends. With a delay both have to wait.
- (void)recall:(SMPVSubtitleTrack *)track at:(int64_t)now {
    NSData *text=nil;
    int64_t from=0;
    for (const auto &[at,line] : track->said) if (at<=now) { from=at; text=line; }
    if (text==track->shown) return;
    track->shown=text;
    MediaBridge::get().subs_clear(track->subs);
    if (text.length) MediaBridge::get().subs_add(track->subs,(const uint8_t *)text.bytes,(int)text.length,from,3600000);
}

#pragma mark - Look

- (void)setStyle:(MPVSubtitleStyle *)style {
    const BOOL font=![style.fontFamily isEqual:_style.fontFamily];
    _style=[style copy];
    for (int i=0;i<2;i++) if (SMPVSubtitleTrack *track=_tracks[i]) {
        if ([self strips:track->choice]!=track->plain || font) { SMPVSubtitleChoice *choice=track->choice; [self drop:i]; [self open:choice at:i]; }
        else [self restyle:track];
    }
}
- (void)setBrightness:(double)brightness {
    if (_brightness==brightness) return;
    _brightness=brightness;
    for (SMPVSubtitleTrack *track : _tracks) if (track) [self restyle:track];
}
- (void)setOrdinaryHD:(BOOL)on {
    if (_ordinaryHD==on) return;
    _ordinaryHD=on;
    for (SMPVSubtitleTrack *track : _tracks) if (track) [self restyle:track];
}
- (void)restyle:(SMPVSubtitleTrack *)track {
    MPVSubtitleStyle *s=_style;
    SMPVSubtitleChoice *choice=track->choice;
    const double gain=_brightness;
    const BOOL hd=_ordinaryHD;
    dispatch_async(_work,^{
        track->font=s.fontFamily.length ? s.fontFamily.UTF8String : "sans-serif";
        track->gauss=s.pgsGauss;
        smpv_look look{};
        look.font=track->font.c_str();
        look.font_size=s.fontSize; look.scale=s.scale*(choice.second ? MPVSecondSubtitleSize : 1); look.spacing=s.spacing; look.border=s.borderSize; look.shadow=s.shadowOffset; look.blur=s.blur;
        look.color=SMPVColour(s.textColorHex,s.textOpacity); look.border_color=SMPVColour(s.borderColorHex,s.borderOpacity); look.back_color=SMPVColour(s.backColorHex,s.backOpacity);
        look.bold=s.bold; look.italic=s.italic;
        look.border_style=[s.borderStyle isEqual:@"opaque-box"] ? 3 : [s.borderStyle isEqual:@"background-box"] ? 4 : 1;
        look.align_x=[s.alignX isEqual:@"left"] ? -1 : [s.alignX isEqual:@"right"] ? 1 : 0;
        look.align_y=[s.alignY isEqual:@"top"] ? -1 : [s.alignY isEqual:@"center"] ? 0 : 1;
        look.margin_x=(int)s.marginX; look.margin_y=(int)s.marginY;
        look.pos=choice.second ? (int)choice.height : (int)s.pos;
        look.covered=(int)s.covered; look.side=s.side;
        look.free=s.anywhere; look.x=s.x; look.y=s.y; look.roof=s.roof; look.floor=s.floor; look.wide=s.wide;
        look.part=choice.second ? 2 : s.hasSecond ? 1 : 0;
        look.other=choice.second ? 1/MPVSecondSubtitleSize : MPVSecondSubtitleSize;
        look.override=[s.assOverride isEqual:@"yes"] ? 1 : [s.assOverride isEqual:@"scale"] ? 2 : [s.assOverride isEqual:@"force"] ? 3 : [s.assOverride isEqual:@"spoken"] ? 4 : s.scale!=1 ? 2 : 0;
        look.margins=s.useMargins; look.fix_timing=s.fixTiming; look.gray=s.pgsGray;
        look.gain=gain; look.bt709=hd;
        track->look=look; track->looked=YES;
        if (track->subs) MediaBridge::get().subs_look(track->subs,&look);
        track->stale=true;
    });
    [self redraw];
}
- (void)setScreen:(CGRect)screen picture:(CGRect)picture scale:(CGFloat)scale size:(CGSize)size fps:(double)fps {
    Screen next;
    next.w=(int)lround(screen.size.width*scale); next.h=(int)lround(screen.size.height*scale);
    next.left=(int)lround((picture.origin.x-screen.origin.x)*scale); next.top=(int)lround((picture.origin.y-screen.origin.y)*scale);
    next.right=next.w-next.left-(int)lround(picture.size.width*scale); next.bottom=next.h-next.top-(int)lround(picture.size.height*scale);
    next.videoW=(int)size.width; next.videoH=(int)size.height; next.scale=scale;
    if (fps!=_fps) { _fps=fps; if (_link) _link.preferredFrameRateRange=[self pace]; }
    if (!memcmp(&next,&_screen,sizeof next) && CGRectEqualToRect(_layer.frame,screen)) return;
    _screen=next;
    [CATransaction begin]; [CATransaction setDisableActions:YES];
    _layer.frame=screen;
    for (SMPVSubtitleTrack *track : _tracks) if (track) { track->layer.frame=_layer.bounds; track->stale=true; }
    [CATransaction commit];
    [self redraw];
}

#pragma mark - Drawing

/// Without a player, for whenever something changed.
- (void)redraw {
    if (_player || _screen.w<=0) return;
    const Screen screen=_screen;
    SMPVSubtitleTrack *first=_tracks[0], *second=_tracks[1];
    const unsigned one=first ? first->round : 0, two=second ? second->round : 0;
    dispatch_async(_work,^{
        for (auto [track,round] : {std::pair{first,one},std::pair{second,two}}) if (track && track->subs) [self draw:track at:0 on:screen round:round];
    });
}

- (void)tick:(CADisplayLink *)link {
    AVPlayerItem *item=_player.currentItem;
    if (!item || _busy || _screen.w<=0) return;
    double now=CMTimeGetSeconds(_player.currentTime);
    if (!isfinite(now)) return;
    const BOOL rests=!_player.rate;
    if (const double speed=rests ? _speed : _player.rate; rests!=_rests || speed!=_speed) { _rests=rests; _speed=speed; link.preferredFrameRateRange=[self pace]; }
    now+=MAX(0,link.targetTimestamp-CACurrentMediaTime())*_player.rate;
    // A line belongs to a frame, so it changes when the frame does and not a moment before.
    if (_fps>1) now=floor(now*_fps+.02)/_fps+.0005;
    if (_player.rate>0 && now<_last && _last-now<.1) now=_last;     // the clock wavers a little
    SMPVSubtitleTrack *first=_tracks[0], *second=_tracks[1];
    const BOOL feed=CACurrentMediaTime()-_fed>.25;
    // While paused nothing changes by itself.
    if (now==_last && !feed && !(first && first->stale) && !(second && second->stale)) return;
    _last=now;
    if (feed) _fed=CACurrentMediaTime();
    const Screen screen=_screen;
    SMPVRemux *remux=_remux;
    // These change on the main thread, so they are taken along.
    SMPVSubtitleChoice *one=first ? first->choice : nil, *two=second ? second->choice : nil;
    const std::pair<unsigned,unsigned> rounds{first ? first->round : 0,second ? second->round : 0};
    _busy=true;
    dispatch_async(_work,^{
        for (auto [track,choice] : {std::pair{first,one},std::pair{second,two}}) if (track && track->subs) {
            if (feed && remux && !choice.file) [self feed:track as:choice.embedded from:remux];
            const int64_t moment=llround([choice momentAt:now]*1000);
            if (track->live) [self recall:track at:moment];
            if (!choice.hidden) [self draw:track at:moment on:screen round:track==first ? rounds.first : rounds.second];
        }
        self->_busy=false;
    });
}

- (void)feed:(SMPVSubtitleTrack *)track as:(NSInteger)index from:(SMPVRemux *)remux {
    smpv_subs *subs=track->subs;
    [remux subtitlesFor:index except:track->seen add:^(NSData *packet,int64_t start,int64_t duration) {
        MediaBridge::get().subs_add(subs,(const uint8_t *)packet.bytes,(int)packet.length,start,duration);
    }];
}

static CGImageRef PictureOf(const smpv_rect &r,double blur) {
    const size_t row=(size_t)r.stride, height=(size_t)r.height;
    CFMutableDataRef data=CFDataCreateMutable(NULL,(CFIndex)(row*height));
    CFDataSetLength(data,(CFIndex)(row*height));
    if (blur>0) {
        // Three small averages look like the soft edge mpv gives them.
        const uint32_t size=(uint32_t)MAX(1,lround(blur*r.height/r.h*1.2))|1;
        vImage_Buffer from{(void *)r.data,height,(vImagePixelCount)r.width,row}, to{CFDataGetMutableBytePtr(data),height,(vImagePixelCount)r.width,row};
        vImageTentConvolve_ARGB8888(&from,&to,NULL,0,0,size,size,NULL,kvImageEdgeExtend);
    } else memcpy(CFDataGetMutableBytePtr(data),r.data,row*height);
    CGDataProviderRef provider=CGDataProviderCreateWithCFData(data);
    CFRelease(data);
    static CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image=CGImageCreate((size_t)r.width,height,8,32,row,space,(CGBitmapInfo)kCGImageAlphaPremultipliedFirst|kCGBitmapByteOrder32Little,provider,NULL,true,kCGRenderingIntentDefault);
    CGDataProviderRelease(provider);
    return image;
}

/// Makes the pictures here, on the drawing queue. Only the main thread may show them: a transaction that ends
/// anywhere else also lays out whatever UIKit has waiting, and UIKit stops the app for that.
- (void)draw:(SMPVSubtitleTrack *)track at:(int64_t)now on:(const Screen &)screen round:(unsigned)round {
    const auto &m=MediaBridge::get();
    smpv_rect rects[16];
    m.subs_frame(track->subs,screen.w,screen.h,screen.top,screen.bottom,screen.left,screen.right,screen.videoW,screen.videoH);
    int count=m.subs_draw(track->subs,now,rects,16);
    if (track->stale.exchange(false) && count<0) {
        // The layers were emptied, so what didn't change has to be drawn once more.
        m.subs_frame(track->subs,screen.w+1,screen.h,screen.top,screen.bottom,screen.left,screen.right+1,screen.videoW,screen.videoH);
        m.subs_frame(track->subs,screen.w,screen.h,screen.top,screen.bottom,screen.left,screen.right,screen.videoW,screen.videoH);
        count=m.subs_draw(track->subs,now,rects,16);
    }
    if (count<0) return;
    const BOOL pictures=m.subs_kind(track->subs)==SMPV_PICTURES;
    std::vector<CGRect> frames;
    NSMutableArray *images=[NSMutableArray array];
    for (int i=0;i<count;i++) {
        const smpv_rect &r=rects[i];
        CGImageRef image=PictureOf(r,pictures ? track->gauss : 0);
        [images addObject:(__bridge_transfer id)image ?: (id)NSNull.null];
        frames.push_back(CGRectMake(r.x/screen.scale,r.y/screen.scale,r.w/screen.scale,r.h/screen.scale));
    }
    dispatch_async(dispatch_get_main_queue(),^{
        // Emptied or closed in the meantime.
        CALayer *host=track->layer;
        if (!host || track->round!=round) { track->stale=true; return; }
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        while (host.sublayers.count<images.count) [host addSublayer:[CALayer layer]];
        NSArray<CALayer *> *layers=host.sublayers;
        for (NSUInteger i=0;i<layers.count;i++) {
            CALayer *each=layers[i];
            if (i>=images.count) { each.contents=nil; each.hidden=YES; continue; }
            each.contents=images[i]==NSNull.null ? nil : images[i];
            each.magnificationFilter=kCAFilterLinear; each.minificationFilter=pictures ? kCAFilterTrilinear : kCAFilterLinear;
            each.frame=frames[i];
            each.hidden=NO;
        }
        [CATransaction commit];
    });
}
@end
