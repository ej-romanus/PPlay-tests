#pragma once
// Portable Matroska parsing and fragmented MP4 writing. No platform code.
#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <map>
#include <string>
#include <unordered_set>
#include <utility>
#include <vector>

namespace mkv {
using Bytes=std::string;

// Element sizes come from an untrusted file. Every read is bounds checked.
struct Cursor {
    const uint8_t *p; size_t n, at=0;
    bool ok=true;
    Cursor(const uint8_t *data,size_t size) : p(data),n(size) {}
    Cursor(const Bytes &b) : p((const uint8_t *)b.data()),n(b.size()) {}
    uint64_t vint(bool raw,bool *unknown=nullptr) {
        if (at>=n || !p[at]) { ok=false; return 0; }
        int len=__builtin_clz((unsigned)p[at])-23;
        if ((size_t)len>n-at) { ok=false; return 0; }
        uint64_t v=raw ? p[at] : p[at]&((1u<<(8-len))-1);
        for (int i=1;i<len;i++) v=v<<8|p[at+i];
        at+=len;
        if (unknown) *unknown=!raw && v==(1ull<<(7*len))-1;
        return v;
    }
    struct Element { uint32_t id=0; uint64_t size=0; size_t data=0; bool unknown=false; };
    bool header(Element &e) {
        size_t start=at;
        e.id=(uint32_t)vint(true);
        e.size=vint(false,&e.unknown);
        e.data=at;
        if (!ok) at=start;
        return ok;
    }
    // Visits complete children only.
    void children(const std::function<void(uint32_t,const uint8_t *,size_t)> &visit) {
        Element e;
        while (at<n && header(e)) {
            if (e.unknown || e.size>n-at) break;
            visit(e.id,p+at,(size_t)e.size);
            at+=(size_t)e.size;
        }
    }
};
inline uint64_t number(const uint8_t *p,size_t n) { uint64_t v=0; for (size_t i=0;i<n && i<8;i++) v=v<<8|p[i]; return v; }
inline double real(const uint8_t *p,size_t n) {
    uint64_t v=number(p,n);
    if (n==4) { uint32_t w=(uint32_t)v; float f; memcpy(&f,&w,4); return f; }
    if (n==8) { double d; memcpy(&d,&v,8); return d; }
    return 0;
}
inline Bytes bytes(const uint8_t *p,size_t n) { return Bytes((const char *)p,n); }
inline Bytes text(const uint8_t *p,size_t n) { Bytes s=bytes(p,n); return s.substr(0,s.find('\0')); }

struct Bits {
    const uint8_t *p; size_t n, at=0; bool ok=true;
    unsigned get(int count) {
        unsigned v=0;
        while (count--) {
            if (at>=n*8) { ok=false; return 0; }
            v=v<<1|((p[at/8]>>(7-at%8))&1); at++;
        }
        return v;
    }
    void skip(size_t count) { at+=count; if (at>n*8) ok=false; }
};

// Where a film's pictures belong if they come evenly: the time of one of them and how long each stays, both in nanoseconds. An MKV
// says whole milliseconds, so without this a picture of 41.708 stays 41 or 42.
struct Grid {
    double first=0, each=0;                  // no grid without each
    int64_t place(double at) const { return llround((at-first)/each); }
    double time(int64_t place) const { return first+(double)place*each; }
    // Whether all these ticks belong to it, each to a place of its own. Those of a film with several rates don't.
    bool holds(const std::vector<int64_t> &ticks,double scale) const {
        if (each<=0) return false;
        std::vector<int64_t> places;
        for (int64_t tick : ticks) {
            places.push_back(place((double)tick*scale));
            // A time can be rounded by half a tick, and so can the first one.
            if (std::abs(time(places.back())-(double)tick*scale)>scale*1.05) return false;
        }
        std::sort(places.begin(),places.end());
        return std::adjacent_find(places.begin(),places.end())==places.end();
    }
};

struct Track {
    uint64_t number=0; int type=0;
    Bytes codec, priv, language="eng", name, strip, dolby;
    uint64_t defaultDuration=0;
    unsigned width=0,height=0,displayWidth=0,displayHeight=0,displayUnit=0;
    unsigned primaries=2,transfer=2,matrix=2,range=0;
    bool interlaced=false, whole=false;          // or it says that it isn't
    double rate=8000; unsigned channels=1, bits=0;
    uint64_t delay=0;      // nanoseconds the decoder needs to get going
    bool commentary=false, deaf=false, described=false, original=false;   // what the file says a track is for
    bool usual=true, forced=false;   // what the file asks players to start with, and lines that belong to any language
    bool packed=false;     // compressed or encrypted in a way we cannot undo
    bool undated=false;    // the times say when pictures are decoded, not when they are shown
    bool bare=false;       // WebVTT that has its settings beside its lines, or nowhere
    bool deflated=false;   // zlib, as picture subtitles often are. packed is set too
    bool converted=false;  // sound that is decoded and stored again, because Apple has no decoder
    unsigned outChannels=0, outBits=0;
    bool small=false;      // stored as AAC in stereo, for a receiver that knows neither Dolby nor FLAC
    Bytes tag;             // the language as the web names it, such as pt-BR, where the file says that too
    bool raised=false;     // stored uncompressed, with four speakers overhead. See SoundHeight.h
    unsigned flat=0;       // channels without them
    // Filled in once the first audio frame has been seen.
    Bytes entry, codecString, channelLabel;
    unsigned timescale=90000, frameSamples=0;
    Grid grid;                               // of pictures
    int64_t firstTick=-1;
    // Of styled subtitles: how their styles look, and how high the screen is that they were written for.
    struct Style { bool italic=false; int key=2; };
    std::map<Bytes,Style> styles;
    double tall=0;
    int dolbyProfile() const { return dolby.size()>=5 ? (uint8_t)dolby[2]>>1 : 0; }
    int dolbyLevel() const { return dolby.size()>=5 ? ((uint8_t)dolby[2]&1)<<5|(uint8_t)dolby[3]>>3 : 0; }
    int dolbyBase() const { return dolby.size()>=5 ? (uint8_t)dolby[4]>>4 : 0; }
};

inline Track parseTrack(const uint8_t *data,size_t size) {
    Track t;
    Cursor(data,size).children([&](uint32_t id,const uint8_t *p,size_t n) {
        switch (id) {
            case 0xD7: t.number=number(p,n); break;
            case 0x83: t.type=(int)number(p,n); break;
            case 0x86: t.codec=text(p,n); break;
            case 0x63A2: t.priv=bytes(p,n); break;
            case 0x22B59C: t.language=text(p,n); break;
            case 0x22B59D: t.tag=text(p,n); break;
            case 0x88: t.usual=mkv::number(p,n)!=0; break;
            case 0x55AA: t.forced=mkv::number(p,n)!=0; break;
            case 0x55AF: t.commentary=mkv::number(p,n)!=0; break;
            case 0x55AB: t.deaf=mkv::number(p,n)!=0; break;
            case 0x55AC: t.described=mkv::number(p,n)!=0; break;
            case 0x55AE: t.original=mkv::number(p,n)!=0; break;
            case 0x536E: t.name=text(p,n); break;
            case 0x23E383: t.defaultDuration=number(p,n); break;
            case 0x56AA: t.delay=number(p,n); break;
            case 0xE0: Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                if (id==0xB0) t.width=(unsigned)number(p,n);
                if (id==0xBA) t.height=(unsigned)number(p,n);
                if (id==0x54B0) t.displayWidth=(unsigned)number(p,n);
                if (id==0x54BA) t.displayHeight=(unsigned)number(p,n);
                if (id==0x9A) { t.interlaced=number(p,n)==1; t.whole=number(p,n)==2; }
                if (id==0x54B2) t.displayUnit=(unsigned)number(p,n);
                if (id==0x55B0) Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                    if (id==0x55B1) t.matrix=(unsigned)number(p,n);
                    if (id==0x55B9) t.range=(unsigned)number(p,n);
                    if (id==0x55BA) t.transfer=(unsigned)number(p,n);
                    if (id==0x55BB) t.primaries=(unsigned)number(p,n);
                });
            }); break;
            case 0xE1: Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                if (id==0xB5) t.rate=real(p,n);
                if (id==0x9F) t.channels=(unsigned)number(p,n);
                if (id==0x6264) t.bits=(unsigned)number(p,n);
            }); break;
            case 0x41E4: {
                uint64_t type=0; Bytes extra;
                Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                    if (id==0x41E7) type=number(p,n);
                    if (id==0x41ED) extra=bytes(p,n);
                });
                // 'dvcC' and 'dvvC' configuration records.
                if ((type==0x64766343 || type==0x64767643) && extra.size()>=5) t.dolby=extra;
                break;
            }
            case 0x6D80: Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                if (id!=0x6240) return;
                uint64_t scope=1,type=0,algorithm=0; Bytes settings;
                Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                    if (id==0x5032) scope=number(p,n);
                    if (id==0x5033) type=number(p,n);
                    if (id==0x5034) Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                        if (id==0x4254) algorithm=number(p,n);
                        if (id==0x4255) settings=bytes(p,n);
                    });
                });
                // Only header stripping can be reversed by copying.
                if (type==0 && algorithm==3 && scope==1 && t.strip.empty()) t.strip=settings;
                else { t.deflated=type==0 && algorithm==0 && scope==1 && !t.packed; t.packed=true; }
            }); break;
        }
    });
    // Old files say in the name what others have in the setup.
    if (!t.codec.compare(0,6,"A_AAC/") && t.priv.empty()) {
        static const double rates[]={96000,88200,64000,48000,44100,32000,24000,22050,16000,12000,11025,8000};
        const unsigned kind=t.codec.find("MAIN")!=Bytes::npos ? 1 : t.codec.find("SSR")!=Bytes::npos ? 3 : 2, channels=t.channels==8 ? 7 : t.channels;
        for (unsigned i=0;i<12;i++) if (std::abs(t.rate-rates[i])<1 && channels && channels<8) {
            const unsigned setup=kind<<11|i<<7|channels<<3;
            t.priv={(char)(setup>>8),(char)setup};
            t.codec="A_AAC";
        }
    }
    return t;
}

