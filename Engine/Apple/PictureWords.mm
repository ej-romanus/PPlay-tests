#import "PictureWords.h"
#import <CoreGraphics/CoreGraphics.h>
#import <CoreML/CoreML.h>
#import <CoreText/CoreText.h>
#import <Vision/Vision.h>
#include "BridgeCalls.h"
#include <algorithm>
#include <atomic>
#include <map>
#include <mutex>
#include <set>

namespace {
constexpr int kWide=1920, kHigh=1080, kEdge=24;
constexpr double kPatience=3;

/// All pictures are read here, one after the other: with more than two at once Vision can block for good.
dispatch_queue_t desk() {
    static dispatch_queue_t queue=dispatch_queue_create("app.pplay.words",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL,QOS_CLASS_USER_INITIATED,0));
    return queue;
}
std::atomic<double> reading{0};     // since when, or 0

/// "en" from "eng" or "en-US". Films also use the older names of some languages.
NSString *Short(NSString *language) {
    NSString *newer=@{@"ger":@"de",@"fre":@"fr",@"chi":@"zh",@"dut":@"nl",@"cze":@"cs",@"rum":@"ro",@"may":@"ms"}[language ?: @""];
    if (newer) return newer;
    NSString *whole=[NSLocale canonicalLanguageIdentifierFromString:language ?: @""];
    return [whole componentsSeparatedByCharactersInSet:[NSCharacterSet characterSetWithCharactersInString:@"-_"]].firstObject.lowercaseString ?: @"";
}
BOOL Unknown(NSString *language) { return !language.length || [@[@"und",@"mul",@"zxx",@"mis"] containsObject:language]; }

uint64_t mark(uint64_t so,const void *data,size_t n) {
    const auto *p=(const uint8_t *)data;
    for (size_t i=0;i<n;i++) so=(so^p[i])*1099511628211u;
    return so;
}

/// What shows at one moment, on black.
CGImageRef Drawn(const smpv_rect *rects,int count,CGRect area) {
    static CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef all=CGBitmapContextCreate(NULL,(size_t)area.size.width,(size_t)area.size.height,8,0,space,(CGBitmapInfo)kCGImageAlphaPremultipliedFirst|kCGBitmapByteOrder32Little);
    if (!all) return NULL;
    CGContextSetRGBFillColor(all,0,0,0,1);
    CGContextFillRect(all,CGRectMake(0,0,area.size.width,area.size.height));
    CGContextSetInterpolationQuality(all,kCGInterpolationHigh);
    for (int i=0;i<count;i++) {
        const smpv_rect &r=rects[i];
        CFDataRef data=CFDataCreateWithBytesNoCopy(NULL,r.data,(CFIndex)r.stride*r.height,kCFAllocatorNull);
        CGDataProviderRef provider=CGDataProviderCreateWithCFData(data);
        CGImageRef one=CGImageCreate((size_t)r.width,(size_t)r.height,8,32,(size_t)r.stride,space,(CGBitmapInfo)kCGImageAlphaPremultipliedFirst|kCGBitmapByteOrder32Little,provider,NULL,true,kCGRenderingIntentDefault);
        // This counts from below.
        if (one) CGContextDrawImage(all,CGRectMake(r.x-area.origin.x,CGRectGetMaxY(area)-r.y-r.h,r.w,r.h),one);
        CGImageRelease(one);
        CGDataProviderRelease(provider);
        CFRelease(data);
    }
    CGImageRef image=CGBitmapContextCreateImage(all);
    CGContextRelease(all);
    return image;
}

/// Some words that anything can read, in white on black.
CGImageRef Sample() {
    static CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef all=CGBitmapContextCreate(NULL,400,100,8,0,space,(CGBitmapInfo)kCGImageAlphaPremultipliedFirst|kCGBitmapByteOrder32Little);
    if (!all) return NULL;
    CGContextSetRGBFillColor(all,0,0,0,1);
    CGContextFillRect(all,CGRectMake(0,0,400,100));
    CTFontRef font=CTFontCreateWithName(CFSTR("Helvetica"),48,NULL);
    CGColorRef white=CGColorCreateSRGB(1,1,1,1);
    CFAttributedStringRef words=CFAttributedStringCreate(NULL,CFSTR("Hello there"),
        (__bridge CFDictionaryRef)@{(__bridge id)kCTFontAttributeName:(__bridge id)font,(__bridge id)kCTForegroundColorAttributeName:(__bridge id)white});
    CTLineRef line=CTLineCreateWithAttributedString(words);
    CGContextSetTextPosition(all,40,34);
    CTLineDraw(line,all);
    CGImageRef image=CGBitmapContextCreateImage(all);
    CFRelease(line); CFRelease(words); CGColorRelease(white); CFRelease(font); CGContextRelease(all);
    return image;
}
}

