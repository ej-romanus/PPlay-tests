// How much power a film takes, chip by chip, for scripts/timing/power.sh: the app's own drawing over Apple's player, in a window as large as an
// 11-inch iPad's screen. The figures are the Mac's own counters, which any program may read.
//     power <resources> <seconds> <film> <way> [<way> ...]
// A way is `apple` (nothing drawn), `sdr` with shaders after commas (sdr,ArtCNN_C4F16_Film.glsl), `lift` the same in HDR, `hdr` (made smaller or
// larger for Apple) or `quiet` (that without noise).
#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import "SMPVEnhancedHDR.h"
#import "SMPVFrameStage.h"
#import "PPSecondLayer.h"
#import "PPSecondDecoder.h"
#include "ShaderReader.h"
#include <IOKit/IOKitLib.h>
#include <dlfcn.h>
#include <map>
#include <sys/resource.h>
#include <string>

// Films with a second layer aren't measured here.
@implementation PPSecondDecoder
- (instancetype)initWithRemux:(SMPVRemux *)remux store:(std::shared_ptr<dolby::Store>)store { return nil; }
- (void)follow:(double)now {}
- (void)jump {}
- (BOOL)picture:(PPSecondPicture &)out at:(double)seconds within:(double)slack { return NO; }
- (void)stop {}
@end
// Nor are the viewer's own shaders, whose translator needs two more libraries. PPlay's come translated.
shaders::File shaders::read(const std::string &) { File none; none.problem="not measured here"; return none; }
void shaders::translate(File &,const std::string &) {}

typedef const void *Report;
static struct {
    CFMutableDictionaryRef (*channels)(CFStringRef,CFStringRef,uint64_t,uint64_t,uint64_t);
    Report (*subscribe)(void *,CFMutableDictionaryRef,CFMutableDictionaryRef *,uint64_t,CFTypeRef);
    CFDictionaryRef (*sample)(Report,CFMutableDictionaryRef,CFTypeRef);
    CFDictionaryRef (*between)(CFDictionaryRef,CFDictionaryRef,CFTypeRef);
    CFStringRef (*name)(CFDictionaryRef), (*unit)(CFDictionaryRef);
    int64_t (*number)(CFDictionaryRef,int);
} report;
static Report subscription; static CFMutableDictionaryRef wanted;
static bool open() {
    void *all=dlopen("/usr/lib/libIOReport.dylib",RTLD_NOW);
    if (!all) return false;
    *(void **)&report.channels=dlsym(all,"IOReportCopyChannelsInGroup"); *(void **)&report.subscribe=dlsym(all,"IOReportCreateSubscription");
    *(void **)&report.sample=dlsym(all,"IOReportCreateSamples"); *(void **)&report.between=dlsym(all,"IOReportCreateSamplesDelta");
    *(void **)&report.name=dlsym(all,"IOReportChannelGetChannelName"); *(void **)&report.unit=dlsym(all,"IOReportChannelGetUnitLabel");
    *(void **)&report.number=dlsym(all,"IOReportSimpleGetIntegerValue");
    CFMutableDictionaryRef energy=report.channels ? report.channels(CFSTR("Energy Model"),NULL,0,0,0) : NULL;
    subscription=energy ? report.subscribe(NULL,energy,&wanted,0,NULL) : NULL;
    return subscription!=NULL;
}
// Joules by part.
static std::map<std::string,double> joules(CFDictionaryRef a,CFDictionaryRef b) {
    std::map<std::string,double> sums;
    NSDictionary *apart=CFBridgingRelease(report.between(a,b,NULL));
    for (id one in apart[@"IOReportChannels"]) {
        CFDictionaryRef channel=(__bridge CFDictionaryRef)one;
        NSString *name=(__bridge NSString *)report.name(channel), *unit=[(__bridge NSString *)report.unit(channel) stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceCharacterSet];
        const double by=[unit isEqual:@"mJ"] ? 1e-3 : [unit isEqual:@"uJ"] ? 1e-6 : [unit isEqual:@"nJ"] ? 1e-9 : 0, value=report.number(channel,0)*by;
        // The whole of each part, not each core or what a counter adds up once more.
        if ([name isEqual:@"CPU Energy"]) sums["CPU"]+=value;
        else if ([name isEqual:@"GPU Energy"]) sums["GPU"]+=value;
        else if ([name hasPrefix:@"ANE"]) sums["engine"]+=value;
        else if ([name hasPrefix:@"DRAM"]) sums["memory"]+=value;
        else if ([name hasPrefix:@"DISP"] || [name hasPrefix:@"AVE"] || [name hasPrefix:@"AVD"] || [name hasPrefix:@"AMCC"] || [name hasPrefix:@"DCS"]) sums[name.UTF8String]+=value;
    }
    return sums;
}
// What the whole Mac takes, screen and all, by its own sensor, which changes about once a second. Some versions of macOS leave every counter
// above but the graphics chip's standing still. PHPC is what the chip takes, as far as anybody knows: Apple doesn't say.
struct Sensor { uint32_t key; uint8_t version[8]; uint32_t limits[4]; struct { uint32_t size,type; uint8_t about; } info; uint8_t result,status,command; uint32_t index; uint8_t bytes[32]; };
static float watts(uint32_t key) {
    static io_connect_t line=0;
    if (!line) { io_service_t all=IOServiceGetMatchingService(0,IOServiceMatching("AppleSMC")); IOServiceOpen(all,mach_task_self(),0,&line); IOObjectRelease(all); }
    Sensor ask={},told={}; size_t size=sizeof told;
    ask.key=key; ask.info.size=4; ask.command=5;
    float value=NAN;
    if (!IOConnectCallStructMethod(line,2,&ask,sizeof ask,&told,&size) && !told.result) memcpy(&value,told.bytes,4);
    return value;
}
// What this program had of the processor, in seconds.
static double processor() {
    rusage used; getrusage(RUSAGE_SELF,&used);
    return used.ru_utime.tv_sec+used.ru_stime.tv_sec+(used.ru_utime.tv_usec+used.ru_stime.tv_usec)*1e-6;
}
// Whoever sits at this Mac doesn't want a film in front of their work. So it begins once nobody has touched it for five minutes, and is over at once
// when somebody does. With BESIDE only four points of the window are on the screen: that needs nobody to leave, and tells which pictures were late or
// left out from the first on, but nothing about power.
static const bool beside=getenv("BESIDE");
static double alone() { return CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateHIDSystemState,kCGAnyInputEventType); }
static void run(double seconds) {
    for (const double until=CACurrentMediaTime()+seconds;CACurrentMediaTime()<until;) {
        [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:MIN(.25,seconds)]];
        if (!beside && alone()<1) { for (NSWindow *window in NSApp.windows) [window orderOut:nil]; puts("Somebody is at this Mac: ended"); exit(2); }
    }
}