struct Cue { uint64_t time, cluster, relative; };
inline std::vector<Cue> parseCues(const uint8_t *data,size_t size,uint64_t track) {
    std::vector<Cue> cues;
    Cursor(data,size).children([&](uint32_t id,const uint8_t *p,size_t n) {
        if (id!=0xBB) return;
        uint64_t time=0; bool found=false; Cue cue{};
        Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
            if (id==0xB3) time=number(p,n);
            if (id!=0xB7 || found) return;
            uint64_t t=0; Cue c{};
            Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                if (id==0xF7) t=number(p,n);
                if (id==0xF1) c.cluster=number(p,n);
                if (id==0xF0) c.relative=number(p,n);
            });
            if (t==track) { cue=c; found=true; }
        });
        if (found) { cue.time=time; cues.push_back(cue); }
    });
    std::sort(cues.begin(),cues.end(),[](const Cue &a,const Cue &b){ return a.time<b.time; });
    return cues;
}

struct Chapter { uint64_t start; Bytes name; };       // in nanoseconds
/// The top chapters of the edition that players start with, in order.
inline std::vector<Chapter> parseChapters(const uint8_t *data,size_t size) {
    std::vector<Chapter> best; bool chosen=false;
    Cursor(data,size).children([&](uint32_t id,const uint8_t *p,size_t n) {
        if (id!=0x45B9 || chosen) return;
        std::vector<Chapter> found; bool usual=false, hidden=false;
        Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
            if (id==0x45BD) hidden=number(p,n)!=0;
            if (id==0x45DB) usual=number(p,n)!=0;
            if (id!=0xB6) return;
            Chapter c{~0ull,{}}; bool shown=true, english=false;
            Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                if (id==0x91) c.start=number(p,n);
                if (id==0x98 && number(p,n)) shown=false;
                if (id==0x4598 && !number(p,n)) shown=false;
                if (id!=0x80 || english) return;
                Bytes name, language="eng";
                Cursor(p,n).children([&](uint32_t id,const uint8_t *p,size_t n) {
                    if (id==0x85) name=text(p,n);
                    if (id==0x437C) language=text(p,n);
                });
                english=language=="eng";
                if (c.name.empty() || english) c.name=name;
            });
            if (shown && c.start!=~0ull) found.push_back(c);
        });
        if (hidden || found.empty()) return;
        if (best.empty() || usual) best=found;
        chosen=usual;
    });
    std::stable_sort(best.begin(),best.end(),[](const Chapter &a,const Chapter &b) { return a.start<b.start; });
    return best;
}

struct Frame { size_t at,size; int64_t tick; bool key; int64_t sample=-1; };   // sample: exactly where it starts, for converted sound
// Whether a picture can be started from, going by the picture. HEVC has several kinds that can, and some
// writers only mark one of them, and leave the rest out of the index. -1 if it takes more than n bytes to tell.
inline int startable(const Track &t,const uint8_t *p,size_t n,bool all) {
    if (t.codec!="V_MPEGH/ISO/HEVC" || t.priv.size()<23) return 0;
    const size_t prefix=((uint8_t)t.priv[21]&3)+1, have=t.strip.size()+n;
    auto byte=[&](size_t i) { return i<t.strip.size() ? (uint8_t)t.strip[i] : p[i-t.strip.size()]; };
    for (uint64_t at=0;at+prefix<have;) {
        const unsigned kind=byte((size_t)at+prefix)>>1&63;
        if (kind<32) return kind>=16 && kind<=21;
        uint64_t size=0;                    // skip what comes before the picture itself
        for (size_t i=0;i<prefix;i++) size=size<<8|byte((size_t)at+i);
        at+=prefix+size;
    }
    return all ? 0 : -1;
}
// Whether a decoder that was somewhere else can go on from a keyframe and show all that follows. In H.264 only some kinds can. After the others,
// as in most broadcasts, come pictures that are shown before them and lean on earlier ones, and Apple's decoder stops at those.
// A picture that builds up over many has no such place: it leans on earlier ones itself, and stays as the file has it.
// -1 if it takes more than n bytes to tell.
inline int alone(const Track &t,const uint8_t *p,size_t n,bool all) {
    if (t.codec!="V_MPEG4/ISO/AVC" || t.priv.size()<7) return 1;
    const size_t prefix=((uint8_t)t.priv[4]&3)+1, have=t.strip.size()+n;
    auto byte=[&](size_t i) { return i<t.strip.size() ? (uint8_t)t.strip[i] : p[i-t.strip.size()]; };
    for (uint64_t at=0;at+prefix<have;) {
        const unsigned kind=byte((size_t)at+prefix)&31;
        if (kind==5) return 1;
        if (kind>=1 && kind<5) {
            if (at+prefix+1>=have) break;
            // Its first block's number, 0, then what it is made of: 2 and 7 are whole pictures, that lean on nothing.
            const unsigned head=byte((size_t)at+prefix+1);
            return !(head>>4==0xB || head==0x88);
        }
        uint64_t size=0;
        for (size_t i=0;i<prefix;i++) size=size<<8|byte((size_t)at+i);
        at+=prefix+size;
    }
    return all ? 1 : -1;
}
// Nanoseconds a frame, for files that do not say. ticks are the first frames' times in any
// order. AVPlayer refuses HDR video without a frame rate, so this always has an answer.
inline uint64_t frameDuration(std::vector<int64_t> ticks,double scale) {
    static const double rates[]={24000./1001,24,25,30000./1001,30,48,50,60000./1001,60,120000./1001,120};
    double rate=rates[0];
    std::sort(ticks.begin(),ticks.end());
    std::vector<int64_t> gaps;
    for (size_t i=1;i<ticks.size();i++) if (ticks[i]>ticks[i-1]) gaps.push_back(ticks[i]-ticks[i-1]);
    if (!gaps.empty()) {
        std::sort(gaps.begin(),gaps.end());
        // Reordered frames can still be missing, so leave out gaps longer than one frame.
        const int64_t usual=gaps[(gaps.size()-1)/2];
        double total=0; int count=0;
        for (int64_t g : gaps) if (g<=usual+usual/2) { total+=g; count++; }
        double measured=count*1e9/(total*scale);
        for (double r : rates) if (std::abs(r-measured)<std::abs(rate-measured)) rate=r;
        if (std::abs(rate-measured)>measured*.08) rate=std::min(120.,std::max(1.,measured));
    }
    return (uint64_t)llround(1e9/rate);
}
// The grid of a film that says how long its pictures stay, going by the times of all keyframes in its index. A file can change its rate
// on the way, or be joined from several. Then there is none, and its times stay as they are.
inline Grid gridOf(const std::vector<int64_t> &keys,uint64_t duration,double scale) {
    if (keys.size()<4 || duration<8000000 || scale<1e5 || scale>1e6) return {};
    // The file rounds this too, and over an evening that adds up. Some writers round the rate before.
    std::vector<double> all;
    for (double base : {24.,30.,48.,60.,120.}) for (double each : {1001e6/base,1e9/(std::floor(base*1e6/1001)/1000)}) all.push_back(each);
    for (double rate : {24.,25.,30.,48.,50.,60.,100.,120.}) all.push_back(1e9/rate);
    const auto start=(double)keys[0]*scale;
    // Some files say 24 pictures a second and have 23.976. It takes more keyframes to believe them instead.
    for (double near : {2.5e-6,1.1e-3}) {
        Grid best;
        double least=1.05;                   // ticks. More than one can't come from rounding
        for (double each : all) if (std::abs(each-(double)duration)<=each*near) {
            double low=0, high=0;
            for (int64_t key : keys) {
                const double after=(double)key*scale-start, off=(after-std::round(after/each)*each)/scale;
                low=std::min(low,off); high=std::max(high,off);
            }
            if (high-low>least) continue;
            least=high-low-1e-6;
            best={std::max(0.,start+(low+high)/2*scale),each};
        }
        if (best.each>0 || keys.size()<10) return best;
    }
    return {};
}
struct Block { uint64_t track; int64_t tick; bool key; std::vector<std::pair<size_t,size_t>> frames; bool complete; int64_t duration=-1; size_t at=0,left=0; std::pair<size_t,size_t> beside={0,0}; };
// at, left: what there is of its contents. beside: where what goes with it is, and its size
enum class Parse { Done, Stopped, NeedMore, Broken };

