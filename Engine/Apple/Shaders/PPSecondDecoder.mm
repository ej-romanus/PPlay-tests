#import "PPSecondDecoder.h"
#import "../SMPVRemux.h"
#import <VideoToolbox/VideoToolbox.h>

// A picture has 6 MB. More of them than these would cost memory, and with fewer one can be missing: they are not
// decoded in the order they are shown.
static const size_t kAhead=8;
static const double kBehind=.1;

@implementation PPSecondDecoder {
    SMPVRemux *_remux;
    std::shared_ptr<dolby::Store> _store;
    dispatch_queue_t _work;
    std::mutex _lock;                       // guards these
    std::map<double,PPSecondPicture> _there;
    double _now;
    BOOL _running, _jumped, _stopped;
    // Only used on _work.
    size_t _piece, _number;
    CMVideoFormatDescriptionRef _format;
    VTDecompressionSessionRef _session;
    int _broken;
}
- (instancetype)initWithRemux:(SMPVRemux *)remux store:(std::shared_ptr<dolby::Store>)store {
    if ((self=[super init])) {
        _remux=remux; _store=store; _jumped=YES;
        _work=dispatch_queue_create("app.pplay.second",dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL,QOS_CLASS_USER_INTERACTIVE,0));
    }
    return self;
}
- (void)dealloc {
    [self endSession];
    if (_format) CFRelease(_format);
}
- (void)endSession {
    if (!_session) return;
    VTDecompressionSessionInvalidate(_session);
    CFRelease(_session);
    _session=NULL;
}
- (void)follow:(double)now {
    {
        std::lock_guard<std::mutex> hold(_lock);
        _now=now;
        if (_running || _stopped) return;
        _running=YES;
    }
    dispatch_async(_work,^{ @autoreleasepool { while ([self step]) {} } });
}
- (void)jump {
    std::lock_guard<std::mutex> hold(_lock);
    _jumped=YES;
    _there.clear();
}
- (void)stop {
    std::lock_guard<std::mutex> hold(_lock);
    _stopped=YES;
    _there.clear();
}
- (BOOL)picture:(PPSecondPicture &)out at:(double)seconds within:(double)slack {
    std::lock_guard<std::mutex> hold(_lock);
    auto next=_there.lower_bound(seconds-slack), best=_there.end();
    for (;next!=_there.end() && next->first<=seconds+slack;++next)
        if (best==_there.end() || fabs(next->first-seconds)<fabs(best->first-seconds)) best=next;
    if (best==_there.end()) return NO;
    out=best->second;
    return YES;
}
// The next picture, in the order of the file. NO when there is nothing to do for now.
- (BOOL)step {
    double now;
    BOOL jumped;
    {
        std::lock_guard<std::mutex> hold(_lock);
        _there.erase(_there.begin(),_there.lower_bound(_now-kBehind));
        if (_stopped || _failed || (size_t)std::distance(_there.upper_bound(_now),_there.end())>=kAhead) { _running=NO; return NO; }
        now=_now; jumped=_jumped; _jumped=NO;
    }
    // A picture needs those before it, back to where its piece begins.
    const size_t playing=[_remux pieceAt:now];
    if (jumped || playing>_piece) { _piece=playing; _number=0; }
    dolby::Store::Picture next;
    const auto here=_store->get(_piece,_number,next);
    if (here==dolby::Store::Here::Over) { _piece++; _number=0; return YES; }
    if (here==dolby::Store::Here::No) {
        std::lock_guard<std::mutex> hold(_lock);
        _running=NO;
        return NO;
    }
    _number++;
    const BOOL seen=next.seconds>=now-kBehind;
    PPSecondPicture made;
    made.recipe=next.recipe;
    const OSStatus status=[self decode:next to:seen ? &made.buffer : nullptr];
    if (status==kVTInvalidSessionErr) {         // iOS takes it away while the app is in the background
        // Not again at once: it can stay away for as long as the app isn't seen.
        [self endSession];
        _number=0;
        if (++_broken>=48) _failed=YES;
        std::lock_guard<std::mutex> hold(_lock);
        _running=NO;
        return NO;
    }
    if (!status) _broken=0;
    else if (++_broken>=48) _failed=YES;
    if (seen) {
        std::lock_guard<std::mutex> hold(_lock);
        if (!_jumped && !_stopped) _there[next.seconds]=made;
    }
    return YES;
}
- (OSStatus)decode:(const dolby::Store::Picture &)picture to:(std::shared_ptr<__CVBuffer> *)out {
    if (!picture.size) return noErr;
    // The settings come with the first picture of a piece. Apple wants them apart from it.
    std::vector<const uint8_t *> sets;
    std::vector<size_t> sizes;
    mkv::Bytes body;
    const uint8_t *p=picture.data();
    for (size_t at=0;at+6<=picture.size;) {
        const size_t n=(size_t)mkv::number(p+at,4);
        if (n>picture.size-at-4) return kVTVideoDecoderBadDataErr;
        const int type=n ? p[at+4]>>1&63 : 0;
        if (type>=32 && type<=34) { sets.push_back(p+at+4); sizes.push_back(n); }
        else if (n>2 && (type<32 || type>=39)) body.append((const char *)p+at,n+4);
        at+=n+4;
    }
    if (sets.size()>=3) {
        CMVideoFormatDescriptionRef format=NULL;
        const OSStatus status=CMVideoFormatDescriptionCreateFromHEVCParameterSets(NULL,sets.size(),sets.data(),sizes.data(),4,NULL,&format);
        if (status) return status;
        if (_session && !CMFormatDescriptionEqual(format,_format) && !VTDecompressionSessionCanAcceptFormatDescription(_session,format)) [self endSession];
        if (_format) CFRelease(_format);
        _format=format;
    }
    if (!_format) return kVTVideoDecoderBadDataErr;
    if (!_session) {
        NSDictionary *form=@{(__bridge id)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange),
            (__bridge id)kCVPixelBufferMetalCompatibilityKey:@YES,(__bridge id)kCVPixelBufferIOSurfacePropertiesKey:@{}};
        const OSStatus status=VTDecompressionSessionCreate(NULL,_format,NULL,(__bridge CFDictionaryRef)form,NULL,&_session);
        if (status) return status;
        VTSessionSetProperty(_session,kVTDecompressionPropertyKey_RealTime,kCFBooleanTrue);
    }
    if (body.empty()) return noErr;
    CMBlockBufferRef block=NULL;
    CMSampleBufferRef sample=NULL;
    OSStatus status=CMBlockBufferCreateWithMemoryBlock(NULL,NULL,body.size(),NULL,NULL,0,body.size(),kCMBlockBufferAssureMemoryNowFlag,&block);
    if (!status) status=CMBlockBufferReplaceDataBytes(body.data(),block,0,body.size());
    const CMSampleTimingInfo timing={kCMTimeInvalid,CMTimeMakeWithSeconds(picture.seconds,90000),kCMTimeInvalid};
    const size_t size=body.size();
    if (!status) status=CMSampleBufferCreateReady(NULL,block,_format,1,1,&timing,1,&size,&sample);
    __block OSStatus result=noErr;
    __block CVPixelBufferRef made=NULL;
    // Not asynchronous, so it is there when this returns.
    if (!status) status=VTDecompressionSessionDecodeFrameWithOutputHandler(_session,sample,out ? 0 : kVTDecodeFrame_DoNotOutputFrame,NULL,
        ^(OSStatus state,VTDecodeInfoFlags,CVImageBufferRef image,CMTime,CMTime) {
            result=state;
            if (image && !made) made=CVPixelBufferRetain(image);
        });
    if (sample) CFRelease(sample);
    if (block) CFRelease(block);
    if (made && out) *out=std::shared_ptr<__CVBuffer>(made,[](CVPixelBufferRef b) { CVPixelBufferRelease(b); });
    else if (made) CVPixelBufferRelease(made);
    return status ?: result;
}
@end
