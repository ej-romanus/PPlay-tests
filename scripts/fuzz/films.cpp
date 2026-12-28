// Damaged and made-up films, for clang's fuzzer: whatever a file says, reading it may give nonsense but never touch memory that
// isn't its own, run without end or count past what a number holds. scripts/fuzz.sh runs it. The first byte picks the reader.
#include "DolbyStore.h"
#include "AnnexB.h"
#include "Mp4Lines.h"
#include "Mp4Probe.h"
#include "Places.h"
#include "SpokenStyles.h"
#include "../HDRKeyframes.h"
#include <cassert>
using mkv::Bytes;
extern "C" {                            // libdovi is only in the app
DoviRpuOpaque *dovi_parse_unspec62_nalu(const uint8_t *,size_t) { return nullptr; }
int32_t dovi_convert_rpu_with_mode(DoviRpuOpaque *,uint8_t) { return -1; }
const DoviData *dovi_write_unspec62_nalu(DoviRpuOpaque *) { return nullptr; }
void dovi_data_free(const DoviData *) {}
void dovi_rpu_free(DoviRpuOpaque *) {}
}

static void track(const uint8_t *p,size_t n) {
    mkv::Track t=mkv::parseTrack(p,n), other=t;
    mkv::learnStyles(t);
    mkv::cue(t,Bytes((const char *)p,n),1,2);
    dolby::belongs(t,other); dolby::describeAs8(other);
    mkv::startable(t,p,n,true);
    mkv::prepareAudio(t,p,n);
    if (mkv::prepareVideo(t)) { mkv::plainHEVC(t); mkv::initSegment({&t}); }
}
static void clusters(const uint8_t *p,size_t n) {
    mkv::Track first; first.number=1; first.codec="V_MPEGH/ISO/HEVC"; first.priv=Bytes(23,'\3');
    for (bool mends : {false,true}) {
        uint64_t need=0; size_t blocks=0;
        mkv::walk(p,n,need,[&](const mkv::Block &b) {
            for (auto &f : b.frames) assert(f.first<=n && f.second<=n-f.first);
            return ++blocks<4096;
        },mends);
    }
    for (bool deep : {false,true}) mkv::glance(p,n,first,deep);
    int64_t when=0;
    mkv::findCluster(p,n,0,INT64_MAX,&when);
    mkv::clusterOf(p,n,n/2);
}
static void index(const uint8_t *p,size_t n) {
    mkv::parseCues(p,n,1); mkv::parseChapters(p,n);
    std::vector<int64_t> ticks;
    for (size_t i=0;i+8<=n && i<800;i+=8) ticks.push_back((int64_t)(mkv::number(p+i,8)>>2));
    mkv::frameDuration(ticks,1e6);
}
static void units(const uint8_t *p,size_t n) {
    for (bool hevc : {false,true}) { const Bytes made=annexb::setup(p,n,hevc); annexb::stored(p,n,hevc,made); }
    annexb::aacSetup(p,n); annexb::aacHeader(p,n);
    const Bytes frame((const char *)p,n);
    for (unsigned size=1;size<=4;size++) {
        Bytes last="said", out, second, said, joined=frame;
        dolby::convertFrame(frame,size,last,out);
        dolby::splitFrame(p,n,size,second,said);
        dolby::join(joined,4,frame,size);
    }
}
// The checksum is made right, because next to nothing gets past it by chance.
static void recipe(const uint8_t *p,size_t n) {
    Bytes d="\x19"+Bytes((const char *)p,n);
    uint32_t crc=0xFFFFFFFF;
    for (size_t i=1;i<d.size();i++) { crc^=(uint32_t)(uint8_t)d[i]<<24; for (int k=0;k<8;k++) crc=crc<<1^(crc>>31 ? 0x04C11DB7 : 0); }
    for (int i=3;i>=0;i--) d+=(char)(crc>>(8*i));
    d+='\x80';
    Bytes unit("\x7c\x01",2); int zeros=0;
    for (char c : d) { if (zeros>=2 && (uint8_t)c<4) { unit+='\3'; zeros=0; } unit+=c; zeros=c ? 0 : zeros+1; }
    dolby::Recipe found;
    if (dolby::readRecipe((const uint8_t *)unit.data(),unit.size(),found)==dolby::Read::New) {
        static dolby::Tables tables;
        dolby::fill(found,true,tables);
    }
}
static void table(const uint8_t *p,size_t n) {
    const auto read=[&](int64_t at,int64_t count) {
        if (at<0 || count<0 || (uint64_t)at>=n) return Bytes();
        return Bytes((const char *)p+at,std::min<uint64_t>((uint64_t)count,n-(size_t)at));
    };
    const auto found=hdrframes::readTable(read,(int64_t)n);
    if (!found.keys.empty()) hdrframes::readRun(found,0,INFINITY,INFINITY,p,n);
}
static void header(const uint8_t *p,size_t n) {
    mp4::locate(p,n); mp4::dolbyProfile(p,n); mp4::raised(p,n); mp4::foreign(p,n); mp4::halves(p,n); mp4::film(p,n);
}
static void subtitles(const uint8_t *p,size_t n,const char *codec) {
    std::vector<lines::Line> out; lines::Reader r(codec);
    r.begin(0); r.read(p,n/2,1000,2000,out); r.read(p+n/2,n-n/2,3000,2000,out); r.end(9000,out);
}
static void words(const uint8_t *p,size_t n) {
    const Bytes text((const char *)p,n);
    spoken_not(text.c_str(),text.c_str());
    uint64_t from=0,size=0;
    places::find(places::mark()+text,5,from,size); places::name(text);
}

extern "C" int LLVMFuzzerTestOneInput(const uint8_t *data,size_t size) {
    if (!size) return 0;
    const uint8_t *p=data+1; const size_t n=size-1;
    switch (data[0]%12) {
        case 0: track(p,n); break;
        case 1: clusters(p,n); break;
        case 2: index(p,n); break;
        case 3: units(p,n); break;
        case 4: recipe(p,n); break;
        case 5: header(p,n); break;
        case 6: subtitles(p,n,"S_MP4/wvtt"); break;
        case 7: subtitles(p,n,"S_MP4/stpp"); break;
        case 8: subtitles(p,n,"S_MP4/c608"); break;
        case 9: words(p,n); break;
        case 10: mkv::parseAC3(p,n); break;
        case 11: table(p,n); break;
    }
    return 0;
}