// Lacing packs several audio frames into one block.
inline bool parseBlock(const uint8_t *p,size_t at,size_t size,size_t available,int64_t cluster,Block &b) {
    Cursor c(p+at,std::min(size,available));
    b.frames.clear();
    b.track=c.vint(false);
    if (!c.ok || c.n-c.at<3) return false;
    b.tick=cluster+(int16_t)(c.p[c.at]<<8|c.p[c.at+1]);
    uint8_t flags=c.p[c.at+2]; c.at+=3;
    b.key=flags&0x80;
    b.at=at+c.at; b.left=c.n-c.at;
    b.complete=size<=available;
    if (!b.complete) return true;
    int lacing=flags>>1&3;
    if (!lacing) { b.frames.push_back({at+c.at,c.n-c.at}); return true; }
    if (c.at>=c.n) return false;
    int count=c.p[c.at++]+1;
    std::vector<uint64_t> sizes;
    uint64_t total=0;
    if (lacing==2) {
        if ((c.n-c.at)%count) return false;
        sizes.assign(count-1,(c.n-c.at)/count);
        total=(count-1)*(uint64_t)((c.n-c.at)/count);
    } else for (int i=0;i<count-1;i++) {
        int64_t s=0;
        if (lacing==1) {
            uint8_t v;
            do { if (c.at>=c.n) return false; v=c.p[c.at++]; s+=v; } while (v==255);
        } else {
            size_t before=c.at;
            s=(int64_t)c.vint(false);
            if (!c.ok) return false;
            if (i) s=(int64_t)sizes.back()+s-((1ll<<(7*(c.at-before)-1))-1);
        }
        if (s<0 || (uint64_t)s>c.n) return false;
        sizes.push_back((uint64_t)s); total+=(uint64_t)s;
    }
    if (total>c.n-c.at) return false;
    sizes.push_back(c.n-c.at-total);
    for (uint64_t s : sizes) { b.frames.push_back({at+c.at,(size_t)s}); c.at+=(size_t)s; }
    return true;
}

// What one element between clusters, or one cluster, starts with. p begins at its ID.
struct Glance {
    enum Kind { More, Key, Other, Broken } kind=Broken;
    int64_t tick=0;             // the keyframe's, or without one the cluster's
    uint64_t relative=0;        // where it is, from the start of the cluster's contents
    uint64_t next=0;            // the element after this one, or 0 when it doesn't say
    uint64_t need=0;            // bytes wanted from p, for More
};
// Most writers start a cluster at every keyframe, so its first picture settles it. deep looks at all of them.
inline Glance glance(const uint8_t *p,size_t n,const Track &video,bool deep) {
    Glance g;
    auto more=[&](uint64_t need) { g.kind=Glance::More; g.need=std::max<uint64_t>(need,n+1); return g; };
    Cursor c(p,n);
    Cursor::Element top;
    if (!c.header(top)) return n<12 ? more(4096) : g;
    if (!top.unknown) {
        if (top.size>UINT64_MAX/2) return g;
        g.next=top.data+top.size;
    }
    if (top.id!=0x1F43B675) {
        // Anything else at this level has a four-byte ID, except padding and checksums.
        if (top.unknown || (top.id<0x10000000 && top.id!=0xEC && top.id!=0xBF)) return g;
        g.kind=Glance::Other;
        return g;
    }
    const uint64_t end=top.unknown ? UINT64_MAX : g.next;
    int64_t time=0;
    while (c.at<end) {
        const size_t start=c.at;
        Cursor::Element e;
        if (!c.header(e)) { if (n-start<12) return more(start+4096); g.kind=Glance::Broken; return g; }
        if (top.unknown && e.id>=0x10000000) { g.next=start; break; }
        if (e.unknown || e.size>end-e.data) { g.kind=Glance::Broken; return g; }
        const uint64_t stop=e.data+e.size;
        Block b{};
        bool picture=false, key=false;
        if (e.id==0xE7) {
            if (e.size>8) { g.kind=Glance::Broken; return g; }
            if (stop>n) return more(stop+4096);
            g.tick=time=(int64_t)number(p+e.data,(size_t)e.size);
        } else if (e.id==0xA3) {
            if (n-e.data<std::min<uint64_t>(e.size,12)) return more(e.data+4096);
            Cursor inside(p+e.data,(size_t)std::min<uint64_t>(e.size,12));
            b.track=inside.vint(false);
            if (!inside.ok || inside.n-inside.at<3) { g.kind=Glance::Broken; return g; }
            b.tick=time+(int16_t)(inside.p[inside.at]<<8|inside.p[inside.at+1]);
            picture=b.track==video.number; key=inside.p[inside.at+2]&0x80;
            if (picture && !key) {
                const uint64_t from=e.data+inside.at+3, to=std::min<uint64_t>(n,stop);
                const int can=from<to ? startable(video,p+from,(size_t)(to-from),to==stop) : to==stop ? 0 : -1;
                if (can<0) return more(std::min<uint64_t>(stop,n+16384));
                key=can;
            }
        } else if (e.id==0xA0) {
            // Here a keyframe is a picture that refers to no other, which is said after the picture.
            uint64_t at=e.data;
            bool reference=false, can=false;
            while (at<stop) {
                if (at+12>n && n<stop) return more(at+4096);
                Cursor inside(p,(size_t)std::min<uint64_t>(n,stop));
                inside.at=(size_t)at;
                Cursor::Element f;
                if (!inside.header(f) || f.unknown || f.size>stop-f.data) { g.kind=Glance::Broken; return g; }
                if (f.id==0xFB) reference=true;
                if (f.id==0xA1) {
                    if (f.data+12>n && n<stop) return more(f.data+4096);
                    Cursor q(p+f.data,(size_t)std::min<uint64_t>(f.size,n-f.data));
                    b.track=q.vint(false);
                    if (!q.ok || q.n-q.at<3) { g.kind=Glance::Broken; return g; }
                    b.tick=time+(int16_t)(q.p[q.at]<<8|q.p[q.at+1]);
                    picture=b.track==video.number;
                    if (!picture) break;
                    const uint64_t from=f.data+q.at+3, to=std::min<uint64_t>(n,f.data+f.size);
                    const int answer=from<to ? startable(video,p+from,(size_t)(to-from),to==f.data+f.size) : 0;
                    if (answer<0) return more(std::min<uint64_t>(stop,n+16384));
                    if ((can=answer)) break;
                }
                at=f.data+f.size;
            }
            key=can || !reference;
        }
        if (picture && key) { g.kind=Glance::Key; g.tick=b.tick; g.relative=start-top.data; return g; }
        if (picture && !deep) break;
        if (stop>=end) break;
        if (stop>n) return more(stop+4096);
        c.at=(size_t)stop;
    }
    g.kind=Glance::Other;
    return g;
}
// Where the next cluster starts, going by its ID and a time between these two. SIZE_MAX if there is none.
inline size_t findCluster(const uint8_t *p,size_t n,int64_t after,int64_t before,int64_t *when=nullptr) {
    static const uint8_t name[]={0x1F,0x43,0xB6,0x75};
    for (const uint8_t *at=p, *end=p+n; (at=std::search(at,end,name,name+4))!=end; at++) {
        Cursor c(at,(size_t)(end-at));
        Cursor::Element e;
        if (!c.header(e)) continue;
        for (int i=0;i<4 && c.header(e) && !e.unknown && e.size<=c.n-c.at;i++) {
            if (e.id==0xE7) {
                const uint64_t time=number(c.p+c.at,(size_t)e.size);
                if (e.size && e.size<=8 && time<=INT64_MAX && (int64_t)time>=after && (int64_t)time<=before) { if (when) *when=(int64_t)time; return (size_t)(at-p); }
                break;
            }
            if (e.id!=0xBF && e.id!=0xEC && e.id!=0xA7 && e.id!=0xAB) break;
            c.at+=(size_t)e.size;
        }
    }
    return SIZE_MAX;
}

