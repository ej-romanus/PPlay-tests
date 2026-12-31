#include "Mp4Probe.h"
#include <cassert>
#include <string>
#include <vector>
#include <cstdio>
using Bytes=std::vector<uint8_t>;
static Bytes box(const char *name,const Bytes &body) {
    uint32_t n=(uint32_t)body.size()+8;
    Bytes b{(uint8_t)(n>>24),(uint8_t)(n>>16),(uint8_t)(n>>8),(uint8_t)n};
    b.insert(b.end(),name,name+4); b.insert(b.end(),body.begin(),body.end());
    return b;
}
static Bytes operator+(Bytes a,const Bytes &b) { a.insert(a.end(),b.begin(),b.end()); return a; }
static int dolby(const Bytes &b) { return mp4::dolbyProfile(b.data(),b.size()); }
int main() {
    Bytes type=box("ftyp",Bytes(12)), filler=box("mvhd",Bytes(100));
    for (int profile : {4,5,7,8}) {
        Bytes config(24); config[0]=1; config[2]=(uint8_t)(profile<<1);
        Bytes moov=box("moov",filler+box(profile>7 ? "dvvC" : "dvcC",config));
        assert(dolby(moov)==profile);
        Bytes file=type+moov;
        auto h=mp4::locate(file.data(),file.size());
        assert(h.file && h.found && h.at==type.size());
        for (size_t n=0;n<moov.size();n++) { Bytes cut(moov.begin(),moov.begin()+n); int got=dolby(cut); assert(!got || got==profile); }
        for (size_t n=0;n<file.size();n++) { Bytes cut(file.begin(),file.begin()+n); mp4::locate(cut.data(),cut.size()); }
    }
    assert(!dolby(box("moov",filler)) && !dolby(box("mdat",Bytes(64))));
    // The letters alone, inside other data, are not a configuration.
    assert(!dolby(box("moov",Bytes{0,0,0,0,'d','v','c','C',9,9,9,9,9,9,9,9})));
    Bytes late=type+Bytes{0,0,0,1,'m','d','a','t',0,0,0,2,0,0,0,0};   // header after 8 GB of video
    auto h=mp4::locate(late.data(),late.size());
    assert(h.file && !h.found && h.at==type.size()+0x200000000ull);
    Bytes broken=type+Bytes{0,0,0,2,'m','d','a','t',0,0,0,0,0,0,0,0};
    assert(!mp4::locate(broken.data(),broken.size()).file);
    assert(!mp4::locate((const uint8_t *)"\x1a\x45\xdf\xa3            ",16).file);
    // The kind of video, from the first video track's description.
    using Codec=playback::Film::Codec; using Light=playback::Film::Light;
    auto entry=[&](const char *name,int w,int h,const Bytes &boxes) {
        Bytes body(78); body[24]=(uint8_t)(w>>8); body[25]=(uint8_t)w; body[26]=(uint8_t)(h>>8); body[27]=(uint8_t)h;
        return box("moov",filler+box("trak",box("stsd",Bytes{0,0,0,0,0,0,0,1}+box(name,body+boxes))));
    };
    auto film=[](const Bytes &b) { return mp4::film(b.data(),b.size()); };
    Bytes hvcc(23); hvcc[0]=1; hvcc[16]=0xFC|1; hvcc[17]=0xF8|2;
    const Bytes pq=box("colr",Bytes{'n','c','l','x',0,9,0,16,0,9,0}), hlg=box("colr",Bytes{'n','c','l','x',0,9,0,18,0,9,0});
    auto f=film(entry("hvc1",3840,2160,box("hvcC",hvcc)+pq));
    assert(f.codec==Codec::HEVC && f.width==3840 && f.height==2160 && f.bits==10 && f.subsampled && f.light==Light::PQ && !f.dolby);
    assert(film(entry("hvc1",3840,2160,hlg+box("hvcC",hvcc))).light==Light::HLG);
    assert(film(entry("hvc1",3840,2160,box("hvcC",hvcc)+box("colr",Bytes{'n','c','l','c',0,9,0,16,0,9}))).light==Light::PQ);     // as MOV has it
    Bytes dv(24); dv[0]=1; dv[2]=5<<1;
    f=film(entry("dvh1",3840,2160,box("hvcC",hvcc)+box("dvcC",dv))); assert(f.codec==Codec::HEVC && f.dolby==5);
    f=film(entry("avc1",1920,1080,box("avcC",Bytes{1,100,0,40}))); assert(f.codec==Codec::H264 && f.bits==8 && f.light==Light::SDR && f.known());
    assert(film(entry("avc1",1920,1080,box("avcC",Bytes{1,110,0,40}))).bits==10);
    // Phones store what they film on its side, with a note on how to turn it.
    auto way=[&](int a,int b,int c,int d,int version=0) {
        const size_t at=version ? 52 : 40;
        Bytes head(at+44); head[0]=(uint8_t)version;
        const int put[]={a,b,0,c,d,0,1080,0,0x4000};
        for (int i=0;i<9;i++) { head[at+4*i]=(uint8_t)(put[i]>>8); head[at+4*i+1]=(uint8_t)put[i]; }
        Bytes entry(78); entry[24]=7; entry[25]=128; entry[26]=4; entry[27]=56;
        const Bytes sound=box("trak",box("tkhd",Bytes(84))+box("stsd",Bytes{0,0,0,0,0,0,0,1}+box("mp4a",Bytes(120))));
        return box("moov",filler+sound+box("trak",box("tkhd",head)+box("stsd",Bytes{0,0,0,0,0,0,0,1}+box("avc1",entry+box("avcC",Bytes{1,100,0,40})))));
    };
    assert(film(way(0,1,-1,0)).turned && film(way(0,1,-1,0,1)).turned && film(way(-1,0,0,-1)).turned && film(way(-1,0,0,1)).turned);
    assert(!film(way(1,0,0,1)).turned && !film(way(2,0,0,1,1)).turned && film(way(1,0,0,1)).known() && !f.turned);
    // What x264 writes for ten bits, and the same with nine, which not every decoder for ten takes.
    Bytes ten{1,110,0,51,0xFF,0xE1,0,25,0x67,0x6e,0,0x33,0xa6,0xcd,0x94,0x14,0x19,0xb0,0x11,0,0,3,0,1,0,0,3,0,0x30,0x0f,0x18,0x31,0x96};
    assert(film(entry("avc1",1920,1080,box("avcC",ten))).bits==10 && !film(entry("avc1",1920,1080,box("avcC",ten))).halves);
    int bits=0;
    assert(!mp4::halves(ten.data()+8,ten.size()-8,&bits) && bits==10);
    for (size_t n=0;n<ten.size()-8;n++) mp4::halves(ten.data()+8,n,&bits);
    // Whether a label says what the colours are, and where else that stands.
    auto told=[](const Bytes &b) { mp4::Told t; mp4::film(b.data(),b.size(),&t); return t; };
    const auto named=told(entry("hvc1",3840,2160,box("hvcC",hvcc)+pq)), silent=told(entry("hvc1",3840,2160,box("hvcC",hvcc)));
    assert(named.labelled && named.size==hvcc.size() && !silent.labelled && silent.size==hvcc.size());
    assert(!told(entry("hvc1",3840,2160,box("hvcC",hvcc)+box("colr",Bytes{'n','c','l','x',0,2,0,2,0,2,0}))).labelled);
    f=film(entry("av01",1920,1080,box("av1C",Bytes{0x81,4,0x4C,0}))); assert(f.codec==Codec::AV1 && f.bits==10 && f.subsampled);
    assert(!film(entry("vp09",1920,1080,Bytes{})).known() && !film(entry("mp4a",0,0,Bytes(8))).known());
    const Bytes whole=entry("hvc1",3840,2160,box("hvcC",hvcc)+pq);
    for (size_t n=0;n<whole.size();n++) { Bytes cut(whole.begin(),whole.begin()+n); film(cut); }
    // Or from that track alone, when a long sound track before it takes up all of the start.
    Bytes size(78); size[24]=0x0F; size[26]=0x08;
    const Bytes track=box("trak",box("stsd",Bytes{0,0,0,0,0,0,0,1}+box("hvc1",size+box("hvcC",hvcc)+pq+box("dvvC",Bytes{1,0,8<<1}+Bytes(21)))));
    assert(film(track).known() && film(track).light==Light::PQ && film(track).dolby==8 && !film(box("mdat",Bytes(200))).known());
    // Atmos in Dolby Digital Plus: one stream, one with more channels beside it, and none.
    auto atmos=[&](const Bytes &c) { const Bytes b=box("trak",filler+box("ec-3",Bytes(28)+box("dec3",c))); for (size_t n=0;n<b.size();n++) { Bytes cut(b.begin(),b.begin()+n); mp4::raised(cut.data(),cut.size()); } return mp4::raised(b.data(),b.size()); };
    assert(atmos({6,0,32,15,0,1,16}) && atmos({6,0,32,15,2,1,1,16}) && !atmos({6,0,32,15,0}) && !atmos({6,0,32,15,2,1}) && !atmos({6,0,32,15,0,1,0}) && !atmos({6,0,32,15,0,0,0}));
    puts("MP4 inspection passed");
}