@implementation PictureWords {
    NSString *_codec, *_language;
    NSData *_setup;
    std::mutex _lock;                                    // guards this
    std::map<uint64_t,NSArray<NSString *> *> _known;     // by picture: one stays across the pieces of a film, or comes back
}

+ (BOOL)reads:(NSString *)codec in:(NSString *)language {
    if (![@[@"S_HDMV/PGS",@"S_VOBSUB",@"S_DVBSUB"] containsObject:codec]) return NO;
    if (Unknown(language)) return YES;
    // Asking Vision takes a moment, and this is asked while a film opens. In others it would only see nonsense.
    static NSSet<NSString *> *known;
    static dispatch_once_t once;
    dispatch_once(&once,^{
        known=[NSSet setWithArray:[@"en fr it de es pt zh yue ko ja ru uk th vi" componentsSeparatedByString:@" "]];
        if (@available(iOS 18,macOS 15,*)) known=[known setByAddingObjectsFromArray:[@"ar tr id cs da nl no nb nn ms pl ro sv" componentsSeparatedByString:@" "]];
    });
    return [known containsObject:Short(language)];
}

- (instancetype)initWithCodec:(NSString *)codec setup:(NSData *)setup language:(NSString *)language {
    if ((self=[super init])) { _codec=[codec copy]; _setup=setup; _language=[language copy]; }
    return self;
}

- (VNRecognizeTextRequest *)request {
    VNRecognizeTextRequest *request=[VNRecognizeTextRequest new];
    request.recognitionLevel=VNRequestTextRecognitionLevelAccurate;
    request.usesLanguageCorrection=YES;
    NSString *wanted=Unknown(_language) ? nil : Short(_language);
    if ([@[@"nn",@"nb"] containsObject:wanted ?: @""]) wanted=@"no";
    NSMutableArray<NSString *> *fitting=[NSMutableArray array];
    if (wanted) for (NSString *each in [request supportedRecognitionLanguagesAndReturnError:nil]) {
        NSString *own=Short(each);
        if ([own isEqual:wanted] || ([wanted isEqual:@"no"] && [own isEqual:@"nb"])) [fitting addObject:each];
    }
    if (fitting.count) request.recognitionLanguages=fitting;
    // Films rarely say which kind of Chinese it is.
    request.automaticallyDetectsLanguage=!fitting.count || [wanted isEqual:@"zh"];
    return request;
}

/// The words in a picture, the ones above first. Those that belong at the top say so.
- (NSArray<NSString *> *)look:(CGImageRef)image in:(CGRect)area {
    VNRecognizeTextRequest *request=[self request];
    VNImageRequestHandler *handler=[[VNImageRequestHandler alloc] initWithCGImage:image options:@{}];
    NSError *problem=nil;
    if (![handler performRequests:@[request] error:&problem]) {
        // Out of sight an app may not use every part of the device.
        request=[self request];
        NSDictionary<VNComputeStage,NSArray<id<MLComputeDeviceProtocol>> *> *stages=[request supportedComputeStageDevicesAndReturnError:nil];
        for (VNComputeStage stage in stages) for (id<MLComputeDeviceProtocol> device in stages[stage])
            if ([(id)device isKindOfClass:MLCPUComputeDevice.class]) { [request setComputeDevice:device forComputeStage:stage]; break; }
        if (![handler performRequests:@[request] error:&problem]) { NSLog(@"Reading a subtitle failed: %@",problem); return nil; }
    }
    struct Part { CGRect box; NSString *text; };
    std::vector<Part> parts;
    for (VNRecognizedTextObservation *each in request.results) {
        NSString *text=[each topCandidates:1].firstObject.string;
        if (!text.length) continue;
        const CGRect b=each.boundingBox;                 // counts from below
        parts.push_back({CGRectMake(b.origin.x*area.size.width,area.origin.y+(1-CGRectGetMaxY(b))*area.size.height,b.size.width*area.size.width,b.size.height*area.size.height),text});
    }
    std::sort(parts.begin(),parts.end(),[](const Part &a,const Part &b) { return CGRectGetMidY(a.box)<CGRectGetMidY(b.box); });
    // Parts at the same height are one line.
    const bool backwards=[Short(_language) isEqual:@"ar"];
    for (size_t i=0;i<parts.size();) {
        size_t end=i+1;
        while (end<parts.size() && CGRectGetMidY(parts[end].box)-CGRectGetMidY(parts[i].box)<parts[i].box.size.height*.5) end++;
        std::sort(parts.begin()+(long)i,parts.begin()+(long)end,[&](const Part &a,const Part &b) { return (a.box.origin.x<b.box.origin.x)!=backwards; });
        for (size_t k=i+1;k<end;k++) { parts[i].text=[parts[i].text stringByAppendingFormat:@" %@",parts[k].text]; }
        parts.erase(parts.begin()+(long)i+1,parts.begin()+(long)end);
        i++;
    }
    NSMutableArray<NSString *> *above=[NSMutableArray array], *below=[NSMutableArray array];
    for (auto &one : parts) [(CGRectGetMidY(one.box)<kHigh*.4 ? above : below) addObject:one.text];
    NSMutableArray<NSString *> *all=[NSMutableArray array];
    if (above.count) [all addObject:[@"{\\an8}" stringByAppendingString:[above componentsJoinedByString:@"\n"]]];
    if (below.count) [all addObject:[below componentsJoinedByString:@"\n"]];
    return all;
}