// Walks clusters in file order. visit returns false to stop. need is set to the
// number of bytes wanted from the start of the buffer when the data runs out.
// mends is for a buffer that comes back Broken with all of it there: what is damaged is left out, up to the next cluster.
inline Parse walk(const uint8_t *p,size_t n,uint64_t &need,const std::function<bool(const Block &)> &visit,bool mends=false) {
    Cursor top(p,n);
    need=0;
    int64_t time=0;
    auto broken=[&](size_t from) {
        if (!mends) return false;
        const size_t next=from+1<n ? findCluster(p+from+1,n-from-1,0,INT64_MAX) : SIZE_MAX;
        top.at=next==SIZE_MAX ? n : from+1+next;
        top.ok=true;
        return true;
    };
    while (top.at<n) {
        const size_t from=top.at;
        Cursor::Element c;
        if (!top.header(c)) { need=n+65536; if (n-from<12) return Parse::NeedMore; if (broken(from)) continue; return Parse::Broken; }
        if (c.id!=0x1F43B675) {
            if (c.unknown) { if (broken(from)) continue; return Parse::Broken; }
            if (c.size>n-top.at) { if (broken(from)) continue; need=top.at+c.size; return Parse::NeedMore; }
            top.at+=(size_t)c.size; continue;
        }
        uint64_t end=c.unknown ? UINT64_MAX : c.data+c.size;
        time=0;
        while (top.at<end) {
            if (top.at>=n) { need=c.unknown ? n+(4<<20) : end; return Parse::NeedMore; }
            size_t start=top.at;
            Cursor::Element e;
            if (!top.header(e)) { need=c.unknown ? n+(4<<20) : end; if (n-start<12) return Parse::NeedMore; if (broken(start)) break; return Parse::Broken; }
            // An unknown-size cluster ends at the next top-level element.
            if (c.unknown && (e.id==0x1F43B675 || e.id==0x1C53BB6B || e.id==0x1254C367 || e.id==0x1941A469)) { top.at=start; break; }
            // More than its cluster can hold.
            if (!c.unknown && (top.at>end || e.size>end-top.at)) { if (broken(start)) break; return Parse::Broken; }
            size_t left=n-top.at, size=(size_t)std::min<uint64_t>(e.size,SIZE_MAX/2);
            Block b{}; bool have=false;
            if (e.id==0xE7 && size<=left) time=(int64_t)number(p+top.at,size);
            else if (e.id==0xA3) {
                have=parseBlock(p,top.at,size,left,time,b);
                if (!have && size<=left) { if (broken(start)) break; return Parse::Broken; }
            } else if (e.id==0xA0 && size<=left) {
                bool reference=false; int64_t length=-1; std::pair<size_t,size_t> beside={0,0};
                Cursor(p+top.at,size).children([&](uint32_t id,const uint8_t *q,size_t m) {
                    if (id==0xA1) have=parseBlock(p,(size_t)(q-p),m,m,time,b);
                    if (id==0xFB) reference=true;
                    if (id==0x9B) length=(int64_t)number(q,m);
                    if (id==0x75A1) Cursor(q,m).children([&](uint32_t id,const uint8_t *q,size_t m) {
                        uint64_t kind=1; std::pair<size_t,size_t> found={0,0};
                        if (id==0xA6) Cursor(q,m).children([&](uint32_t id,const uint8_t *q,size_t m) { if (id==0xEE) kind=number(q,m); if (id==0xA5) found={(size_t)(q-p),m}; });
                        if (kind==1 && found.second) beside=found;
                    });
                });
                b.key=!reference; b.duration=length; b.beside=beside;
            }
            if (have && !visit(b)) return Parse::Stopped;
            if (size>left || (have && !b.complete)) { need=c.unknown ? top.at+(uint64_t)size : end; return Parse::NeedMore; }
            top.at+=size;
        }
    }
    return Parse::Done;
}

