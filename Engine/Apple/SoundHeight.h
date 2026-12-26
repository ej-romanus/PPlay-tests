#pragma once
// Dolby TrueHD can carry sounds with a place in the room, overhead too. FFmpeg gives only the 7.1 beside them. With
// PPLAY_ATMOS and its decoder, which is a library of its own, they are placed on 7.1 speakers and four overhead, which
// Apple's player takes as uncompressed sound and puts around the listener. Without it, or if anything goes wrong, there
// is the 7.1 as before.
#import <AVFoundation/AVFoundation.h>
#include "Matroska.h"
#include "BridgeCalls.h"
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

namespace sound {
struct Height {
    void *(*open)(void);
    // Samples of twelve channels, or -1 for a damaged packet and -2 when there is nothing but ordinary channels.
    int (*feed)(void *,const uint8_t *,int,const int32_t **);
    int (*late)(const void *);                // how many of them belong before that packet
    int (*rate)(const void *);
    void (*close)(void *);
    bool ok;
    static const Height &get() {
#if PPLAY_ATMOS
        static const Height shared{smpv_atmos_open,smpv_atmos_feed,smpv_atmos_late,smpv_atmos_rate,smpv_atmos_close,true};
#else
        static const Height shared{};
#endif
        return shared;
    }
    struct Close { void operator()(void *p) const { get().close(p); } };
    using Decoder=std::unique_ptr<void,Close>;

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
    static bool possible(const mkv::Track &t) { return t.codec=="A_TRUEHD" && !t.packed && get().ok && accepted(); }
};

// Feeds the track's first packets until it is known whether there is height.
class HeightProbe {
    Height::Decoder decoder;
    int fed=0;
public:
    int found=0;                              // 1 there is, -1 there isn't, 0 not yet
    void feed(const mkv::Track &t,const mkv::Bytes &packet) {
        const auto &h=Height::get();
        if (found) return;
        if (!decoder) { if (!Height::possible(t)) { found=-1; return; } decoder.reset(h.open()); }
        if (!decoder) { found=-1; return; }
        const int32_t *samples=nullptr;
        const int got=h.feed(decoder.get(),(const uint8_t *)packet.data(),(int)packet.size(),&samples);
        if (got==-2 || (got<=0 && ++fed>600)) found=-1;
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
        if (t.raised && !flat) tall.reset(Height::get().open());
        if (!tall) usual();
    }
    bool ok() const { return tall || plain; }
    bool flat() const { return t.raised && !tall; }
    int decode(const mkv::Bytes &packet,const int32_t **samples) {
        late=0;
        if (tall) {
            const auto &h=Height::get();
            const int got=h.feed(tall.get(),(const uint8_t *)packet.data(),(int)packet.size(),samples);
            if (got>0) { none=0; late=h.late(tall.get()); return got; }
            // It starts within a fifth of a second of any place.
            if (++none<400) return got<0 ? -1 : 0;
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