- (void)prepare:(void (^)(BOOL))done {
    dispatch_async(desk(),^{
        BOOL works=NO;
        reading=CFAbsoluteTimeGetCurrent();
        @autoreleasepool {
            if (CGImageRef image=Sample()) {
                works=[self look:image in:CGRectMake(0,0,400,100)].count>0;
                CGImageRelease(image);
            }
        }
        reading=0;
        if (done) done(works);
    });
}

/// NO when it would take too long. What was read stays known, for when the player asks again.
- (BOOL)words:(NSArray<NSString *> **)out of:(CGImageRef)image in:(CGRect)area as:(uint64_t)which {
    // After an update of the system Vision gets itself ready first, and that can take minutes.
    const double since=reading;
    if (since && CFAbsoluteTimeGetCurrent()-since>kPatience) return NO;
    CGImageRetain(image);
    dispatch_semaphore_t there=dispatch_semaphore_create(0);
    dispatch_async(desk(),^{
        reading=CFAbsoluteTimeGetCurrent();
        @autoreleasepool {
            if (NSArray<NSString *> *found=[self look:image in:area]) {
                std::lock_guard<std::mutex> hold(self->_lock);
                if (self->_known.size()>400) self->_known.clear();
                self->_known[which]=found;
            }
        }
        reading=0;
        CGImageRelease(image);
        dispatch_semaphore_signal(there);
    });
    if (dispatch_semaphore_wait(there,dispatch_time(DISPATCH_TIME_NOW,(int64_t)(kPatience*NSEC_PER_SEC)))) return NO;
    [self has:which words:out];
    return YES;
}
- (BOOL)has:(uint64_t)which words:(NSArray<NSString *> **)out {
    std::lock_guard<std::mutex> hold(_lock);
    const auto found=_known.find(which);
    if (found==_known.end()) return NO;
    *out=found->second;
    return YES;
}

- (BOOL)read:(const std::vector<PicturePacket> &)packets from:(int64_t)from to:(int64_t)to give:(BOOL (^)(NSString *,int64_t,int64_t))give {
    const auto &m=MediaBridge::get();
    smpv_subs *subs=m.subs_open(_codec.UTF8String,(const uint8_t *)_setup.bytes,(int)_setup.length,0,NULL,"");
    if (!subs) return YES;
    m.subs_frame(subs,kWide,kHigh,0,0,0,0,kWide,kHigh);
    std::set<int64_t> moments{from};
    for (auto &each : packets) {
        m.subs_add(subs,(const uint8_t *)each.data.bytes,(int)each.data.length,each.start,each.length);
        for (int64_t at : {each.start,each.start+MAX(0,each.length)}) if (at>from && at<to) moments.insert(at);
    }
    NSArray<NSString *> *shown=nil;
    int64_t since=from;
    BOOL wanted=YES, late=NO;
    auto say=[&](int64_t until) {
        for (NSString *text in shown) wanted=wanted && give(text,since,until-since);
        since=until;
    };
    for (int64_t now : moments) @autoreleasepool {
        smpv_rect rects[16];
        const int count=m.subs_draw(subs,now,rects,16);
        if (count<0) continue;
        NSArray<NSString *> *next=nil;
        CGRect area=CGRectNull;
        uint64_t which=14695981039346656037u;
        for (int i=0;i<count;i++) {
            const smpv_rect &r=rects[i];
            area=CGRectUnion(area,CGRectMake(r.x,r.y,r.w,r.h));
            which=mark(mark(which,&r.y,sizeof r.y),r.data,(size_t)r.stride*(size_t)r.height);
        }
        if (count && !CGRectIsEmpty(area)) {
            area=CGRectIntegral(CGRectInset(area,-kEdge,-kEdge));
            // The player waits for these lines, and the film with it. Better none than that.
            if (![self has:which words:&next] && !late) if (CGImageRef image=Drawn(rects,count,area)) {
                late=![self words:&next of:image in:area as:which];
                CGImageRelease(image);
            }
        }
        if (next==shown || [next isEqual:shown]) continue;
        say(now);
        shown=next;
        if (!wanted) break;
    }
    if (wanted) say(to);
    m.subs_close(subs);
    return wanted;
}
@end
