#import "PPSound.h"
#import "PPSoundPlaces.h"
#import <MediaToolbox/MediaToolbox.h>
#import <objc/runtime.h>
#include <algorithm>
#include <atomic>
#include <map>
#include <memory>
#include <mutex>

using shape::Place;

shape::Look PPShape(PPSoundLook look) {
    shape::Look all;
    all.voices=look.voices; all.night=look.night; all.level=look.level; all.bass=look.bass; all.stereo=look.stereo;
    all.boost=MAX(1.f,look.boost);
    return all;
}

static std::mutex guard;                        // for look and the lines
static shape::Look wanted;
static std::atomic<bool> spatial{true};

@implementation PPEar { std::shared_ptr<ear::Memory> memory; }
+ (void)initialize {
    if (self!=PPEar.class) return;
    NSURL *file=[NSBundle.mainBundle URLForResource:@"Speech" withExtension:@"bin"];
    NSData *data=file ? [NSData dataWithContentsOfURL:file] : nil;
    ear::theNet()=ear::SpeechNet::made(data.bytes,data.length);
}
- (instancetype)init {
    if ((self=[super init])) memory=std::make_shared<ear::Memory>();
    return self;
}
- (NSData *)levels {
    const std::vector<float> all=memory->all();
    return [NSData dataWithBytes:all.data() length:all.size()*sizeof(float)];
}
- (NSData *)voices {
    const std::vector<float> all=memory->spoken();
    return [NSData dataWithBytes:all.data() length:all.size()*sizeof(float)];
}
std::shared_ptr<ear::Memory> PPMemory(PPEar *ear) { return ear->memory; }
@end

static Place Named(AudioChannelLabel label) {
    switch (label) {
        case kAudioChannelLabel_Left: case kAudioChannelLabel_LeftWide: return Place::Left;
        case kAudioChannelLabel_Right: case kAudioChannelLabel_RightWide: return Place::Right;
        case kAudioChannelLabel_Center: case kAudioChannelLabel_Mono: return Place::Centre;
        case kAudioChannelLabel_LFEScreen: case kAudioChannelLabel_LFE2: return Place::Low;
        case kAudioChannelLabel_LeftSurround: case kAudioChannelLabel_LeftSurroundDirect: case kAudioChannelLabel_RearSurroundLeft: return Place::LeftBack;
        case kAudioChannelLabel_RightSurround: case kAudioChannelLabel_RightSurroundDirect: case kAudioChannelLabel_RearSurroundRight: return Place::RightBack;
        case kAudioChannelLabel_CenterSurround: return Place::Back;
        default: return Place::Other;
    }
}

shape::Places PPPlaces(const AudioChannelLayout *layout,size_t size,int channels) {
    const shape::Places usual=shape::places(channels);
    if (!layout || size<offsetof(AudioChannelLayout,mChannelDescriptions)) return usual;
    std::vector<uint8_t> room;
    const AudioChannelLayoutTag tag=layout->mChannelLayoutTag;
    if (tag!=kAudioChannelLayoutTag_UseChannelDescriptions) {
        const bool bits=tag==kAudioChannelLayoutTag_UseChannelBitmap;
        const UInt32 map=layout->mChannelBitmap;
        const AudioFormatPropertyID what=bits ? kAudioFormatProperty_ChannelLayoutForBitmap : kAudioFormatProperty_ChannelLayoutForTag;
        const void *given=bits ? (const void *)&map : (const void *)&tag;
        UInt32 bytes=0;
        if (AudioFormatGetPropertyInfo(what,sizeof(UInt32),given,&bytes) || bytes<sizeof(AudioChannelLayout)) return usual;
        room.resize(bytes);
        if (AudioFormatGetProperty(what,sizeof(UInt32),given,&bytes,room.data())) return usual;
        layout=(const AudioChannelLayout *)room.data(); size=bytes;
    }
    const size_t count=layout->mNumberChannelDescriptions;
    if (count!=(size_t)channels || size<offsetof(AudioChannelLayout,mChannelDescriptions)+count*sizeof(AudioChannelDescription)) return usual;
    shape::Places places;
    for (size_t i=0;i<count;i++) places.push_back(Named(layout->mChannelDescriptions[i].mChannelLabel));
    return places;
}

