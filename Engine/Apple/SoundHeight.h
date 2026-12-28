#pragma once
// Dolby TrueHD can carry sounds with a place in the room, overhead too, and DTS:X has four speakers overhead. FFmpeg gives
// only the 7.1 beside them. With PPLAY_ATMOS and PPLAY_DTSX and their decoders, which are libraries of their own, they
// come out as 7.1 speakers and four overhead, which Apple's player takes as uncompressed sound and puts around the
// listener. Without them, or if anything goes wrong, there is the 7.1 as before.
#import <AVFoundation/AVFoundation.h>
#include "Matroska.h"
#include "BridgeCalls.h"
#include "DTSHeight.h"
#include <memory>

#ifndef PPLAY_ATMOS
#define PPLAY_ATMOS 0
#endif
#if PPLAY_ATMOS
extern "C" {
void *smpv_atmos_open(void);
int smpv_atmos_feed(void *,const uint8_t *,int,const int32_t **);
int smpv_atmos_late(const void *);
int smpv_atmos_rate(const void *);
void smpv_atmos_close(void *);
}
#endif

#ifndef PPLAY_DTSX
#define PPLAY_DTSX 0
#endif
#if PPLAY_DTSX
extern "C" {
void *smpv_dtsx_open(int);
int smpv_dtsx_feed(void *,const uint8_t *,int,const int32_t **);
int smpv_dtsx_rate(const void *);
void smpv_dtsx_close(void *);
}
#endif

namespace sound {
struct Height {
    void *(*open)(bool);                      // whether the track is known to have height
    // Samples of twelve channels, or -1 for a damaged packet and -2 when there is nothing but ordinary channels.
    int (*feed)(void *,const uint8_t *,int,const int32_t **);
    int (*late)(const void *);                // how many of them belong before that packet
    int (*rate)(const void *);
    void (*close)(void *);
    int start;                                // packets until it is known what is in there, at most
    int patience;                             // packets in a row without any sound before it is given up
    static bool isDTS(const mkv::Track &t) { return t.codec.rfind("A_DTS",0)==0; }
    static const Height *of(const mkv::Track &t) {
#if PPLAY_ATMOS
        static const Height atmos{[](bool) { return smpv_atmos_open(); },smpv_atmos_feed,smpv_atmos_late,smpv_atmos_rate,smpv_atmos_close,200,400};
        if (t.codec=="A_TRUEHD") return &atmos;
#endif
#if PPLAY_DTSX
        static const Height dtsx{[](bool sure) { return smpv_dtsx_open(sure); },smpv_dtsx_feed,[](const void *) { return 0; },smpv_dtsx_rate,smpv_dtsx_close,12,40};
        if (isDTS(t)) return &dtsx;
#endif
        return nullptr;
    }
    struct Close {
        const Height *with=nullptr;
        void operator()(void *p) const { with->close(p); }
    };
    using Decoder=std::unique_ptr<void,Close>;
    Decoder decoder(bool sure) const { return Decoder(open(sure),Close{this}); }