// ---- Subtitles ----
// Those that only MP4s have. Mp4Lines.h makes plain lines of them.
inline bool boxedSubtitle(const Track &t) { return t.codec=="S_MP4/wvtt" || t.codec=="S_MP4/stpp" || t.codec=="S_MP4/c608"; }
// Each line starts with its name and its settings, on lines of their own. That is how FFmpeg stores it.
inline bool webSubtitle(const Track &t) { return t.codec=="D_WEBVTT/SUBTITLES"; }
inline bool plainSubtitle(const Track &t) { return t.codec=="S_TEXT/UTF8" || t.codec=="S_TEXT/ASCII"; }
inline bool textSubtitle(const Track &t) {
    return t.type==17 && (!t.packed || t.deflated) && (boxedSubtitle(t) || webSubtitle(t) || plainSubtitle(t) || t.codec=="S_TEXT/ASS" || t.codec=="S_TEXT/SSA");
}
inline void put(Bytes &out,uint32_t c) {                        // UTF-8
    if (c<0x80) out+=(char)c;
    else if (c<0x800) { out+=(char)(0xC0|c>>6); out+=(char)(0x80|(c&63)); }
    else if (c<0x10000) { out+=(char)(0xE0|c>>12); out+=(char)(0x80|(c>>6&63)); out+=(char)(0x80|(c&63)); }
    else if (c<0x110000) { out+=(char)(0xF0|c>>18); out+=(char)(0x80|(c>>12&63)); out+=(char)(0x80|(c>>6&63)); out+=(char)(0x80|(c&63)); }
}
// &amp; and the like, at s[i]. Moves i past it.
inline void entity(const Bytes &s,size_t &i,Bytes &out) {
    const size_t end=s.find(';',i);
    if (end!=Bytes::npos && end-i<12) {
        const Bytes name=s.substr(i+1,end-i-1);
        static const std::map<Bytes,uint32_t> known={{"amp",'&'},{"lt",'<'},{"gt",'>'},{"quot",'"'},{"apos",'\''},{"nbsp",0xA0},{"lrm",0x200E},{"rlm",0x200F}};
        const auto found=known.find(name);
        uint32_t c=found!=known.end() ? found->second : 0;
        if (name.size()>1 && name[0]=='#') c=(uint32_t)((name[1]|32)=='x' ? strtoul(name.c_str()+2,nullptr,16) : strtoul(name.c_str()+1,nullptr,10));
        if ((c>=' ' && (c<0xD800 || c>0xDFFF) && c<0x110000) || c=='\n') { put(out,c); i=end+1; return; }
    }
    out+='&'; i++;
}
inline Bytes clock(double seconds) {
    long long ms=std::max(0ll,llround(seconds*1000));
    char s[40]; snprintf(s,sizeof s,"%02lld:%02lld:%02lld.%03lld",ms/3600000,ms/60000%60,ms/1000%60,ms%1000);
    return s;
}
// Reads the styles at the start of styled subtitles. Places are numbered like the keys of a phone turned over.
inline void learnStyles(Track &t) {
    if (t.codec!="S_TEXT/ASS" && t.codec!="S_TEXT/SSA") return;
    auto fields=[](const Bytes &s) {
        std::vector<Bytes> all(1);
        for (char c : s) if (c==',') all.emplace_back(); else if (c!='\r' && (c!=' ' || !all.back().empty())) all.back()+=c;
        for (auto &f : all) while (!f.empty() && f.back()==' ') f.pop_back();
        return all;
    };
    size_t name=0, italic=8, alignment=18; bool old=false, inside=false;
    for (size_t at=0;at<t.priv.size() && t.styles.size()<2000;) {
        const size_t end=std::min(t.priv.find('\n',at),t.priv.size());
        const Bytes line=t.priv.substr(at,end-at);
        at=end+1;
        if (line[0]=='[') { inside=line.find("Styles")!=Bytes::npos; old=inside && line.find('+')==Bytes::npos; if (old) alignment=10; }
        if (!line.compare(0,9,"PlayResY:")) t.tall=atof(line.c_str()+9);
        if (!inside) continue;
        if (!line.compare(0,7,"Format:")) {
            const auto all=fields(line.substr(7));
            for (size_t i=0;i<all.size();i++) if (all[i]=="Name") name=i; else if (all[i]=="Italic") italic=i; else if (all[i]=="Alignment") alignment=i;
        } else if (!line.compare(0,6,"Style:")) {
            const auto all=fields(line.substr(6));
            if (name>=all.size()) continue;
            Track::Style look;
            look.italic=italic<all.size() && atoi(all[italic].c_str());
            int key=alignment<all.size() ? atoi(all[alignment].c_str()) : 2;
            if (old) key=(key&3)+(key&4 ? 6 : key&8 ? 3 : 0);
            if (key>0 && key<10) look.key=key;
            t.styles[all[name]]=look;
        }
    }
}
inline Bytes placed(int key) {
    Bytes out=key>6 ? " line:5%" : key>3 ? " line:45%" : "";
    if (key%3==1) out+=" position:5% align:start"; else if (!(key%3)) out+=" position:95% align:end";
    return out;
}
// One WebVTT cue, or nothing when there is no text to show. The line has the bytes back that its track leaves out.
inline Bytes cue(const Track &t,Bytes raw,double start,double length) {
    if (webSubtitle(t)) {
        // It is what the player wants already.
        const size_t name=raw.find('\n'), settings=name==Bytes::npos ? name : raw.find('\n',name+1);
        if (settings==Bytes::npos) return "";
        Bytes put, words;
        for (size_t i=name+1;i<settings;i++) if (raw[i]!='\r') put+=raw[i];
        // A blank line would end the cue early.
        for (size_t i=settings+1;i<raw.size();i++) if (raw[i] && raw[i]!='\r' && (raw[i]!='\n' || (!words.empty() && words.back()!='\n'))) words+=raw[i];
        while (!words.empty() && (words.back()=='\n' || words.back()==' ')) words.pop_back();
        return words.empty() ? "" : clock(start)+" --> "+clock(start+length)+(put.empty() ? "" : " ")+put+"\n"+words+"\n\n";
    }
    const bool plain=plainSubtitle(t), styled=!plain && !boxedSubtitle(t);
    Track::Style look; bool put=false;
    if (styled) {
        // ReadOrder, Layer, Style, Name, three margins and Effect come before the text.
        size_t at=0;
        for (int i=0;i<8;i++) {
            const size_t from=at;
            at=raw.find(',',at); if (at==Bytes::npos) return "";
            if (i==2) { const auto known=t.styles.find(raw.substr(from,at-from)); if (known!=t.styles.end()) look=known->second; }
            at++;
        }
        raw.erase(0,at);
    }
    Bytes out; bool slants=false;
    auto slant=[&](bool on) { if (on!=slants) out+=on ? "<i>" : "</i>"; slants=on; };
    slant(look.italic);
    for (size_t i=0;i<raw.size();i++) {
        char c=raw[i];
        if (plain && c=='&') {
            Bytes letter;
            size_t next=i;
            entity(raw,next,letter);
            i=next-1;
            if (letter=="&") out+="&amp;"; else if (letter=="<") out+="&lt;"; else if (letter==">") out+="&gt;"; else out+=letter;
            continue;
        }
        // In a styled line everything between braces is hidden, notes too. In the others it can be text.
        if (c=='{' && (styled || (i+1<raw.size() && raw[i+1]=='\\'))) {
            size_t end=raw.find('}',i);
            if (end!=Bytes::npos) {
                Bytes tag=raw.substr(i,end-i);
                for (size_t draw=tag.find("\\p");draw!=Bytes::npos;draw=tag.find("\\p",draw+2))
                    if (draw+2<tag.size() && tag[draw+2]>='1' && tag[draw+2]<='9') return "";
                const size_t an=tag.find("\\an");
                if (an!=Bytes::npos && an+3<tag.size() && tag[an+3]>='1' && tag[an+3]<='9' && !put) look.key=tag[an+3]-'0';
                double x=0,y=0;
                const size_t pos=tag.find("\\pos(");
                // A sign has its own place. Only its height is kept, because its lines could be anywhere.
                if (pos!=Bytes::npos && sscanf(tag.c_str()+pos+5,"%lf ,%lf",&x,&y)==2) { put=true; look.key=t.tall>0 && y<t.tall*.4 ? 8 : 2; }
                if (styled) for (const char *a : {"\\i1","\\i0"}) if (tag.find(a)!=Bytes::npos) slant(a[2]=='1');
                i=end; continue;
            }
        }
        if (c=='\\' && i+1<raw.size() && styled) {
            char n=raw[i+1];
            if (n=='N' || n=='n') { out+='\n'; i++; continue; }
            if (n=='h') { out+=' '; i++; continue; }
        }
        if (c=='<') {
            size_t end=raw.find('>',i);
            if (end!=Bytes::npos && end-i<200) {
                const bool closes=raw[i+1]=='/';
                Bytes name;
                for (size_t k=i+1+closes;k<end && raw[k]!=' ' && raw[k]!='/';k++) name+=(char)tolower((unsigned char)raw[k]);
                if (name=="i" || name=="b" || name=="u") { out+=(closes ? "</" : "<")+name+">"; i=end; continue; }
                if (name=="br") { out+='\n'; i=end; continue; }
                if (name=="font" || name=="s") { i=end; continue; }
            }
            out+="&lt;"; continue;
        }
        if (c=='>') out+="&gt;"; else if (c=='&') out+="&amp;"; else if (c && c!='\r') out+=c;
    }
    while (!out.empty() && (out.back()=='\n' || out.back()==' ')) out.pop_back();
    slant(false);
    for (size_t none;(none=out.find("<i></i>"))!=Bytes::npos;) out.erase(none,7);
    // A blank line would end the cue early.
    Bytes clean;
    for (char c : out) if (c!='\n' || (!clean.empty() && clean.back()!='\n')) clean+=c;
    while (!clean.empty() && (clean.back()=='\n' || clean.back()==' ')) clean.pop_back();
    if (clean.empty()) return "";
    return clock(start)+" --> "+clock(start+length)+placed(look.key)+"\n"+clean+"\n\n";
}

// What a piece says, each cue only once. Signs that are typeset in layers come once for each of them, and would stand under each other.
// There can be tens of thousands in one piece, and its pictures wait for them.
struct Cues {
    Bytes text;
    std::unordered_set<Bytes> there;
    void add(const Bytes &cue) { if (!cue.empty() && there.insert(cue).second) text+=cue; }
};

// ---- MP4 ----
struct Box {
    Bytes d;
    std::vector<size_t> open;
    Box &u8(unsigned v) { d+=(char)v; return *this; }
    Box &u16(unsigned v) { return u8(v>>8).u8(v); }
    Box &u24(unsigned v) { return u8(v>>16).u16(v); }
    Box &u32(uint32_t v) { return u16(v>>16).u16(v); }
    Box &u64(uint64_t v) { return u32((uint32_t)(v>>32)).u32((uint32_t)v); }
    Box &raw(const Bytes &b) { d+=b; return *this; }
    Box &zero(int n) { d.append(n,'\0'); return *this; }
    Box &begin(const char *type) { open.push_back(d.size()); u32(0); d+=type; return *this; }
    Box &full(const char *type,int version,unsigned flags) { return begin(type).u8(version).u24(flags); }
    Box &end() { patch(open.back(),(uint32_t)(d.size()-open.back())); open.pop_back(); return *this; }
    void patch(size_t at,uint32_t v) { for (int i=0;i<4;i++) d[at+i]=(char)(v>>(24-8*i)); }
    Box &matrix() { u32(0x10000).zero(12).u32(0x10000).zero(12).u32(0x40000000); return *this; }
};