static shape::Places PlacesIn(CMAudioFormatDescriptionRef format,int channels) {
    size_t size=0;
    const AudioChannelLayout *layout=format ? CMAudioFormatDescriptionGetChannelLayout(format,&size) : NULL;
    return PPPlaces(layout,size,channels);
}

#pragma mark - mpv

namespace {
struct Line {
    std::mutex busy;
    std::unique_ptr<shape::Live> live;
    std::unique_ptr<ear::Ear> ear;
    std::vector<float> in, out;
    CMTime next=kCMTimeInvalid;
    CMAudioFormatDescriptionRef came=NULL, whole=NULL, pair=NULL;     // as it came, and the two ways it leaves
    ~Line() { forget(); }
    void forget() { for (auto *f : {&came,&whole,&pair}) { if (*f) CFRelease(*f); *f=NULL; } }
};
}
static std::map<const void *,std::shared_ptr<Line>> lines;

namespace {
// Which moment of the film was heard at which time of mpv's output.
struct Mark { std::shared_ptr<ear::Memory> memory; const void *output=NULL; double film=0, clock=0, speed=1; };
}
static Mark mark;
static __weak AVSampleBufferAudioRenderer *latest;

static CMAudioFormatDescriptionRef Floats(double rate,int channels,const AudioChannelLayout *layout,size_t size) {
    AudioStreamBasicDescription d={rate,kAudioFormatLinearPCM,kAudioFormatFlagsNativeFloatPacked,(UInt32)channels*4,1,(UInt32)channels*4,(UInt32)channels,32,0};
    CMAudioFormatDescriptionRef made=NULL;
    CMAudioFormatDescriptionCreate(NULL,&d,layout ? size : 0,layout,0,NULL,NULL,&made);
    return made;
}

// Reads whole or fractional samples, all channels of a moment together. False for anything else.
static bool Read(CMSampleBufferRef sample,const AudioStreamBasicDescription &d,size_t frames,std::vector<float> &to) {
    const size_t count=frames*d.mChannelsPerFrame, wide=d.mBitsPerChannel/8, bytes=count*wide;
    const bool fraction=d.mFormatFlags&kAudioFormatFlagIsFloat, whole=d.mFormatFlags&kAudioFormatFlagIsSignedInteger;
    if (d.mFormatID!=kAudioFormatLinearPCM || (d.mFormatFlags&(kAudioFormatFlagIsNonInterleaved|kAudioFormatFlagIsBigEndian)) ||
        d.mBytesPerFrame!=d.mChannelsPerFrame*wide || !((fraction && wide==4) || (whole && (wide==2 || wide==4)))) return false;
    CMBlockBufferRef block=CMSampleBufferGetDataBuffer(sample);
    if (!block || CMBlockBufferGetDataLength(block)<bytes) return false;
    to.resize(count);
    if (fraction) return !CMBlockBufferCopyDataBytes(block,0,bytes,to.data());
    std::vector<uint8_t> raw(bytes);
    if (CMBlockBufferCopyDataBytes(block,0,bytes,raw.data())) return false;
    if (wide==2) { const auto *p=(const int16_t *)raw.data(); for (size_t i=0;i<count;i++) to[i]=p[i]/32768.f; }
    else { const auto *p=(const int32_t *)raw.data(); for (size_t i=0;i<count;i++) to[i]=(float)(p[i]/2147483648.); }
    return true;
}