    // Not every system takes sound stored this way, and one says yes and then plays silence. So a moment of it is
    // tried first, once.
    static bool accepted() {
        static const bool works=[] {
            constexpr int kCount=2048;
            mkv::Track t; t.type=2; t.number=1;
            mkv::describeHeight(t,48000);
            mkv::Bytes data;
            for (int i=0;i<kCount;i++) for (unsigned c=0;c<t.outChannels;c++) { const int v=(int)(c+1)*200000+i; data+=(char)v; data+=(char)(v>>8); data+=(char)(v>>16); }
            std::vector<mkv::Frame> frames{{0,data.size(),0,true,0}};
            const mkv::Bytes file=mkv::initSegment({&t})+mkv::fragment(1,(const uint8_t *)data.data(),1e6,{{&t,&frames}});
            bool same=false;
            @autoreleasepool {
                NSURL *url=[NSURL fileURLWithPath:[NSTemporaryDirectory() stringByAppendingPathComponent:[NSUUID.UUID.UUIDString stringByAppendingString:@".mp4"]]];
                if (![[NSData dataWithBytes:file.data() length:file.size()] writeToURL:url atomically:NO]) return false;
                AVURLAsset *asset=[AVURLAsset URLAssetWithURL:url options:nil];
                AVAssetTrack *track=[asset tracksWithMediaType:AVMediaTypeAudio].firstObject;
                CMFormatDescriptionRef said=(__bridge CMFormatDescriptionRef)track.formatDescriptions.firstObject;
                size_t size=0;
                const AudioChannelLayout *layout=said ? CMAudioFormatDescriptionGetChannelLayout(said,&size) : nullptr;
                AVAssetReader *reader=track.playable && layout && layout->mChannelLayoutTag==kAudioChannelLayoutTag_Atmos_7_1_4 ? [AVAssetReader assetReaderWithAsset:asset error:nil] : nil;
                if (reader) {
                    AVAssetReaderTrackOutput *out=[AVAssetReaderTrackOutput assetReaderTrackOutputWithTrack:track outputSettings:@{AVFormatIDKey:@(kAudioFormatLinearPCM),
                        AVLinearPCMBitDepthKey:@32,AVLinearPCMIsFloatKey:@NO,AVLinearPCMIsBigEndianKey:@NO,AVLinearPCMIsNonInterleaved:@NO}];
                    [reader addOutput:out];
                    size_t at=0;
                    if ([reader startReading]) for (same=true;CMSampleBufferRef b=[out copyNextSampleBuffer];CFRelease(b)) {
                        CMBlockBufferRef block=CMSampleBufferGetDataBuffer(b);
                        std::vector<int32_t> v(block ? CMBlockBufferGetDataLength(block)/4 : 0);
                        if (!v.empty()) CMBlockBufferCopyDataBytes(block,0,v.size()*4,v.data());
                        for (int32_t each : v) { same&=each==((int)(at%t.outChannels+1)*200000+(int)(at/t.outChannels))*256; at++; }
                    }
                    same&=at==(size_t)kCount*t.outChannels;
                }
                [NSFileManager.defaultManager removeItemAtURL:url error:nil];
            }
            return same;
        }();
        return works;
    }
    // Most DTS has no height, and that is quick to see. So the moment above is only spent on it once there is some.
    static bool possible(const mkv::Track &t) { return !t.packed && of(t) && (isDTS(t) || accepted()); }
};

// Feeds the track's first packets until it is known whether there is height.
class HeightProbe {
    Height::Decoder decoder;
    int fed=0;
public:
    int found=0;                              // 1 there is, -1 there isn't, 0 not yet
    void feed(const mkv::Track &t,const mkv::Bytes &packet) {
        if (found) return;
        const auto *data=(const uint8_t *)packet.data();
        if (!decoder) {
            if (!Height::possible(t)) { found=-1; return; }
            if (Height::isDTS(t)) {
                if (!dts::raised(data,packet.size())) { if (++fed>=Height::of(t)->start) found=-1; return; }
                if (!Height::accepted()) { found=-1; return; }
            }
            decoder=Height::of(t)->decoder(false);
            fed=0;
        }
        if (!decoder) { found=-1; return; }
        const Height &h=*Height::of(t);
        const int32_t *samples=nullptr;
        const int got=h.feed(decoder.get(),data,(int)packet.size(),&samples);
        if (got==-2 || (got<=0 && ++fed>3*h.start)) found=-1;
        else if (got>0) found=h.rate(decoder.get())==48000 ? 1 : -1;
        if (found) decoder.reset();
    }
};

// Decodes a track, with its height if it has any.
class Source {
    struct Free { void operator()(smpv_sound *s) const { MediaBridge::get().sound_close(s); } };
    const mkv::Track &t;
    const int rate, channels;
    std::unique_ptr<smpv_sound,Free> plain;
    Height::Decoder tall;
    int none=0;                               // packets in a row that gave nothing
    std::vector<int32_t> wide;
    void usual() {
        const auto &m=MediaBridge::get();
        plain.reset(m.sound_open(t.codec.c_str(),(const uint8_t *)t.priv.data(),(int)t.priv.size(),(int)llround(t.rate),(int)t.channels,(int)t.bits));
        if (plain) m.sound_want(plain.get(),rate,t.raised ? 8 : channels);
    }
public:
    int late=0;                               // samples of the last ones that belong before their packet
    // flat: the height has failed before.
    Source(const mkv::Track &track,int rate,int channels,bool flat) : t(track), rate(rate), channels(channels) {
        if (t.raised && !flat && Height::of(t)) tall=Height::of(t)->decoder(true);
        if (!tall) usual();
    }
    bool ok() const { return tall || plain; }
    bool flat() const { return t.raised && !tall; }
    int decode(const mkv::Bytes &packet,const int32_t **samples) {
        late=0;
        if (tall) {
            const Height &h=*Height::of(t);
            const int got=h.feed(tall.get(),(const uint8_t *)packet.data(),(int)packet.size(),samples);
            if (got>0) { none=0; late=h.late(tall.get()); return got; }
            // TrueHD starts within a fifth of a second of any place, and DTS at once.
            if (++none<h.patience) return got<0 ? -1 : 0;
            tall.reset();
            usual();
        }
        if (!plain) return -1;
        const int got=MediaBridge::get().sound_decode(plain.get(),(const uint8_t *)packet.data(),(int)packet.size(),samples);
        if (!t.raised || got<=0) return got;
        // The same places, with nothing overhead. FLAC has the rear pair before the side one.
        static const int from[]={0,1,2,3,6,7,4,5};
        wide.assign((size_t)got*(size_t)channels,0);
        for (int i=0;i<got;i++) for (int c=0;c<8;c++) wide[(size_t)(i*channels+c)]=(*samples)[i*8+from[c]];
        *samples=wide.data();
        return got;
    }
};
}