struct AC3 { bool ok=false,enhanced=false; unsigned rate=0,samples=0; Bytes config; int atmos=0; };
inline AC3 parseAC3(const uint8_t *data,size_t size) {
    AC3 r;
    static const unsigned rates[]={48000,44100,32000};
    if (size<8 || data[0]!=0x0B || data[1]!=0x77) return r;
    unsigned bsid=data[5]>>3;
    if (bsid<=10) {
        Bits b{data+4,size-4};
        unsigned fscod=b.get(2), code=b.get(6); b.get(5); unsigned bsmod=b.get(3), acmod=b.get(3);
        if (fscod==3 || code>37) return r;
        if ((acmod&1) && acmod!=1) b.skip(2);
        if (acmod&4) b.skip(2);
        if (acmod==2) b.skip(2);
        unsigned lfe=b.get(1);
        uint32_t v=fscod<<22|bsid<<17|bsmod<<14|acmod<<11|lfe<<10|(code>>1)<<5;
        r.config=Box().u24(v).d; r.rate=rates[fscod]; r.samples=1536; r.ok=b.ok;
        return r;
    }
    if (bsid<11 || bsid>16) return r;
    r.enhanced=true;
    unsigned fscod=0,ibsid=0,bsmod=0,acmod=0,lfe=0,depends=0,locations=0;
    bool independent=false;
    for (size_t at=0;at+8<=size;) {
        const uint8_t *f=data+at;
        if (f[0]!=0x0B || f[1]!=0x77) break;
        Bits b{f+2,size-at-2};
        unsigned type=b.get(2), sub=b.get(3), bytes=(b.get(11)+1)*2, fs=b.get(2), blocks=6, half=0;
        unsigned blockCode=3;
        if (fs==3) half=b.get(2); else { blockCode=b.get(2); blocks=blockCode==3 ? 6 : blockCode+1; }
        if (fs==3 && half==3) return r;
        unsigned mode=b.get(3), l=b.get(1), id=b.get(5);
        b.skip(5); if (b.get(1)) b.skip(8);
        if (!mode) { b.skip(5); if (b.get(1)) b.skip(8); }
        unsigned map=0; bool mapped=false;
        if (type==1 && (mapped=b.get(1))) map=b.get(16);
        if (b.get(1)) {                                   // mixing metadata
            if (mode>2) b.skip(2);
            if ((mode&1) && mode>2) b.skip(6);
            if (mode&4) b.skip(6);
            if (l && b.get(1)) b.skip(5);
            if (type==0) {
                if (b.get(1)) b.skip(6);
                if (!mode && b.get(1)) b.skip(6);
                if (b.get(1)) b.skip(6);
                unsigned mix=b.get(2);
                if (mix==1) b.skip(5); else if (mix==2) b.skip(12); else if (mix==3) b.skip(8*(b.get(5)+2));
                if (mode<2) { if (b.get(1)) b.skip(14); if (!mode && b.get(1)) b.skip(14); }
                if (b.get(1)) {
                    if (blockCode==0) b.skip(5);
                    else for (unsigned i=0;i<blocks;i++) if (b.get(1)) b.skip(5);
                }
            }
        }
        unsigned mod=0;
        if (b.get(1)) {                                   // informational metadata
            mod=b.get(3); b.skip(2);
            if (mode==2) b.skip(4);
            if (mode>=6) b.skip(2);
            if (b.get(1)) b.skip(8);
            if (!mode && b.get(1)) b.skip(8);
            if (fs<3) b.skip(1);
        }
        if (type==0 && blockCode!=3) b.skip(1);
        if (type==2 && (blockCode==3 || b.get(1))) b.skip(6);
        if (b.get(1)) {                                   // Atmos is flagged in addbsi
            unsigned length=b.get(6)+1;
            if (length>=2) {
                unsigned reserved=b.get(7), flag=b.get(1), complexity=b.get(8);
                if (b.ok && !reserved && flag && complexity>=1 && complexity<=16) r.atmos=(int)complexity;
            }
        }
        if (type!=1 && sub==0) {
            if (!independent) {
                independent=true; fscod=fs; ibsid=id; bsmod=mod; acmod=mode; lfe=l;
                r.rate=fs==3 ? rates[half]/2 : rates[fs];
            }
            r.samples+=blocks*256;
        } else if (type==1) {
            depends=1;
            // chanmap counts from its top bit. chan_loc counts from its bottom bit.
            if (mapped) for (int k=0;k<9;k++) if (map>>(k==8 ? 1 : 10-k)&1) locations|=1u<<k;
         }
        at+=bytes;
    }
    if (!independent) return r;
    uint64_t kbps=(uint64_t)size*8*r.rate/r.samples/1000;
    Box c;
    c.u16((unsigned)std::min<uint64_t>(kbps,8191)<<3);
    c.u8(fscod<<6|ibsid<<1).u8(bsmod<<4|acmod<<1|lfe);
    if (depends) c.u8(depends<<1|locations>>8).u8(locations&0xFF); else c.u8(0);
    if (r.atmos) c.u8(1).u8((unsigned)r.atmos);
    r.config=c.d; r.ok=true;
    return r;
}

inline Bytes audioEntry(const char *type,unsigned channels,unsigned rate,const Bytes &config) {
    return Box().begin(type).zero(6).u16(1).zero(8).u16(channels).u16(16).zero(4).u32(rate<<16).raw(config).end().d;
}

// A player only goes by how many channels a FLAC has. A comment at its start can name others than the usual speakers, and then it has
// to be stored again.
inline bool usualSpeakers(const Track &t) {
    static const char name[]="waveformatextensible_channel_mask=";
    static const unsigned usual[]={4,3,7,0x33,0x37,0x3F,0x70F,0x63F};
    if (!t.channels || t.channels>8) return true;
    const auto said=std::search(t.priv.begin(),t.priv.end(),name,name+sizeof name-1,[](char a,char b) { return tolower((unsigned char)a)==b; });
    if (said==t.priv.end()) return true;
    unsigned mask=(unsigned)strtoul(t.priv.c_str()+(said-t.priv.begin())+sizeof name-1,nullptr,0);
    if (t.channels<7 && (mask&0x600) && !(mask&0x130)) mask=(mask&~0x600u)|0x30;     // beside and behind are the same
    return !mask || mask==usual[t.channels-1];
}

// frame is the first frame of the track. Returns false when AVPlayer has no decoder.
inline bool prepareAudio(Track &t,const uint8_t *frame,size_t size) {
    if (t.packed) return false;
    if (t.codec=="A_AC3" || t.codec=="A_EAC3") {
        AC3 a=parseAC3(frame,size);
        if (!a.ok) return false;
        t.entry=audioEntry(a.enhanced ? "ec-3" : "ac-3",t.channels,a.rate,Box().begin(a.enhanced ? "dec3" : "dac3").raw(a.config).end().d);
        t.codecString=a.enhanced ? "ec-3" : "ac-3";
        t.channelLabel=a.atmos ? std::to_string(a.atmos)+"/JOC" : std::to_string(t.channels);
        t.timescale=a.rate; t.frameSamples=a.samples;
        return true;
    }
    if (t.codec=="A_AAC" && t.priv.size()>=2) {
        static const unsigned rates[]={96000,88200,64000,48000,44100,32000,24000,22050,16000,12000,11025,8000,7350};
        Bits b{(const uint8_t *)t.priv.data(),t.priv.size()};
        unsigned object=b.get(5); if (object==31) object=32+b.get(6);
        unsigned index=b.get(4), rate=index==15 ? b.get(24) : index<13 ? rates[index] : 0;
        if (!b.ok || !rate) return false;
        unsigned n=(unsigned)t.priv.size();
        if (n>64) return false;
        Box e;
        e.full("esds",0,0).u8(3).u8(23+n).u16(1).u8(0).u8(4).u8(15+n).u8(0x40).u8(0x15).u24(0).u32(0).u32(0)
            .u8(5).u8(n).raw(t.priv).u8(6).u8(1).u8(2).end();
        t.entry=audioEntry("mp4a",t.channels,rate,e.d);
        t.codecString="mp4a.40."+std::to_string(object);
        t.channelLabel=std::to_string(t.channels);
        t.timescale=rate; t.frameSamples=1024;
        return true;
    }
    if (t.codec=="A_FLAC" && t.priv.size()>=42 && t.priv.compare(0,4,"fLaC")==0) {
        Bits b{(const uint8_t *)t.priv.data()+8,34};
        b.skip(16); unsigned block=b.get(16); b.skip(48); unsigned rate=b.get(20);
        if (!rate || rate>65535 || !block || !usualSpeakers(t)) return false;
        Bytes info=t.priv.substr(4,38); info[0]=(char)0x80;
        t.entry=audioEntry("fLaC",t.channels,rate,Box().full("dfLa",0,0).raw(info).end().d);
        t.codecString="fLaC"; t.channelLabel=std::to_string(t.channels);
        t.timescale=rate; t.frameSamples=block;
        return true;
    }
    return false;
}

