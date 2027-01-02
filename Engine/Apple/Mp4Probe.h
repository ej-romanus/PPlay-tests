#pragma once
#include <cstdint>
#include <cstring>
#include <cstddef>
#include <cmath>
#include "../PlaybackPolicy.h"

// Just enough MP4 to tell what kind of video a film has from the start of its header.
namespace mp4 {
inline uint32_t u32(const uint8_t *p) { return (uint32_t)p[0]<<24 | (uint32_t)p[1]<<16 | (uint32_t)p[2]<<8 | p[3]; }
struct Header { bool file=false, found=false; uint64_t at=0; };

// Finds the moov box, or the offset to continue reading from when it comes later.
inline Header locate(const uint8_t *p,size_t n) {
    Header h;
    if (n<16 || memcmp(p+4,"ftyp",4)) return h;
    h.file=true;
    while (h.at<n && n-h.at>=16) {
        const uint8_t *b=p+h.at;
        uint64_t size=u32(b);
        if (!memcmp(b+4,"moov",4)) { h.found=true; return h; }
        if (size==1) size=(uint64_t)u32(b+8)<<32 | u32(b+12);
        if (size<8 || size>UINT64_MAX/2-h.at) { h.file=false; return h; }
        h.at+=size;
    }
    return h;
}

// p starts at the moov box or at one of its tracks, which may be cut short. The video description sits near its start.
inline bool describes(const uint8_t *p,size_t n) { return n>=8 && (!memcmp(p+4,"moov",4) || !memcmp(p+4,"trak",4)); }
inline int dolbyProfile(const uint8_t *p,size_t n) {
    if (!describes(p,n)) return 0;
    uint32_t size=u32(p);
    if (size>=8 && size<n) n=size;
    for (size_t i=12;i+8<=n;i++) {
        if (p[i]!='d' || p[i+1]!='v' || (p[i+2]!='c' && p[i+2]!='v') || p[i+3]!='C') continue;
        uint32_t box=u32(p+i-4);
        int profile=p[i+6]>>1;
        if (box>=12 && box<=64 && p[i+4]==1 && profile>0 && profile<=10) return profile;
    }
    return 0;
}

// Whether a track in Dolby Digital Plus has Atmos. p is the start of its trak box, which may be cut short.
inline bool raised(const uint8_t *p,size_t n) {
    for (size_t i=4;i+4<=n;i++) {
        if (memcmp(p+i,"dec3",4)) continue;
        const uint32_t box=u32(p+i-4);
        if (box<13 || box>256 || box>n-(i-4)) continue;
        const uint8_t *c=p+i+4, *end=p+i-4+box;
        int streams=(c[1]&7)+1;
        c+=2;
        while (streams-- && end-c>=3) c+=(c[2]>>1&15) ? 4 : 3;
        if (end-c>=2 && (c[0]&1) && c[1]) return true;
    }
    return false;
}

// Whether AVPlayer can't play a track that has to be converted then: DTS, TrueHD, or subtitles written in XML. p is as above.
inline bool foreign(const uint8_t *p,size_t n) {
    for (size_t i=4;i+20<=n;i++) {
        if (memcmp(p+i,"stsd",4)) continue;
        const uint8_t *kind=p+i+16;                          // of the first entry, after the version, the count and its size
        for (const char *name : {"dtsc","dtsh","dtsl","dtse","dtsx","mlpa","stpp"}) if (!memcmp(kind,name,4)) return true;
        // DTS can also be there under AAC's name, with its own number inside.
        if (memcmp(kind,"mp4a",4)) return false;
        for (const uint8_t *c=kind+4, *end=p+(n<i+400 ? n : i+400);end-c>=24;c++) {
            if (memcmp(c,"esds",4)) continue;
            c+=8;
            auto enter=[&](int tag) {                        // skips the length, which has up to four bytes
                if (c>=end || *c++!=tag) return false;
                for (int k=0;k<4 && c<end && *c++&0x80;k++) {}
                return true;
            };
            if (!enter(3) || (c+=3)>=end || !enter(4) || c>=end) return false;
            return *c>=0xA9 && *c<=0xAC;
        }
        return false;
    }
    return false;
}

// Whether H.264 allows pictures in two halves of their own, which is how old television is stored. Whole ones can be stored that way
// too, but only this gives away a film whose file says nothing. p is the set of parameters for all pictures. bits gets those of its light,
// if they are there.
inline bool halves(const uint8_t *p,size_t n,int *bits=nullptr) {
    uint8_t raw[256];
    size_t size=0, at=8*4;                                  // what comes before is read as whole bytes
    for (size_t i=0;i<n && size<sizeof raw;i++) if (p[i]!=3 || i<2 || p[i-1] || p[i-2]) raw[size++]=p[i];
    if (size<5 || (raw[0]&31)!=7) return false;
    bool good=true;
    auto bit=[&]() -> unsigned { if (at>=size*8) { good=false; return 0; } const unsigned b=raw[at/8]>>(7-at%8)&1; at++; return b; };
    auto number=[&]() -> unsigned {
        int zeros=0;
        while (good && zeros<31 && !bit()) zeros++;
        unsigned v=1;
        for (int i=0;i<zeros;i++) v=v<<1|bit();
        return v-1;
    };
    number();
    for (int known : {100,110,122,244,44,83,86,118,128,138,139,134,135}) {
        if (raw[1]!=known) continue;
        const unsigned chroma=number();
        if (chroma==3) bit();
        const unsigned more=number();
        if (bits && good && more<7) *bits=8+(int)more;
        number(); bit();
        if (bit()) for (int list=0;list<(chroma==3 ? 12 : 8) && good;list++) {
            if (!bit()) continue;
            int last=8, next=8;
            for (int i=0;i<(list<6 ? 16 : 64) && good;i++) {
                if (next) { const unsigned v=number(); next=(last+(v&1 ? (int)((v+1)/2) : -(int)(v/2))+256)&255; }
                if (next) last=next;
            }
        }
    }
    number();
    const unsigned order=number();
    if (order==0) number();
    else if (order==1) { bit(); number(); number(); const unsigned all=number(); for (unsigned i=0;i<all && good;i++) number(); }
    number(); bit(); number(); number();
    return !bit() && good;
}
// The decoder's setup, as both MP4 and MKV store it.
inline void readSetup(playback::Film &f,const uint8_t *c,size_t n) {
    using Codec=playback::Film::Codec;
    if (f.codec==Codec::H264 && n>=4) {
        const int profile=c[1];
        f.subsampled=profile!=122 && profile!=244;
        const size_t set=n>=8 && (c[5]&31) ? (size_t)c[6]<<8|c[7] : 0;
        int bits=8;
        f.halves=set && set<=n-8 && halves(c+8,set,&bits);
        // Not every decoder for ten bits takes nine. One for eight doesn't take what may have more, even if it hasn't.
        f.bits=profile==110 || profile==122 || profile==244 ? (bits==9 ? 9 : 10) : 8;
    } else if (f.codec==Codec::HEVC && n>=19) {
        f.subsampled=(c[16]&3)==1;
        f.bits=(c[17]&7)+8;
    } else if (f.codec==Codec::AV1 && n>=4) {
        f.bits=c[2]&0x40 ? (c[2]&0x20 ? 12 : 10) : 8;
        f.subsampled=(c[2]&0x0C)==0x0C;
    }
}
inline playback::Film::Light light(unsigned transfer) {
    return transfer==16 ? playback::Film::Light::PQ : transfer==18 ? playback::Film::Light::HLG : playback::Film::Light::SDR;
}
// Whether a picture has to be turned or mirrored, and not only moved or made larger. p is at the name of its track's header.
inline bool turned(const uint8_t *p,size_t n) {
    const size_t at=n>4 && p[4]==1 ? 56 : 44;
    if (n<at+36) return false;
    auto part=[&](int i) { return (int32_t)u32(p+at+4*i)/65536.; };
    return part(0)<0 || part(4)<0 || std::abs(part(1))>.01 || std::abs(part(3))>.01;
}
// How a film's label puts its colours, and the setup of its decoder, which says so too. Points into what was looked at.
struct Told { const uint8_t *setup=nullptr; size_t size=0; bool labelled=false; };
// The first video track. What the cut leaves out stays unknown.
inline playback::Film film(const uint8_t *p,size_t n,Told *told=nullptr) {
    playback::Film f;
    if (!describes(p,n)) return f;
    const uint32_t size=u32(p);
    if (size>=8 && size<n) n=size;
    size_t head=0;                                           // of the track that the search is in
    for (size_t i=12;i+104<=n;i++) {
        if (!memcmp(p+i,"tkhd",4)) head=i;
        if (memcmp(p+i,"stsd",4)) continue;
        const uint8_t *entry=p+i+12, *kind=entry+4;         // version, count, then the first entry
        const uint32_t length=u32(entry);
        using Codec=playback::Film::Codec;
        auto is=[&](const char *name) { return !memcmp(kind,name,4); };
        if (is("avc1") || is("avc3") || is("dva1") || is("dvav")) f.codec=Codec::H264;
        else if (is("hvc1") || is("hev1") || is("dvh1") || is("dvhe")) f.codec=Codec::HEVC;
        else if (is("av01")) f.codec=Codec::AV1;
        else if (is("vp09") || is("vp08") || is("mp4v") || is("encv") || is("apcn") || is("apch")) return f;
        else continue;                                       // sound or subtitles
        f.turned=head && turned(p+head,n-head);
        f.width=entry[32]<<8|entry[33]; f.height=entry[34]<<8|entry[35];
        const uint8_t *end=length>=86 && length<=(size_t)(p+n-entry) ? entry+length : p+n;
        for (const uint8_t *b=entry+86;end-b>=8;) {
            const uint32_t size=u32(b);
            if (size<8 || size>(size_t)(end-b)) break;
            if (!memcmp(b+4,"avcC",4) || !memcmp(b+4,"hvcC",4) || !memcmp(b+4,"av1C",4)) {
                readSetup(f,b+8,size-8);
                if (told) { told->setup=b+8; told->size=size-8; }
            }
            if (!memcmp(b+4,"colr",4) && size>=18 && (!memcmp(b+8,"nclx",4) || !memcmp(b+8,"nclc",4))) {
                const unsigned transfer=(unsigned)(b[14]<<8|b[15]);
                f.light=light(transfer);
                if (told) told->labelled=transfer && transfer!=2;
            }
            b+=size;
        }
        break;
    }
    f.dolby=dolbyProfile(p,n);
    return f;
}
}
