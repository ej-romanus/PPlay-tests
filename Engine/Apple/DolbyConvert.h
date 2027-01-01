#pragma once
// Dolby Vision profile 7 (4K Blu-ray) to 8.1, one frame at a time. The second video layer
// goes and the scene metadata is rewritten to suit the HDR10 layer alone.
#include <libdovi/rpu_parser.h>
#include "Matroska.h"

namespace dolby {
// A metadata unit without its header and HEVC's escaping, or nothing if its own checksum doesn't fit.
inline mkv::Bytes bare(const uint8_t *nal,size_t size) {
    mkv::Bytes d;
    for (size_t i=2,zeros=0;i<size;i++) {
        if (zeros>=2 && nal[i]==3) { zeros=0; continue; }
        zeros=nal[i] ? 0 : zeros+1;
        d+=(char)nal[i];
    }
    while (!d.empty() && !d.back()) d.pop_back();
    if (d.size()<8 || d[0]!=0x19 || (uint8_t)d.back()!=0x80) return {};
    uint32_t crc=0xFFFFFFFF;
    for (size_t i=1;i<d.size()-5;i++) {
        crc^=(uint32_t)(uint8_t)d[i]<<24;
        for (int k=0;k<8;k++) crc=crc<<1^(crc>>31 ? 0x04C11DB7 : 0);
    }
    return crc==mkv::number((const uint8_t *)d.data()+d.size()-5,4) ? d : mkv::Bytes();
}
// libdovi aborts the app on some damaged input, so check that first.
inline bool intact(const uint8_t *nal,size_t size) { return !bare(nal,size).empty(); }

// nal is a whole metadata unit. Returns nothing if it cannot be converted.
inline mkv::Bytes convertRPU(const uint8_t *nal,size_t size) {
    mkv::Bytes out;
    if (!intact(nal,size)) return out;
    DoviRpuOpaque *rpu=dovi_parse_unspec62_nalu(nal,size);
    if (!rpu) return out;
    if (!dovi_convert_rpu_with_mode(rpu,2)) if (const DoviData *d=dovi_write_unspec62_nalu(rpu)) {
        if (d->data) out=mkv::bytes(d->data,d->len);
        dovi_data_free(d);
    }
    dovi_rpu_free(rpu);
    return out;
}

// Appends the converted frame. last holds the previous metadata, used if one frame's is damaged or missing,
// as a frame without any would flash between Dolby Vision and plain HDR10.
// Returns false and appends nothing if the frame is not valid.
inline bool convertFrame(const mkv::Bytes &frame,unsigned lengthSize,mkv::Bytes &last,mkv::Bytes &out) {
    const auto *p=(const uint8_t *)frame.data();
    const size_t start=out.size();
    bool described=false, pictured=false;
    auto put=[&](const uint8_t *data,size_t n) {
        for (unsigned i=lengthSize;i--;) out+=(char)(n>>(8*i));
        out.append((const char *)data,n);
    };
    for (size_t at=0;at<frame.size();) {
        if (frame.size()-at<lengthSize) { out.resize(start); return false; }
        size_t n=(size_t)mkv::number(p+at,lengthSize);
        at+=lengthSize;
        if (n<2 || n>frame.size()-at) { out.resize(start); return false; }
        const uint8_t *nal=p+at;
        at+=n;
        int type=nal[0]>>1&63, layer=(nal[0]&1)<<5|nal[1]>>3;
        if (type==62) {
            mkv::Bytes rpu=convertRPU(nal,n);
            if (!rpu.empty()) last=rpu;
            if (!last.empty() && !described) { put((const uint8_t *)last.data(),last.size()); described=true; }
        } else if (type!=63 && !layer) { put(nal,n); pictured|=type<32; }
    }
    if (pictured && !described && !last.empty()) put((const uint8_t *)last.data(),last.size());
    return true;
}

inline unsigned lengthSize(const mkv::Track &t) { return t.priv.size()>=23 ? ((uint8_t)t.priv[21]&3)+1u : 4; }

// Puts a second layer that has a track of its own where the other films have it: inside the frame, before the metadata.
inline void join(mkv::Bytes &frame,unsigned lengthSize,const mkv::Bytes &second,unsigned secondSize) {
    const size_t before=frame.size();
    const auto *p=(const uint8_t *)second.data();
    mkv::Bytes said;
    for (size_t at=0;at+secondSize<=second.size();) {
        const size_t n=(size_t)mkv::number(p+at,secondSize);
        at+=secondSize;
        if (n<2 || n>second.size()-at) { frame.resize(before); return; }
        const bool metadata=(p[at]>>1&63)==62;
        mkv::Bytes &to=metadata ? said : frame;
        const size_t size=metadata ? n : n+2;
        for (unsigned i=lengthSize;i--;) to+=(char)(size>>(8*i));
        if (!metadata) to+="\x7e\1";
        to.append((const char *)p+at,n);
        at+=n;
    }
    frame+=said;
}

// Whether this track is the second layer of that one, which is told about it then.
inline bool belongs(const mkv::Track &t,mkv::Track &first) {
    const char *hevc="V_MPEGH/ISO/HEVC";
    if (t.codec!=hevc || first.codec!=hevc || t.packed || t.dolbyProfile()!=7 || (first.dolbyProfile() && first.dolbyProfile()!=7)) return false;
    first.dolby=t.dolby;
    first.dolby[3]=(char)((uint8_t)first.dolby[3]|1);
    return true;
}

// Describes the track as 8.1. False if this is not a profile 7 track with its own HDR10 layer.
inline bool describeAs8(mkv::Track &t) {
    if (t.codec!="V_MPEGH/ISO/HEVC" || t.priv.size()<23 || t.dolbyProfile()!=7 || ((uint8_t)t.dolby[3]&5)!=5) return false;
    t.dolby[2]=(char)(8<<1|((uint8_t)t.dolby[2]&1));
    t.dolby[3]=(char)((uint8_t)t.dolby[3]&~2);
    t.dolby[4]=0x10;
    return true;
}
}