// Sound that was decoded and stored again as FLAC. info is what the encoder says about it.
inline void describeConverted(Track &t,unsigned rate,unsigned channels,unsigned block,const uint8_t *info) {
    t.entry=audioEntry("fLaC",channels,rate>65535 ? 0 : rate,Box().full("dfLa",0,0).u8(0x80).u24(34).raw(bytes(info,34)).end().d);
    t.codecString="fLaC"; t.channelLabel=std::to_string(channels);
    t.timescale=rate; t.frameSamples=block; t.converted=true; t.raised=false;
}
// Sound with four speakers overhead, which FLAC has no room for. Every speaker is named, by its number in ISO 23001-8.
// A name for the whole layout makes Apple's reader give silence.
inline void describeHeight(Track &t,unsigned rate) {
    static const uint8_t places[]={0,1,2,3,4,5,8,9,17,18,20,21};
    Box b;
    b.begin("ipcm").zero(6).u16(1).zero(8).u16(sizeof places).u16(24).zero(4).u32(rate<<16);
    b.full("pcmC",0,0).u8(1).u8(24).end();    // the low byte first
    b.full("chnl",0,0).u8(1).u8(0).raw(bytes(places,sizeof places)).end();
    t.entry=b.end().d;
    t.codecString="ipcm"; t.channelLabel=std::to_string(sizeof places);
    t.flat=t.outChannels; t.outChannels=sizeof places; t.outBits=24;
    t.timescale=rate; t.frameSamples=1; t.converted=t.raised=true;
}

inline Bytes hex(unsigned v,const char *format="%X") { char s[16]; snprintf(s,sizeof s,format,v); return s; }

// How to name pictures that this device stored itself: as every device with HEVC knows it, whatever its encoder says exactly.
// An iPad refused such a film for its description (CoreMediaErrorDomain -15517) without looking at it. Apple's chip goes by the bit
// rate, and calls 1080p with 60 pictures a second level 5.2 when it gets 43 megabits.
inline Bytes plainHEVC(const Track &t) {
    const auto *c=(const uint8_t *)t.priv.data();
    if (t.priv.size()<23) return t.codecString;
    return Bytes((c[1]&31)==1 ? "hvc1.1.6.L" : "hvc1.2.4.L")+std::to_string(c[12]<93 ? 93 : c[12]>153 ? 153 : (int)c[12])+".B0";
}

inline bool prepareVideo(Track &t) {
    if (t.packed || !t.width || !t.height || t.width>16384 || t.height>16384) return false;
    const auto *c=(const uint8_t *)t.priv.data();
    const char *type; Box config;
    bool hevc=t.codec=="V_MPEGH/ISO/HEVC";
    if (hevc && t.priv.size()>=23) {
        // Profile 5 has no standard base layer and needs the Dolby sample entry.
        type=t.dolbyProfile()==5 ? "dvh1" : "hvc1";
        config.begin("hvcC").raw(t.priv).end();
        uint32_t flags=(uint32_t)number(c+2,4), reversed=0;
        for (int i=0;i<32;i++) reversed|=(flags>>i&1u)<<(31-i);
        static const char *spaces[]={"","A","B","C"};
        t.codecString=Bytes("hvc1.")+spaces[c[1]>>6]+std::to_string(c[1]&31)+"."+hex(reversed)+"."+(c[1]&32 ? "H" : "L")+std::to_string(c[12]);
        int last=11; while (last>=6 && !c[last]) last--;
        for (int i=6;i<=last;i++) t.codecString+="."+hex(c[i]);
        if (t.dolbyProfile()==5) t.codecString="dvh1.05."+hex((unsigned)t.dolbyLevel(),"%02u");
    } else if (t.codec=="V_MPEG4/ISO/AVC" && t.priv.size()>=7) {
        type="avc1";
        config.begin("avcC").raw(t.priv).end();
        t.codecString="avc1."+hex((unsigned)number(c+1,3),"%06X");
    } else if (t.codec=="V_AV1" && t.priv.size()>=4 && c[0]==0x81) {
        type="av01";
        config.begin("av1C").raw(t.priv).end();
        char name[24];
        snprintf(name,sizeof name,"av01.%d.%02d%c.%02d",c[1]>>5,c[1]&31,c[2]&0x80 ? 'H' : 'M',c[2]&0x40 ? (c[2]&0x20 ? 12 : 10) : 8);
        t.codecString=name;
    } else return false;
    // Profile 7 needs a second layer AVPlayer cannot decode. DolbyConvert.h can turn it into 8.
    // Otherwise play its HDR10 layer.
    int profile=t.dolbyProfile();
    if (hevc && (profile==5 || profile==8)) {
        Bytes record=t.dolby; record.resize(24,'\0');
        config.begin(profile>7 ? "dvvC" : "dvcC").raw(record).end();
    } else t.dolby.clear();
    if (t.transfer!=2 || t.primaries!=2)
        config.begin("colr").raw("nclx").u16(t.primaries).u16(t.transfer).u16(t.matrix).u8(t.range==2 ? 0x80 : 0).end();
    if (t.displayUnit<4 && t.displayWidth && t.displayHeight) {
        uint64_t h=(uint64_t)t.displayWidth*t.height, v=(uint64_t)t.displayHeight*t.width;
        if (h!=v && h<=UINT32_MAX && v<=UINT32_MAX) config.begin("pasp").u32((uint32_t)h).u32((uint32_t)v).end();
    }
    t.entry=Box().begin(type).zero(6).u16(1).zero(16).u16(t.width).u16(t.height).u32(0x480000).u32(0x480000)
        .zero(4).u16(1).zero(32).u16(24).u16(0xFFFF).raw(config.d).end().d;
    t.timescale=90000;
    return true;
}

inline Bytes initSegment(const std::vector<const Track *> &tracks) {
    Box b;
    b.begin("ftyp").raw("iso6").u32(0).raw("iso6cmfcmp41").end();
    b.begin("moov").full("mvhd",0,0).zero(8).u32(1000).u32(0).u32(0x10000).u16(0x100).zero(10).matrix().zero(24).u32(0xFFFFFFFF).end();
    for (size_t i=0;i<tracks.size();i++) {
        const Track &t=*tracks[i];
        bool video=t.type==1;
        uint64_t w=t.width,h=t.height;
        if (video && t.displayUnit<4 && t.displayWidth && t.displayHeight) w=(uint64_t)t.height*t.displayWidth/t.displayHeight;
        b.begin("trak").full("tkhd",0,7).zero(8).u32((uint32_t)i+1).zero(4).u32(0).zero(8).u16(0).u16(0).u16(video ? 0 : 0x100).u16(0)
            .matrix().u32(video ? (uint32_t)std::min<uint64_t>(w,65535)<<16 : 0).u32(video ? (uint32_t)h<<16 : 0).end();
        unsigned lang=0;
        Bytes code=t.language.size()==3 ? t.language : "und";
        for (char c : code) lang=lang<<5|((unsigned)(c-0x60)&31);
        b.begin("mdia").full("mdhd",0,0).zero(8).u32(t.timescale).u32(0).u16(lang).u16(0).end();
        b.full("hdlr",0,0).u32(0).raw(video ? "vide" : "soun").zero(13).end();
        b.begin("minf");
        if (video) b.full("vmhd",0,1).zero(8).end(); else b.full("smhd",0,0).zero(4).end();
        b.begin("dinf").full("dref",0,0).u32(1).full("url ",0,1).end().end().end();
        b.begin("stbl").full("stsd",0,0).u32(1).raw(t.entry).end();
        b.full("stts",0,0).u32(0).end().full("stsc",0,0).u32(0).end().full("stsz",0,0).u32(0).u32(0).end().full("stco",0,0).u32(0).end();
        b.end().end().end().end();
    }
    b.begin("mvex");
    for (size_t i=0;i<tracks.size();i++) b.full("trex",0,0).u32((uint32_t)i+1).u32(1).zero(12).end();
    b.end().end();
    return std::move(b.d);
}

// How many of the frames after done can be sent before the rest have arrived. They come in the order they are
// decoded, so one that is shown earlier may still follow. With none missing up to a point, none can. step is
// the time between frames.
inline size_t complete(const std::vector<Frame> &frames,size_t done,int64_t shown,double step,size_t least) {
    size_t cut=done;
    if (step<=0) return cut;
    int64_t low=INT64_MAX, high=INT64_MIN;
    for (size_t k=done;k+1<frames.size();k++) {
        low=std::min(low,frames[k].tick); high=std::max(high,frames[k].tick);
        const double from=done ? (double)shown : low-step, count=(double)(k+1-done);
        if (k+1-done>=least && frames[k+1].tick>high && std::abs((high-from)/step-count)<.4) cut=k+1;
    }
    return cut;
}