int main(int argc,char **argv) { @autoreleasepool {
    setvbuf(stdout,NULL,_IOLBF,0);
    if (argc<5 || !open()) { puts("Nothing to measure"); return 1; }
    id<NSObject> awake=[NSProcessInfo.processInfo beginActivityWithOptions:NSActivityUserInitiated|NSActivityIdleDisplaySleepDisabled|NSActivityLatencyCritical reason:@"measuring"];
    if (!beside && alone()<300) puts("Waits until nobody has used this Mac for five minutes");
    while (!beside && alone()<300) sleep(5);
    NSString *resources=@(argv[1]); const double seconds=atof(argv[2]);
    NSURL *film=[NSURL fileURLWithPath:@(argv[3])];
    SMPVFrameStage.builtInDirectory=[resources stringByAppendingPathComponent:@"mpv/models"];
    [NSApplication sharedApplication]; [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
    __block BOOL ready=NO;
    [SMPVEnhancedHDR prepare:^{ ready=YES; }];
    while (!ready) run(.1);
    const char *quietOnce=getenv("ROUNDS");
    const int rounds=quietOnce ? atoi(quietOnce) : 1;
    for (int round=0;round<rounds;round++) for (int w=4;w<argc;w++) @autoreleasepool {
        NSArray<NSString *> *way=[@(argv[w]) componentsSeparatedByString:@","];
        NSString *kind=way[0];
        AVPlayer *player=[AVPlayer playerWithURL:film]; player.muted=YES;
        [player.currentItem.asset loadValuesAsynchronouslyForKeys:@[@"tracks"] completionHandler:^{}];
        NSWindow *window=[[NSWindow alloc] initWithContentRect:CGRectMake(40,40,1210,834) styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        window.releasedWhenClosed=NO; window.backgroundColor=NSColor.blackColor; window.level=NSFloatingWindowLevel;
        if (beside) { window.level=NSNormalWindowLevel; const CGRect screen=NSScreen.mainScreen.frame; [window setFrameOrigin:CGPointMake(CGRectGetMaxX(screen)-4,CGRectGetMinY(screen)+40)]; }
        NSView *view=window.contentView; view.wantsLayer=YES;
        AVPlayerLayer *layer=[AVPlayerLayer playerLayerWithPlayer:player]; layer.frame=view.bounds;
        [view.layer addSublayer:layer]; [window orderFrontRegardless];
        for (int i=0;i<100 && (player.currentItem.status!=AVPlayerItemStatusReadyToPlay || player.currentItem.presentationSize.width<=0);i++) run(.1);
        AVAssetTrack *track=[player.currentItem.asset tracksWithMediaType:AVMediaTypeVideo].firstObject;
        const double fps=track.nominalFrameRate>0 ? track.nominalFrameRate : 24; const CGSize size=player.currentItem.presentationSize;
        const CGFloat scale=window.backingScaleFactor;
        SMPVEnhancedHDR *drawing=nil; PPSecondLayer *sizing=nil; __block BOOL failed=NO;
        if ([kind isEqual:@"sdr"] || [kind isEqual:@"lift"]) {
            drawing=[SMPVEnhancedHDR new];
            drawing.standard=YES; drawing.bits=getenv("BITS") ? atoi(getenv("BITS")) : 8; drawing.fps=fps; drawing.view=view; drawing.keepsSize=YES;
            drawing.smooths=drawing.bits==8;
            if ([kind isEqual:@"lift"]) { drawing.lift=2; drawing.room=^{ return 2.; }; }
            // An iPad's pace, which some of a Mac's screens can keep as well.
            if (getenv("PARTS") && [drawing respondsToSelector:NSSelectorFromString(@"setInParts:")]) [drawing setValue:@YES forKey:@"inParts"];
            // The app's own folder of what it needs.
            [drawing startAbove:layer scale:scale failure:^{ failed=YES; }];
            [drawing applySizes:@[[way subarrayWithRange:NSMakeRange(1,way.count-1)]]];
            [drawing followScreen:NSScreen.mainScreen.maximumFramesPerSecond];
        } else if (![kind isEqual:@"apple"]) {
            sizing=[[PPSecondLayer alloc] initAbove:layer fps:fps];
            sizing.scale=scale; sizing.view=view; sizing.quiets=[kind isEqual:@"quiet"];
            if (getenv("BITS") && atoi(getenv("BITS"))==8 && [sizing respondsToSelector:@selector(setEightBits:)]) [sizing setValue:@YES forKey:@"eightBits"];
            if (size.width<3000) sizing.enlarges=size;
            sizing.onEnd=^(PPSecondEnd) { failed=YES; };
            [sizing followScreen:NSScreen.mainScreen.maximumFramesPerSecond];
            [sizing start];
        }
        [player play];
        for (int i=0;i<300 && !failed && (drawing ? !drawing.settled : sizing ? !sizing.displaying : NO);i++) run(.1);
        if (!beside) run(5);
        const NSUInteger uneven=drawing.uneven, drops=drawing.drops+sizing.skipped, late=drawing.tardy+sizing.late;
        const double place=CMTimeGetSeconds(player.currentTime);
        CFDictionaryRef from=report.sample(subscription,wanted,NULL); const double began=CACurrentMediaTime(), worked=processor();
        double whole=0,chip=0; int times=0; std::string when; NSUInteger known=drops; double longest=0;
        while (CACurrentMediaTime()-began<seconds) { run(.5); whole+=watts('PSTR'); chip+=watts('PHPC'); times++;
            // When pictures were left out, and how long one took in the neural engine by then.
            longest=MAX(longest,drawing.stageMilliseconds);
            const NSUInteger gone=drawing.drops+sizing.skipped;
            if (gone!=known) { char text[64]; snprintf(text,sizeof text," %lu at %.1f s (%.0f ms)",(unsigned long)(gone-known),CACurrentMediaTime()-began,drawing.stageMilliseconds); when+=text; known=gone; }
        }
        const double work=processor()-worked;
        CFDictionaryRef until=report.sample(subscription,wanted,NULL); const double took=CACurrentMediaTime()-began;
        double all=0;
        printf("%-44s",argv[w]);
        for (auto &[name,sum]:joules(from,until)) { printf(" %s %.0f",name.c_str(),sum/took*1000); all+=sum/took; }
        printf("  whole Mac %.2f W, PHPC %.2f W, processor %.0f%%",whole/times,chip/times,work/took*100);
        // Not in every commit.
        if ([drawing respondsToSelector:NSSelectorFromString(@"leftOut")]) printf(", %.0f%% left black",[[drawing valueForKey:@"leftOut"] doubleValue]*100);
        double load[1]; getloadavg(load,1);
        printf("  = %.2f W, %s, %.1f of %.1f s played, %lu left out, %lu late, %lu uneven, chip %.1f ms, engine %.1f ms, load %.1f\n",all,failed ? "FAILED" : drawing ? (drawing.settled ? "drawn" : "not drawn") : sizing ? (sizing.displaying ? "sized" : "not sized") : "plain",
            CMTimeGetSeconds(player.currentTime)-place,took,(unsigned long)(drawing.drops+sizing.skipped-drops),(unsigned long)(drawing.tardy+sizing.late-late),(unsigned long)(drawing.uneven-uneven),drawing ? drawing.gpuMilliseconds : sizing.gpuMilliseconds,drawing ? drawing.stageMilliseconds : sizing.engineMilliseconds,load[0]);
        if (!when.empty()) printf("    left out:%s, engine at most %.0f ms\n",when.c_str(),longest);
        CFRelease(from); CFRelease(until);
        [drawing stop]; [sizing stop]; [player pause]; [window orderOut:nil]; [window close];
        run(1);
    }
    [NSProcessInfo.processInfo endActivity:awake];
    return 0;
} }
