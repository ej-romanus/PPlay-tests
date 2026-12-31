#undef NDEBUG
#include "AnnexB.h"
#include <cassert>
#include <cstdio>
using annexb::Bytes;

static Bytes hex(const char *text) {
    Bytes b;
    for (unsigned one;sscanf(text,"%2x",&one)==1;text+=2) b+=(char)one;
    return b;
}
static const uint8_t *at(const Bytes &b) { return (const uint8_t *)b.data(); }

int main() {
    const Bytes code("\0\0\1",3), longCode("\0\0\0\1",4);
    // What x264 wrote for 720p, with an escaped zero in it.
    const Bytes sps=hex("6764001facd9405005bb011000003e90000bb800f1831960"), pps=hex("68ef8fcb"), slice=hex("65888400ff"), end=hex("09f0");
    const Bytes stream=longCode+end+longCode+sps+code+pps+code+slice+Bytes("\0\0",2);
    assert(annexb::is(at(stream),stream.size()) && !annexb::is(at(sps),sps.size()) && !annexb::is(at(code),2));
    auto units=annexb::units(at(stream),stream.size());
    assert(units.size()==4 && units[1].size==sps.size() && units[3].size==slice.size());
    const Bytes record=annexb::setup(at(stream),stream.size(),false);
    assert(record.compare(0,6,Bytes("\1\x64\0\x1F\xFF\xE1",6))==0);
    assert(record.find(sps)!=Bytes::npos && record.find(pps)!=Bytes::npos);
    assert(record.size()==6+2+sps.size()+1+2+pps.size()+4 && (uint8_t)record[record.size()-4]==0xFD);        // 4:2:0
    // Only the picture is left, after its length.
    assert(annexb::stored(at(stream),stream.size(),false,record)==Bytes("\0\0\0\5",4)+slice);
    // Setup that changed stays.
    Bytes other=pps; other[2]^=1;
    const Bytes changed=code+other+code+slice;
    assert(annexb::stored(at(changed),changed.size(),false,record)==Bytes("\0\0\0\4",4)+other+Bytes("\0\0\0\5",4)+slice);
    assert(annexb::setup(at(changed),changed.size(),false).empty());

    // HEVC, 10 bits, as x265 writes it.
    const Bytes vps=hex("40010c01ffff02200000030090000003000003001e959809"), hsps=hex("42010102200000030090000003000003001ea00a080b9f659593"), hpps=hex("4401c172b46240");
    const Bytes hevc=longCode+vps+longCode+hsps+longCode+hpps;
    for (size_t n=0;n<hevc.size();n++) annexb::setup(at(hevc),n,true);
    const Bytes one=annexb::setup(at(hevc),hevc.size(),true);
    assert(one.empty() || (one[0]==1 && one.find(vps)!=Bytes::npos && one.find(hpps)!=Bytes::npos && one.compare(1,5,Bytes("\2\x20\0\0\0",5))==0));
    assert(!one.empty());

    // A film with many bits says what a disc says, in the record and in both units that repeat it: the high tier's level 5.1. The rest stays, also the
    // bytes that keep start codes away.
    auto level=[](Bytes of,int to) { of[of.size()-(of[0]==0x40 ? 4 : 9)]=(char)to; return of; };
    auto high=[&](Bytes of) { of=level(of,153); of[of[0]==0x40 ? 6 : 3]|=0x20; return of; };
    const Bytes loud=longCode+level(vps,186)+longCode+level(hsps,186)+longCode+hpps, plainly=annexb::setup(at(loud),loud.size(),true), disc=annexb::asOnDisc(plainly);
    assert((uint8_t)plainly[12]==186 && plainly[1]==2 && (uint8_t)disc[12]==153 && disc[1]==0x22 && disc.size()==plainly.size());
    assert(disc.find(high(vps))!=Bytes::npos && disc.find(high(hsps))!=Bytes::npos && disc.find(hpps)!=Bytes::npos);
    assert(annexb::setup(at(longCode+high(vps)+longCode+high(hsps)+longCode+hpps),(longCode+vps+longCode+hsps+longCode+hpps).size(),true)==disc);
    assert(annexb::asOnDisc(one)==one && annexb::asOnDisc(disc)==disc && annexb::asOnDisc("").empty());
    for (size_t n=0;n<plainly.size();n++) annexb::asOnDisc(plainly.substr(0,n));

    // AAC: 48 kHz, two channels, low complexity.
    const Bytes adts=hex("fff14c80017ffc");
    assert(annexb::aacSetup(at(adts),adts.size())==hex("1190") && annexb::aacHeader(at(adts),adts.size())==7);
    assert(annexb::aacSetup(at(adts),6).empty() && annexb::aacSetup(at(slice),slice.size()).empty());
    for (size_t n=0;n<stream.size();n++) { annexb::setup(at(stream),n,false); annexb::stored(at(stream),n,false,record); }

    // A number that begins with more noughts than any has is damage, not a number.
    const Bytes noughts("\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF",10);
    mkv::Bits damaged{at(noughts),noughts.size()};
    assert(annexb::golomb(damaged)==0 && !damaged.ok);
    puts("H.264 and HEVC from broadcasts passed");
}