// Answers 1 when replaced should be played instead, which is NULL when there is nothing to play yet.
int PPShapeSample(const void *renderer,void *given,void **replaced) {
    std::shared_ptr<Line> line;
    shape::Look look;
    Mark heard;
    {
        std::lock_guard<std::mutex> hold(guard);
        look=wanted;
        // The output of the film before may still be closing.
        if (mark.output==renderer) { if (given) heard=mark; else mark={}; }
        auto found=lines.find(renderer);
        if (found!=lines.end()) line=found->second;
        else if (given) {
            // Outputs come and go with the film. Two are there at once only while one takes over.
            if (lines.size()>=4) lines.clear();
            line=lines[renderer]=std::make_shared<Line>();
        }
    }
    *replaced=NULL;
    if (!line) return 0;
    std::lock_guard<std::mutex> hold(line->busy);
    if (!given) { if (line->live) line->live->reset(); line->next=kCMTimeInvalid; return 0; }
    CMSampleBufferRef sample=(CMSampleBufferRef)given;
    CMAudioFormatDescriptionRef format=CMSampleBufferGetFormatDescription(sample);
    const AudioStreamBasicDescription *d=format ? CMAudioFormatDescriptionGetStreamBasicDescription(format) : NULL;
    const size_t frames=(size_t)CMSampleBufferGetNumSamples(sample);
    if (!d || !frames || d->mChannelsPerFrame<1 || d->mChannelsPerFrame>32 || d->mSampleRate<8000) return 0;
    const int channels=(int)d->mChannelsPerFrame, rate=(int)llround(d->mSampleRate);
    if (!line->came || !CMFormatDescriptionEqual(line->came,format)) {
        line->forget();
        line->came=(CMAudioFormatDescriptionRef)CFRetain(format);
        line->live=std::make_unique<shape::Live>(rate,PlacesIn(format,channels));
        line->ear=std::make_unique<ear::Ear>(rate,PlacesIn(format,channels));
        size_t size=0;
        const AudioChannelLayout *layout=CMAudioFormatDescriptionGetChannelLayout(format,&size);
        line->whole=Floats(rate,channels,layout,size);
        AudioChannelLayout stereo={kAudioChannelLayoutTag_Stereo};
        line->pair=Floats(rate,2,&stereo,sizeof stereo);
        line->next=kCMTimeInvalid;
    }
    if (!Read(sample,*d,frames,line->in)) return 0;
    const CMTime at=CMSampleBufferGetPresentationTimeStamp(sample);
    if (heard.memory) line->ear->hear(line->in.data(),frames,heard.film+(CMTimeGetSeconds(at)-heard.clock)*heard.speed,(double)frames/rate*heard.speed,*heard.memory);
    // A hole means playback jumped without saying so.
    if (CMTIME_IS_VALID(line->next) && fabs(CMTimeGetSeconds(CMTimeSubtract(at,line->next)))>.02) line->live->reset();
    line->next=CMTimeAdd(at,CMTimeMake((int64_t)frames,rate));
    int begins=0;
    if (!line->live->feed(line->in.data(),frames,look,line->out,begins)) return 0;
    const int wide=line->live->channels();
    const size_t bytes=line->out.size()*4, count=line->out.size()/(size_t)wide;
    if (!count) return 1;
    CMAudioFormatDescriptionRef leaves=wide==channels ? line->whole : line->pair;
    CMBlockBufferRef block=NULL;
    CMSampleBufferRef made=NULL;
    if (leaves && !CMBlockBufferCreateWithMemoryBlock(NULL,NULL,bytes,NULL,NULL,0,bytes,kCMBlockBufferAssureMemoryNowFlag,&block) &&
        !CMBlockBufferReplaceDataBytes(line->out.data(),block,0,bytes))
        CMAudioSampleBufferCreateReadyWithPacketDescriptions(NULL,block,leaves,(CMItemCount)count,CMTimeAdd(at,CMTimeMake(begins,rate)),NULL,&made);
    if (block) CFRelease(block);
    if (!made) return 0;
    *replaced=made;
    return 1;
}

#pragma mark - Apple's player

