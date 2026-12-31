#pragma once
// Turns sound Apple can't play into FLAC, a piece of the film at a time. Every sample is kept. Sound with height stays
// uncompressed, because FLAC has no room for it.
// With sound options on, any sound goes through here, because Apple's player lets nobody else at it.
#include "Matroska.h"
#include "BridgeCalls.h"
#include "SoundHeight.h"
#include "SoundShape.h"
#include <deque>
#include <memory>

namespace sound {
constexpr int kBlock=1024;                    // samples in each FLAC frame
struct Packet { size_t at,size; int64_t tick; bool follows=false; };   // follows: the file only says when the one before starts
// What the next piece needs so that the two join without a click.
struct Tail {
    int64_t next=0;                           // where the sound after this piece begins
    std::vector<int32_t> rest;                // decoded, but not enough for another block
    std::vector<std::pair<int64_t,mkv::Bytes>> packets;   // the last few, to get a new decoder going
    bool flat=false;                          // the height could not be decoded
    // With sound options on: how they stand, and what they made that is not enough for another block.
    std::shared_ptr<const shape::Shaper> shaper;
    std::vector<int32_t> made;
    int64_t madeFrom=0, dropped=0;
    std::vector<int32_t> primes;              // the last blocks, for AAC, where each one leans on those before
};
// The sound options for a track. The decoder gives this many channels, which can be more than come out.
struct Voice {
    shape::Look look;
    double delay=0;                           // seconds later than in the film
    int channels=2;
    const shape::Shaper *known=nullptr;       // for how loud the film is, from another part of it
};
struct Converted {
    std::vector<mkv::Frame> frames;           // places in data
    mkv::Bytes data;
    int decoded=0, damaged=0;                 // packets
};

struct Free {
    void operator()(smpv_sound *s) const { MediaBridge::get().sound_close(s); }
    void operator()(smpv_flac *f) const { MediaBridge::get().flac_close(f); }
    void operator()(smpv_aac *a) const { MediaBridge::get().aac_close(a); }
};

// Feeds the track's first packets, one at a time, until it is known what comes out.
class Probe {
    std::unique_ptr<smpv_sound,Free> decoder;
    int fed=0;
public:
    static bool possible(const mkv::Track &t) { return !t.packed && t.type==2; }
    // Goes by what the file says about a track, when its sound begins too late to look at.
    static void guess(mkv::Track &t) {
        const auto &m=MediaBridge::get();
        if (!possible(t) || t.rate<8000 || t.rate>192000 || !t.channels || t.channels>8) return;
        std::unique_ptr<smpv_sound,Free> decoder(m.sound_open(t.codec.c_str(),(const uint8_t *)t.priv.data(),(int)t.priv.size(),(int)llround(t.rate),(int)t.channels,(int)t.bits));
        if (decoder) describe(t,(int)llround(t.rate),(int)t.channels,24);
    }
    static bool describe(mkv::Track &t,int rate,int channels,int bits) {
        const auto &m=MediaBridge::get();
        std::unique_ptr<smpv_flac,Free> encoder(m.flac_open(rate,channels,bits,kBlock));
        if (!encoder) return false;
        t.outBits=(unsigned)bits; t.outChannels=(unsigned)channels;
        mkv::describeConverted(t,(unsigned)rate,(unsigned)channels,kBlock,m.flac_info(encoder.get()));
        return true;
    }
    // As AAC in stereo. t says how the sound is stored otherwise, which has a rate and channels already.
    static bool describeSmall(mkv::Track &t) {
        const auto &m=MediaBridge::get();
        // Films with another rate are rare, and there are televisions that only know these two.
        const int rate=t.timescale%11025 ? 48000 : 44100, channels=(int)std::min(t.outChannels,2u);
        std::unique_ptr<smpv_aac,Free> encoder(m.aac_open(rate,channels));
        if (!encoder) return false;
        const uint8_t *setup=nullptr;
        const int size=m.aac_setup(encoder.get(),&setup);
        mkv::Track made;                      // t itself goes on saying how the film has it
        made.codec="A_AAC"; made.priv=mkv::bytes(setup,(size_t)size); made.channels=2;
        if (!mkv::prepareAudio(made,nullptr,0)) return false;
        t.entry=made.entry; t.codecString=made.codecString; t.channelLabel=made.channelLabel; t.timescale=made.timescale; t.frameSamples=made.frameSamples;
        t.outChannels=(unsigned)channels; t.outBits=24; t.converted=t.small=true; t.raised=false;
        return true;
    }
    // 1 once the track is described, 0 to go on, -1 if it can't be converted.
    int feed(mkv::Track &t,const mkv::Bytes &packet) {
        const auto &m=MediaBridge::get();
        if (!decoder) decoder.reset(m.sound_open(t.codec.c_str(),(const uint8_t *)t.priv.data(),(int)t.priv.size(),(int)llround(t.rate),(int)t.channels,(int)t.bits));
        if (!decoder) return -1;
        const int32_t *samples=nullptr;
        if (m.sound_decode(decoder.get(),(const uint8_t *)packet.data(),(int)packet.size(),&samples)<=0) return ++fed>400 ? -1 : 0;
        return describe(t,m.sound_rate(decoder.get()),m.sound_channels(decoder.get()),m.sound_bits(decoder.get())) ? 1 : -1;
    }
};

static const int64_t kLongestQuiet=70;        // seconds

// Converts one piece of a film, as its packets arrive.
class Converter {
    const mkv::Track &t;
    const double scale;                       // nanoseconds per tick
    const int rate, channels, wide;           // decoded and stored channels
    const double shift;                       // nanoseconds
    Source source;
    std::unique_ptr<smpv_flac,Free> encoder;
    std::unique_ptr<smpv_aac,Free> small;
    std::vector<int32_t> primes;              // of the piece before, and then of this one
    bool primed=false;
    int64_t least=0;                          // no AAC from before this belongs here
    // Until an encoder does the same as one that never stopped. With 16 some seams still had more noise than what is around them.
    static constexpr size_t kPrimes=32;
    std::vector<int32_t> held;                // starts at from, always the start of a block
    int64_t from=0, next=0, begins=0;
    bool going=false, any=false;
    std::deque<std::pair<int64_t,mkv::Bytes>> recent;
    // What the options do comes out a little late, so it has a place of its own.
    std::optional<shape::Shaper> shaper;
    std::vector<int32_t> made;
    std::vector<float> plain, shaped;
    int64_t madeFrom=0, dropped=0;
    bool making=false;
    int64_t end() const { return from+(int64_t)held.size()/channels; }
    void keepPrimes() { if (const size_t most=kPrimes*(size_t)kBlock*(size_t)wide; primes.size()>most) primes.erase(primes.begin(),primes.end()-(long)most); }
    bool store(std::vector<int32_t> &samples,int64_t &at,Converted &out) {
        const size_t block=(size_t)kBlock*(size_t)wide;
        size_t used=0;
        // AAC comes out two blocks after it went in, so a piece starts with the last two of the one before. A new encoder first gets those that the
        // last one had, or it would choose differently at the seam.
        if (small && !primed && samples.size()>=block) {
            primed=true;
            least=primes.empty() ? at : at-2*kBlock;
            for (size_t i=0;i<primes.size();i+=block) {
                int64_t where=at-(int64_t)((primes.size()-i)/(size_t)wide);
                const uint8_t *unused=nullptr;
                if (MediaBridge::get().aac_encode(small.get(),primes.data()+i,&where,&unused)<0) return false;
            }
        }
        for (;samples.size()-used>=block;used+=block,at+=kBlock) {
            if (t.raised) {
                out.frames.push_back({out.data.size(),block*3,0,true,at});
                for (size_t i=used;i<used+block;i++) { const int32_t v=samples[i]; const char three[]={(char)(v>>8),(char)(v>>16),(char)(v>>24)}; out.data.append(three,3); }
                continue;
            }
            const uint8_t *data=nullptr;
            if (small) {
                primes.insert(primes.end(),samples.begin()+(long)used,samples.begin()+(long)(used+block));
                if (primes.size()>=2*kPrimes*block) keepPrimes();
                int64_t where=at;
                const int size=MediaBridge::get().aac_encode(small.get(),samples.data()+used,&where,&data);
                if (size<0) return false;
                if (!size || where<least) continue;
                out.frames.push_back({out.data.size(),(size_t)size,0,true,where});
                out.data.append((const char *)data,(size_t)size);
                continue;
            }
            const int size=MediaBridge::get().flac_encode(encoder.get(),samples.data()+used,&data);
            if (size<=0) return false;
            out.frames.push_back({out.data.size(),(size_t)size,0,true,at});
            out.data.append((const char *)data,(size_t)size);
        }
        samples.erase(samples.begin(),samples.begin()+(long)used);
        return true;
    }
    bool emit(Converted &out) {
        if (!shaper) return store(held,from,out);
        if (!making) { madeFrom=from; dropped=0; making=true; }
        const size_t frames=held.size()/(size_t)channels;
        plain.resize(held.size());
        for (size_t i=0;i<held.size();i++) plain[i]=(float)(held[i]/2147483648.);
        shaped.clear();
        shaper->run(plain.data(),frames,shaped);
        held.clear();
        from+=(int64_t)frames;
        // The first ones are from before there was any sound.
        const size_t skip=(size_t)std::min<int64_t>((int64_t)frames,shaper->behind()-dropped);
        dropped+=(int64_t)skip;
        for (size_t i=skip*(size_t)wide;i<shaped.size();i++)
            made.push_back((int32_t)(std::clamp<long long>(llround(shaped[i]*8388608.),-8388608,8388607)*256));
        return store(made,madeFrom,out);
    }
    // Players lose their place over a hole, so there is silence instead.
    bool quiet(int64_t to,Converted &out) {
        while (end()<to) {
            held.resize(held.size()+(size_t)std::min<int64_t>(to-end(),rate)*(size_t)channels,0);
            if (!emit(out)) return false;
        }
        return true;
    }
public:
    // before is what the piece ahead of this one left, if it was converted. start is where this one is in the film, in seconds.
    Converter(const mkv::Track &track,double scale,double start,const Tail *before,const Voice *voice=nullptr)
        : t(track), scale(scale), rate((int)track.timescale), channels(voice ? voice->channels : (int)track.outChannels), wide((int)track.outChannels),
          shift((voice ? voice->delay*1e9 : 0)-(double)track.delay), source(track,rate,channels,before && before->flat) {
        if (t.small) small.reset(MediaBridge::get().aac_open(rate,wide));
        else if (!t.raised) encoder.reset(MediaBridge::get().flac_open(rate,wide,(int)t.outBits,kBlock));
        if (!ok()) return;
        begins=(int64_t)(start*rate);
        if (before) primes=before->primes;
        if (voice) {
            if (before && before->shaper) {
                shaper=*before->shaper; made=before->made; madeFrom=before->madeFrom; dropped=before->dropped; making=true;
            } else {
                shaper.emplace(voice->look,rate,shape::places(channels));
                if (voice->known) shaper->learn(*voice->known);
            }
        }
        if (!before) return;
        const int32_t *samples=nullptr;
        for (auto &p : before->packets) { source.decode(p.second,&samples); recent.push_back(p); }
        held=before->rest; next=before->next; from=next-(int64_t)held.size()/channels; going=true;
    }
    bool ok() const { return source.ok() && (encoder || small || t.raised) && (!shaper || shaper->channels()==wide); }
    bool feed(const uint8_t *bytes,const Packet *packets,size_t count,Converted &out) {
        const int64_t slack=rate/50;          // whole milliseconds are all the file says, and encoders jitter
        for (size_t i=0;i<count;i++) {
            const Packet &p=packets[i];
            any=true;
            recent.push_back({p.tick,t.strip+mkv::bytes(bytes+p.at,p.size)});
            // A new decoder needs a moment before what it gives is exact. TrueHD can start about ten times a second.
            while (recent.front().first<p.tick-(int64_t)(3e8/scale)) recent.pop_front();
            const int32_t *samples=nullptr;
            const int got=source.decode(recent.back().second,&samples);
            if (got<0) { out.damaged++; continue; }
            if (!got) continue;
            out.decoded++;
            // The first ones can have waited for a few packets. They begin where the first of those does.
            const size_t back=source.late ? std::min(recent.size()-1,(size_t)source.late/(size_t)std::max(1,got-source.late)) : 0;
            int64_t said=p.follows && going && !back ? next : (int64_t)llround((recent[recent.size()-1-back].first*scale+shift)*rate/1e9);
            // Further ahead than a piece can last, the time is wrong, and that much silence could fill the memory.
            if (said-(going ? next : begins)>rate*kLongestQuiet) { if (!going) continue; said=next; }
            if (!going || source.late || std::abs(said-next)>slack) {
                next=said;
                if (!going) from=std::max<int64_t>(0,std::min(said,begins))/kBlock*kBlock;
                going=true;
                if (!quiet(said,out)) return false;
            }
            const int64_t skip=std::min<int64_t>(got,std::max<int64_t>(0,end()-next));   // before the film, or already there
            next+=got;
            held.insert(held.end(),samples+skip*channels,samples+(int64_t)got*channels);
            if (held.size()>(size_t)rate*(size_t)channels/4 && !emit(out)) return false;
        }
        return emit(out);
    }
    // stop is where the piece ends in the film, in seconds.
    bool finish(double stop,bool last,Converted &out,Tail &tail) {
        // A piece without any sound, or with none that could be decoded, would keep the player waiting for it.
        if (!any || !going) {
            if (!going) from=next=begins/kBlock*kBlock;
            next=std::max(next,std::min((int64_t)(stop*rate),next+rate*kLongestQuiet));
            if (!quiet(next,out)) return false;
        }
        // Nothing comes after the last one, so it goes to the end of its block.
        auto fill=[&](std::vector<int32_t> &samples) { const size_t block=(size_t)kBlock*(size_t)wide; samples.resize((samples.size()+block-1)/block*block,0); };
        if (last && shaper) held.resize(held.size()+(size_t)shaper->behind()*(size_t)channels,0);
        else if (last) fill(held);
        if (!emit(out)) return false;
        if (last && shaper) { fill(made); if (small) made.resize(made.size()+2*(size_t)kBlock*(size_t)wide,0); if (!store(made,madeFrom,out)) return false; }
        tail.next=next; tail.rest=std::move(held); tail.flat=source.flat();
        if (shaper) { tail.shaper=std::make_shared<const shape::Shaper>(*shaper); tail.made=std::move(made); tail.madeFrom=madeFrom; tail.dropped=dropped; }
        keepPrimes(); tail.primes=std::move(primes);
        tail.packets.assign(recent.begin(),recent.end());
        return true;
    }
};
}
