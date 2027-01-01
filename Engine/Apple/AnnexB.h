#pragma once
// H.264 and HEVC as broadcasts and discs carry it, with a start code before every unit, turned into what MP4 and MKV
// store: every unit after its length, and the decoder's setup on its own.
#include "Matroska.h"

namespace annexb {
using mkv::Bytes;
struct Unit { size_t at,size; };

// What lies between the start codes, without the zeros that can follow a unit.
inline std::vector<Unit> units(const uint8_t *p,size_t n) {
    std::vector<Unit> all;
    size_t from=SIZE_MAX;
    auto close=[&](size_t end) {
        while (end>from && !p[end-1]) end--;
        if (from!=SIZE_MAX && end>from) all.push_back({from,end-from});
    };
    for (size_t i=0;i+3<=n;) {
        if (p[i+2]>1) { i+=3; continue; }
        if (p[i] || p[i+1] || p[i+2]!=1) { i++; continue; }
        close(i);
        from=i+=3;
    }
    close(n);
    return all;
}
inline bool is(const uint8_t *p,size_t n) { return n>=4 && !p[0] && !p[1] && (p[2]==1 || (!p[2] && p[3]==1)); }

// Without the bytes that keep start codes from appearing by chance.
inline Bytes plain(const uint8_t *p,size_t n) {
    Bytes out;
    int zeros=0;
    for (size_t i=0;i<n;i++) {
        if (zeros>=2 && p[i]==3) { zeros=0; continue; }
        zeros=p[i] ? 0 : zeros+1;
        out+=(char)p[i];
    }
    return out;
}
inline unsigned golomb(mkv::Bits &b) {
    int zeros=0;
    while (b.ok && !b.get(1)) if (++zeros>31) b.ok=false;    // no number here is that large
    return b.ok && zeros ? (1u<<zeros)-1+b.get(zeros) : 0;
}

inline int kind(const uint8_t *unit,bool hevc) { return hevc ? unit[0]>>1&63 : unit[0]&31; }
inline bool isSetup(int kind,bool hevc) { return hevc ? kind>=32 && kind<=34 : kind==7 || kind==8; }
// Marks between pictures and stuffing. MP4 has no use for them.
inline bool isPadding(int kind,bool hevc) { return hevc ? kind>=35 && kind<=38 : kind>=9 && kind<=12; }

// The avcC or hvcC record, or nothing if the units don't have it all.
inline Bytes setup(const uint8_t *p,size_t n,bool hevc) {
    std::vector<Bytes> sets[3];
    for (auto &u : units(p,n)) {
        const int k=kind(p+u.at,hevc);
        if (!isSetup(k,hevc)) continue;
        auto &list=sets[hevc ? k-32 : k-7];
        const Bytes one=mkv::bytes(p+u.at,u.size);
        if (std::find(list.begin(),list.end(),one)==list.end()) list.push_back(one);
    }
    mkv::Box b;
    if (!hevc) {
        if (sets[0].empty() || sets[1].empty() || sets[0][0].size()<4 || sets[0].size()>31 || sets[1].size()>255) return {};
        const Bytes &sps=sets[0][0];
        b.u8(1).raw(sps.substr(1,3)).u8(0xFF).u8(0xE0|(unsigned)sets[0].size());
        for (auto &s : sets[0]) b.u16((unsigned)s.size()).raw(s);
        b.u8((unsigned)sets[1].size());
        for (auto &s : sets[1]) b.u16((unsigned)s.size()).raw(s);
        const int profile=(uint8_t)sps[1];
        if (profile==100 || profile==110 || profile==122 || profile==144 || profile==244) {
            const Bytes raw=plain((const uint8_t *)sps.data(),sps.size());
            mkv::Bits bits{(const uint8_t *)raw.data(),raw.size()};
            bits.skip(32); golomb(bits);
            const unsigned chroma=golomb(bits);
            if (chroma==3) bits.get(1);
            const unsigned luma=golomb(bits), colour=golomb(bits);
            if (!bits.ok) return {};
            b.u8(0xFC|chroma).u8(0xF8|luma).u8(0xF8|colour).u8(0);
        }
        return b.d;
    }
    if (sets[0].empty() || sets[1].empty() || sets[2].empty()) return {};
    const Bytes raw=plain((const uint8_t *)sets[1][0].data(),sets[1][0].size());
    if (raw.size()<16) return {};
    mkv::Bits bits{(const uint8_t *)raw.data(),raw.size()};
    bits.skip(16+4);
    const unsigned layers=bits.get(3), nested=bits.get(1);
    bits.skip(96);                               // profile, flags and level, copied below
    unsigned has[8]={},levels[8]={};
    for (unsigned i=0;i<layers;i++) { has[i]=bits.get(1); levels[i]=bits.get(1); }
    if (layers) for (unsigned i=layers;i<8;i++) bits.skip(2);
    for (unsigned i=0;i<layers;i++) bits.skip((has[i] ? 88 : 0)+(levels[i] ? 8 : 0));
    golomb(bits);
    const unsigned chroma=golomb(bits);
    if (chroma==3) bits.get(1);
    golomb(bits); golomb(bits);
    if (bits.get(1)) for (int i=0;i<4;i++) golomb(bits);
    const unsigned luma=golomb(bits), colour=golomb(bits);
    if (!bits.ok) return {};
    b.u8(1).raw(raw.substr(3,12)).u16(0xF000).u8(0xFC).u8(0xFC|chroma).u8(0xF8|luma).u8(0xF8|colour).u16(0)
        .u8((layers+1)<<3|nested<<2|3).u8(3);
    for (int i=0;i<3;i++) {
        b.u8(0x80|(32+(unsigned)i)).u16((unsigned)sets[i].size());
        for (auto &s : sets[i]) b.u16((unsigned)s.size()).raw(s);
    }
    return b.d;
}

// The same record of a film with many bits, with the level that a disc has: 5.1 in the high tier, up to 160 megabits a second. Apple's chip only knows the
// main tier, goes by the bits and calls 1080p level 6, which a device may not want to open. `record` is an hvcC.
inline Bytes asOnDisc(Bytes record) {
    constexpr char Level=(char)153;
    auto *b=(uint8_t *)record.data();
    const size_t n=record.size();
    if (n<23 || b[12]<=153) return record;
    b[1]|=0x20; b[12]=(uint8_t)Level;
    size_t at=23;
    for (int lists=b[22];lists>0 && at+3<=n;lists--) {
        const int k=b[at]&63;
        int sets=b[at+1]<<8|b[at+2];
        for (at+=3;sets>0 && at+2<=n;sets--) {
            const size_t size=(size_t)b[at]<<8|b[at+1], end=std::min(n,at+2+size), tier=k==32 ? 6 : 3;
            int zeros=0;
            // Counted without the bytes that keep start codes from appearing by chance.
            for (size_t i=at+2,plain=0;i<end && (k==32 || k==33);i++) {
                if (zeros>=2 && b[i]==3) { zeros=0; continue; }
                if (plain==tier) b[i]|=0x20;
                if (plain==tier+11) { b[i]=(uint8_t)Level; break; }
                zeros=b[i] ? 0 : zeros+1; plain++;
            }
            at=end;
        }
    }
    return record;
}

// One picture, with every unit after its length in four bytes. Setup that the record has already is left out.
inline Bytes stored(const uint8_t *p,size_t n,bool hevc,const Bytes &record) {
    mkv::Box b;
    b.d.reserve(n+64);
    for (auto &u : units(p,n)) {
        const int k=kind(p+u.at,hevc);
        if (isPadding(k,hevc)) continue;
        if (isSetup(k,hevc) && record.find(mkv::bytes(p+u.at,u.size))!=Bytes::npos) continue;
        b.u32((uint32_t)u.size).d.append((const char *)p+u.at,u.size);
    }
    return b.d;
}

// ADTS, as AAC travels in broadcasts: the two bytes of setup that MP4 stores, or nothing for sound that describes itself further in.
inline Bytes aacSetup(const uint8_t *p,size_t n) {
    if (n<7 || p[0]!=0xFF || (p[1]&0xF6)!=0xF0) return {};
    const unsigned object=(p[2]>>6)+1, rate=p[2]>>2&15, channels=(p[2]&1)<<2|p[3]>>6;
    if (rate>12 || !channels) return {};
    return mkv::Box().u16(object<<11|rate<<7|channels<<3).d;
}
inline size_t aacHeader(const uint8_t *p,size_t n) { return n>=7 && p[0]==0xFF && (p[1]&0xF6)==0xF0 ? (p[1]&1 ? 7 : 9) : 0; }
}