namespace {
struct Tap {
    shape::Places places;
    std::unique_ptr<shape::Live> live;
    std::unique_ptr<ear::Ear> ear;
    std::shared_ptr<ear::Memory> memory;
    std::vector<float> in, out;
    bool planar=true, usable=false;
    double next=-1;
};
}
static void TapInit(MTAudioProcessingTapRef,void *given,void **storage) { *storage=given; }
static void TapFinalize(MTAudioProcessingTapRef tap) { delete (Tap *)MTAudioProcessingTapGetStorage(tap); }
static void TapPrepare(MTAudioProcessingTapRef tap,CMItemCount most,const AudioStreamBasicDescription *d) {
    Tap *t=(Tap *)MTAudioProcessingTapGetStorage(tap);
    t->usable=d->mFormatID==kAudioFormatLinearPCM && (d->mFormatFlags&kAudioFormatFlagIsFloat) && d->mBitsPerChannel==32 && d->mChannelsPerFrame>0 && d->mChannelsPerFrame<=32;
    if (!t->usable) return;
    t->planar=d->mFormatFlags&kAudioFormatFlagIsNonInterleaved;
    if (t->places.size()!=d->mChannelsPerFrame) t->places=shape::places((int)d->mChannelsPerFrame);
    t->live=std::make_unique<shape::Live>((int)llround(d->mSampleRate),t->places,true);
    t->ear=std::make_unique<ear::Ear>((int)llround(d->mSampleRate),t->places);
    t->in.reserve((size_t)most*t->places.size()); t->out.reserve((size_t)most*t->places.size());
    t->next=-1;
}
static void TapUnprepare(MTAudioProcessingTapRef tap) { ((Tap *)MTAudioProcessingTapGetStorage(tap))->live.reset(); }
static void TapProcess(MTAudioProcessingTapRef tap,CMItemCount frames,MTAudioProcessingTapFlags,AudioBufferList *list,CMItemCount *got,MTAudioProcessingTapFlags *flags) {
    Tap *t=(Tap *)MTAudioProcessingTapGetStorage(tap);
    CMTimeRange range=kCMTimeRangeInvalid;
    if (MTAudioProcessingTapGetSourceAudio(tap,frames,list,flags,&range,got) || !t->usable || !t->live || *got<=0) return;
    const size_t count=(size_t)*got, wide=t->places.size();
    if (t->planar ? list->mNumberBuffers<wide : list->mNumberBuffers<1) return;
    for (size_t c=0;c<(t->planar ? wide : 1);c++) if (!list->mBuffers[c].mData || list->mBuffers[c].mDataByteSize<count*4*(t->planar ? 1 : wide)) return;
    if (*flags&kMTAudioProcessingTapFlag_StartOfStream) t->live->reset();
    shape::Look look;
    { std::lock_guard<std::mutex> hold(guard); look=wanted; }
    t->in.resize(count*wide);
    if (t->planar) for (size_t c=0;c<wide;c++) { const float *p=(const float *)list->mBuffers[c].mData; for (size_t i=0;i<count;i++) t->in[i*wide+c]=p[i]; }
    else memcpy(t->in.data(),list->mBuffers[0].mData,count*wide*4);
    // A muted film arrives here as nothing at all, which isn't the same as nobody talking.
    const bool isMuted=std::all_of(t->in.begin(),t->in.end(),[](float v) { return v==0; });
    if (t->memory && !isMuted && CMTIMERANGE_IS_VALID(range)) t->ear->hear(t->in.data(),count,CMTimeGetSeconds(range.start),CMTimeGetSeconds(range.duration),*t->memory);
    int begins=0;
    if (!t->live->feed(t->in.data(),count,look,t->out,begins) || t->out.size()!=count*wide) return;
    if (t->planar) for (size_t c=0;c<wide;c++) { float *p=(float *)list->mBuffers[c].mData; for (size_t i=0;i<count;i++) p[i]=t->out[i*wide+c]; }
    else memcpy(list->mBuffers[0].mData,t->out.data(),count*wide*4);
}

#pragma mark - On the way out of mpv

// mpv hands its sound to a renderer of its own making, so this stands between the two. Nothing else in PPlay has one.
static void (*TheirEnqueue)(id,SEL,CMSampleBufferRef);
static void (*TheirFlush)(id,SEL);