// Where the cluster starts that has a place in it. p starts at a cluster.
inline size_t clusterOf(const uint8_t *p,size_t n,size_t place) {
    Cursor c(p,n);
    size_t found=0;
    while (c.at<=place && c.at<n) {
        const size_t start=c.at;
        Cursor::Element e;
        if (!c.header(e)) break;
        if (e.id==0x1F43B675) found=start;
        if (e.unknown || e.size>n-c.at) break;
        c.at+=(size_t)e.size;
    }
    return found;
}

// Where to cut from one time to another when any place will do, into about as much each. One piece starts right before near, where the
// film will play from, so that nothing else has to come first.
inline std::vector<double> cuts(double from,double to,double each,double near) {
    std::vector<double> all;
    const double place=near-.5>from && near<to ? near-.5 : from;
    double start=place-std::floor((place-from)/each)*each;
    if (start-from<each/2) start+=each;
    for (;to-start>=each/2;start+=each) all.push_back(start);
    return all;
}

// A piece can start and end anywhere, but its pictures have to start at a keyframe, and its last ones can lean on some that come after
// it. Those from outside are shown in the last hundredth of a second before the piece starts or ends, where nobody sees them: first
// what comes after the end of one piece, then what comes before the start of the next. AVPlayer takes the first picture for the one at
// the start of the piece, so without this it would be seconds off after a jump.
// all is every picture of the piece so far, and some are those to be stored. start and end are in ticks, and units is how many of the
// track's own there are to a tick.
inline void fit(const std::vector<Frame> &all,std::vector<Frame> &some,double units,int64_t start,int64_t end) {
    const int64_t room=450;                          // of 90000 a second
    int64_t last=0;
    for (auto &f : all) if (f.tick<end) last=std::max(last,f.tick);
    for (auto &f : some) {
        const bool early=f.tick<start;
        if (!early && f.tick<end) continue;
        int64_t before=0;
        for (auto &g : all) before+=g.tick<f.tick && (early || g.tick>=end);
        before=std::min(before,room-1);
        f.sample=(early ? llround(start*units)-room : std::max(llround(end*units)-2*room,llround(last*units)+1))+before;
    }
}

// data replaces the shared source for frames that were rewritten. The last picture stays until until, in ticks, if that is later. next is when
// the next picture comes, if somebody knows.
struct Samples { const Track *track; const std::vector<Frame> *frames; const uint8_t *data=nullptr; int64_t until=INT64_MIN, next=INT64_MIN; };
// scale is nanoseconds per Matroska tick.
inline Bytes fragment(uint32_t sequence,const uint8_t *source,double scale,const std::vector<Samples> &tracks) {
    Box b;
    std::vector<size_t> offsets;
    b.begin("styp").raw("msdh").u32(0).raw("msdhmsix").end();
    size_t start=b.d.size();
    b.begin("moof").full("mfhd",0,0).u32(sequence).end();
    for (size_t i=0;i<tracks.size();i++) {
        const Track &t=*tracks[i].track;
        const auto &frames=*tracks[i].frames;
        if (frames.empty()) { offsets.push_back(0); continue; }
        if (t.raised) {
            // Every sample is as long and as large as the next, so that is said once.
            size_t size=0;
            for (auto &f : frames) size+=f.size;
            b.begin("traf").full("tfhd",0,0x020038).u32((uint32_t)i+1).u32(1).u32(t.outChannels*3).u32(0x02000000).end();
            b.full("tfdt",1,0).u64((uint64_t)std::max<int64_t>(0,frames[0].sample)).end();
            b.full("trun",0,1).u32((uint32_t)(size/(t.outChannels*3)));
            offsets.push_back(b.d.size());
            b.u32(0).end().end();
            continue;
        }
        double units=t.timescale*scale/1e9;
        std::vector<int64_t> pts(frames.size());
        // All of them go on the grid or none, or the steps between them would get worse.
        std::vector<int64_t> ticks;
        if (t.type==1 && t.grid.each>0) for (auto &f : frames) if (f.sample<0) ticks.push_back(f.tick);
        const bool even=t.type==1 && t.grid.holds(ticks,scale);
        auto spot=[&](int64_t place) { return llround(t.grid.time(place)*t.timescale/1e9); };
        auto when=[&](int64_t tick) { return even && t.grid.holds({tick},scale) ? spot(t.grid.place(tick*scale)) : llround(tick*units); };
        for (size_t k=0;k<frames.size();k++) pts[k]=std::max<int64_t>(0,frames[k].sample>=0 ? frames[k].sample : when(frames[k].tick));
        // Matroska stores presentation times in decode order. Sorting them gives decode times.
        std::vector<int64_t> dts=pts;
        if (t.type==1) std::sort(dts.begin(),dts.end());
        else if (!t.converted) {
            // Millisecond ticks would click between segments. Keep to the codec's frame grid.
            const int64_t step=t.frameSamples;
            int64_t phase=t.firstTick>=0 ? llround(t.firstTick*units) : 0, slack=llround(t.timescale*.02);
            int64_t snapped=phase+llround((double)(pts[0]-phase)/step)*step;
            if (frames[0].sample<0 && std::abs(snapped-pts[0])<=t.timescale/500) dts[0]=std::max<int64_t>(0,snapped);
            for (size_t k=1;k<dts.size();k++) {
                int64_t next=dts[k-1]+step;
                dts[k]=pts[k]-next>slack ? pts[k] : next;
            }
        }
        int64_t usual=t.type==1 ? (t.defaultDuration ? llround(t.defaultDuration*t.timescale/1e9) : dts.size()>1 ? dts[1]-dts[0] : t.timescale/24) : t.frameSamples;
        // The last one ends where the next begins, also if that is in the next fragment.
        if (t.type==1) {
            const int64_t place=even ? t.grid.place(dts.back()*1e9/t.timescale) : 0;
            if (even && std::abs(spot(place)-dts.back())<=1) usual=spot(place+1)-dts.back();
            const int64_t gap=tracks[i].next==INT64_MIN ? 0 : when(tracks[i].next)-dts.back();
            const bool placed=frames[(size_t)(std::max_element(pts.begin(),pts.end())-pts.begin())].sample>=0;       // by fit, right before that
            // Others may still come before that one, so it counts if it is about as far away as pictures are here. Some files say 24 a
            // second and have 60. Until one farther away the last one stays, but no longer than the film says.
            std::vector<int64_t> steps;
            for (size_t k=dts.size()>8 ? dts.size()-8 : 1;k<dts.size();k++) steps.push_back(dts[k]-dts[k-1]);
            std::sort(steps.begin(),steps.end());
            const int64_t seen=steps.size()<4 ? 0 : steps[(steps.size()-1)/2], near=seen && usual>seen+seen*2/5 ? seen : usual;
            if (placed && gap>0 && gap<usual) usual=gap;
            else if (gap>(even ? usual/2 : 0)) usual=gap<=near+near/2+t.timescale/800 ? gap : std::min(usual,gap);
        }
        b.begin("traf").full("tfhd",0,0x020000).u32((uint32_t)i+1).end();
        b.full("tfdt",1,0).u64((uint64_t)dts[0]).end();
        b.full("trun",1,0x000F01).u32((uint32_t)frames.size());
        offsets.push_back(b.d.size());
        b.u32(0);
        for (size_t k=0;k<frames.size();k++) {
            int64_t duration=k+1<dts.size() ? dts[k+1]-dts[k] : usual;
            if (k+1==dts.size() && tracks[i].until!=INT64_MIN) duration=std::max<int64_t>(duration,when(tracks[i].until)-dts[k]);
            b.u32((uint32_t)std::max<int64_t>(0,duration)).u32((uint32_t)(frames[k].size+t.strip.size()));
            b.u32(t.type!=1 || frames[k].key ? 0x02000000 : 0x01010000);
            b.u32((uint32_t)(int32_t)(t.type==1 ? pts[k]-dts[k] : 0));
        }
        b.end().end();
    }
    b.end();
    size_t total=8;
    for (auto &s : tracks) for (auto &f : *s.frames) total+=f.size+s.track->strip.size();
    b.d.reserve(b.d.size()+total);
    b.begin("mdat");
    for (size_t i=0;i<tracks.size();i++) {
        if (offsets[i]) b.patch(offsets[i],(uint32_t)(b.d.size()-start));
        for (auto &f : *tracks[i].frames) { b.d+=tracks[i].track->strip; b.d.append((const char *)(tracks[i].data ?: source)+f.at,f.size); }
    }
    b.end();
    return std::move(b.d);
}
}
