#include "DolbyConvert.h"
#include <cassert>
#include <cstdio>
using mkv::Bytes;
// Stands in for libdovi, which aborts on damaged input, so nothing damaged may reach it.
static int parsed=0;
static bool broken=false;
static Bytes result("\x7c\x01" "converted",11);
static DoviData data;
extern "C" {
DoviRpuOpaque *dovi_parse_unspec62_nalu(const uint8_t *,size_t) { parsed++; return (DoviRpuOpaque *)&parsed; }
int32_t dovi_convert_rpu_with_mode(DoviRpuOpaque *,uint8_t mode) { assert(mode==2); return broken ? -1 : 0; }
const DoviData *dovi_write_unspec62_nalu(DoviRpuOpaque *) { data={(const uint8_t *)result.data(),result.size()}; return &data; }
void dovi_data_free(const DoviData *) {}
void dovi_rpu_free(DoviRpuOpaque *) {}
}
static Bytes unit(int type,const Bytes &body,int layer=0) {
    Bytes nal; nal+=(char)(type<<1|layer>>5); nal+=(char)((layer&31)<<3|1); nal+=body;
    Bytes size; for (int i=3;i>=0;i--) size+=(char)(nal.size()>>(8*i));
    return size+nal;
}
int main() {
    // The body is "123456789", whose CRC-32/MPEG-2 is the published 0x0376E6E7.
    const Bytes good("\x19" "123456789" "\x03\x76\xE6\xE7\x80",15);
    const Bytes slice=unit(1,"picture"), second=unit(63,"layer"), other=unit(1,"other",1), rpu=unit(62,good), done=unit(62,"converted");
    Bytes last,out="kept";
    assert(dolby::convertFrame(slice+second+other+rpu,4,last,out) && out=="kept"+slice+done && parsed==1);
    for (size_t i=2;i<good.size()+2;i++) {
        Bytes bad=rpu; bad[4+i]^=0x21; out.clear();
        assert(dolby::convertFrame(slice+bad,4,last,out) && out==slice+done);
    }
    assert(parsed==1);
    // Missing metadata gets the last frame's, and a second copy is dropped. Settings without a picture stay as they are.
    out.clear(); assert(dolby::convertFrame(slice+second,4,last,out) && out==slice+done);
    out.clear(); assert(dolby::convertFrame(slice+rpu+rpu,4,last,out) && out==slice+done);
    const Bytes settings=unit(33,"settings"); out.clear(); assert(dolby::convertFrame(settings,4,last,out) && out==settings);
    parsed=1;
    broken=true; out.clear();
    assert(dolby::convertFrame(slice+rpu,4,last,out) && out==slice+done && parsed==2);
    last.clear(); out.clear();
    assert(dolby::convertFrame(slice+rpu,4,last,out) && out==slice);
    const Bytes whole=slice+second+rpu;
    for (size_t n=1;n<whole.size();n++) {
        out="kept";
        bool boundary=n==slice.size() || n==slice.size()+second.size();
        assert(dolby::convertFrame(whole.substr(0,n),4,last,out)==boundary && (boundary || out=="kept"));
    }
    mkv::Track t; t.codec="V_MPEGH/ISO/HEVC"; t.type=1; t.width=3840; t.height=2160; t.priv=Bytes(23,'\1');
    t.dolby=Bytes("\1\0\x0E\x37\x60",5);
    assert(t.dolbyProfile()==7 && t.dolbyLevel()==6 && dolby::describeAs8(t));
    assert(t.dolby==Bytes("\1\0\x10\x35\x10",5) && t.dolbyProfile()==8 && t.dolbyLevel()==6 && t.dolbyBase()==1);
    assert(mkv::prepareVideo(t) && t.entry.find("dvvC")!=Bytes::npos && !dolby::describeAs8(t));
    t.dolby=Bytes("\1\0\x0E\x36\x60",5);                     // second layer only
    assert(!dolby::describeAs8(t));
    puts("Dolby Vision profile 7 conversion passed");
}