static void EnqueueShaped(AVSampleBufferAudioRenderer *renderer,SEL name,CMSampleBufferRef sample) {
    const AVAudioSpatializationFormats formats=spatial.load() ? AVAudioSpatializationFormatMonoStereoAndMultichannel : AVAudioSpatializationFormatMultichannel;
    if (renderer.allowedAudioSpatializationFormats!=formats) renderer.allowedAudioSpatializationFormats=formats;
    if (latest!=renderer) latest=renderer;
    void *replaced=NULL;
    if (!sample || !PPShapeSample((__bridge const void *)renderer,sample,&replaced)) { TheirEnqueue(renderer,name,sample); return; }
    if (!replaced) return;
    TheirEnqueue(renderer,name,(CMSampleBufferRef)replaced);
    CFRelease(replaced);
}
static void FlushShaped(AVSampleBufferAudioRenderer *renderer,SEL name) {
    TheirFlush(renderer,name);
    void *none=NULL;
    PPShapeSample((__bridge const void *)renderer,NULL,&none);
}

@implementation PPSound
+ (PPSoundLook)look {
    std::lock_guard<std::mutex> hold(guard);
    return {wanted.voices,wanted.night,wanted.level,wanted.bass,wanted.stereo,spatial.load(),wanted.boost};
}
+ (void)setLook:(PPSoundLook)look {
    spatial=look.spatial;
    std::lock_guard<std::mutex> hold(guard);
    wanted=PPShape(look);
}
+ (void)connect {
    static dispatch_once_t once;
    dispatch_once(&once,^{
        Method enqueue=class_getInstanceMethod(AVSampleBufferAudioRenderer.class,@selector(enqueueSampleBuffer:));
        Method flush=class_getInstanceMethod(AVSampleBufferAudioRenderer.class,@selector(flush));
        if (!enqueue || !flush) return;
        TheirFlush=(decltype(TheirFlush))method_getImplementation(flush);
        TheirEnqueue=(decltype(TheirEnqueue))method_getImplementation(enqueue);
        method_setImplementation(flush,(IMP)FlushShaped);
        method_setImplementation(enqueue,(IMP)EnqueueShaped);
    });
}
+ (void)forget { std::lock_guard<std::mutex> hold(guard); lines.clear(); mark={}; }
+ (void)stopHearing { std::lock_guard<std::mutex> hold(guard); mark={}; }
+ (void)hearWith:(PPEar *)ear at:(double)seconds speed:(double)speed {
    AVSampleBufferAudioRenderer *renderer=latest;
    if (!renderer || !isfinite(seconds) || !(speed>0)) return;
    const double clock=CMTimeGetSeconds(CMTimebaseGetTime(renderer.timebase));
    if (!isfinite(clock)) return;
    std::lock_guard<std::mutex> hold(guard);
    mark={PPMemory(ear),(__bridge const void *)renderer,seconds,clock,speed};
}

+ (AVAudioMix *)mixForTracks:(NSArray<AVAssetTrack *> *)tracks ear:(PPEar *)ear {
    NSMutableArray *inputs=[NSMutableArray array];
    for (AVAssetTrack *track in tracks) {
        if (![track.mediaType isEqual:AVMediaTypeAudio]) continue;
        auto *own=new Tap;
        if (ear) own->memory=PPMemory(ear);
        CMAudioFormatDescriptionRef format=(__bridge CMAudioFormatDescriptionRef)track.formatDescriptions.firstObject;
        const AudioStreamBasicDescription *d=format ? CMAudioFormatDescriptionGetStreamBasicDescription(format) : NULL;
        if (d) own->places=PlacesIn(format,(int)d->mChannelsPerFrame);
        MTAudioProcessingTapCallbacks calls={kMTAudioProcessingTapCallbacksVersion_0,own,TapInit,TapFinalize,TapPrepare,TapUnprepare,TapProcess};
        MTAudioProcessingTapRef tap=NULL;
        if (MTAudioProcessingTapCreate(NULL,&calls,kMTAudioProcessingTapCreationFlag_PostEffects,&tap) || !tap) { delete own; continue; }
        AVMutableAudioMixInputParameters *input=[AVMutableAudioMixInputParameters audioMixInputParametersWithTrack:track];
        input.audioTapProcessor=tap;
        CFRelease(tap);
        [inputs addObject:input];
    }
    if (!inputs.count) return nil;
    AVMutableAudioMix *mix=[AVMutableAudioMix audioMix];
    mix.inputParameters=inputs;
    return mix;
}
@end
