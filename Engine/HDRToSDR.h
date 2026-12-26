#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <vector>

// Tone mapping on the processor, for small pictures of an HDR film. mpv's software converter cuts HDR off at 100 nits, so
// it is asked for the untouched HDR code values and they are mapped here.
namespace sdr {
constexpr double white=203;                         // nits shown as SDR white, as in BT.2408
inline double pq(double nits) {
    double y=std::pow(std::max(0.,nits)/10000,.1593017578125);
    return std::pow((.8359375+18.8515625*y)/(1+18.6875*y),78.84375);
}
inline double nits(double code) {
    double p=std::pow(std::clamp(code,0.,1.),1/78.84375);
    return 10000*std::pow(std::max(0.,p-.8359375)/(18.8515625-18.6875*p),1/.1593017578125);
}
// BT.2390: leaves the picture alone up to a knee, then rolls `peak` down to SDR white.
inline double roll(double value,double peak) {
    if (peak<=white) return std::min(value,white);
    const double top=pq(peak), limit=pq(white)/top, knee=1.5*limit-.5, e=std::min(1.,pq(value)/top);
    if (e<=knee) return value;
    const double t=(e-knee)/(1-knee), t2=t*t, t3=t2*t;
    return nits(top*((2*t3-3*t2+1)*knee+(t3-2*t2+t)*(1-knee)+(3*t2-2*t3)*limit));
}

class Mapper {
    std::vector<float> _linear, _gain;              // indexed by the top 12 bits of a code
    std::vector<uint8_t> _encode;
public:
    Mapper(bool hlg,double peak) : _linear(4096), _gain(4096), _encode(65536) {
        if (hlg) peak=1000;
        for (int i=0;i<4096;i++) {
            const double v=i/4095.;
            // HLG is relative light: its display curve is applied together with the mapping.
            const double scene=v<=.5 ? v*v/3 : (std::exp((v-.55991073)/.17883277)+.28466892)/12;
            const double light=hlg ? 1000*std::pow(scene,1.2) : nits(v);
            _linear[i]=(float)(hlg ? scene : light/white);
            _gain[i]=_linear[i]>0 ? (float)(roll(light,peak)/white/_linear[i]) : 0;
        }
        for (int i=0;i<65536;i++) _encode[i]=(uint8_t)std::lround(255*std::pow(i/65535.,1/2.2));
    }
    // BT.2020 red, green and blue codes to BGRA. The gain follows the brightest channel so
    // that bright colours keep their hue.
    void pixel(unsigned r,unsigned g,unsigned b,uint8_t *out) const {
        r>>=4; g>>=4; b>>=4;
        const float k=_gain[std::max(r,std::max(g,b))]*65535, x=_linear[r]*k, y=_linear[g]*k, z=_linear[b]*k;
        auto code=[&](float v) { return _encode[(int)std::clamp(v,0.f,65535.f)]; };
        out[0]=code(-.0182f*x-.1006f*y+1.1187f*z);
        out[1]=code(-.1246f*x+1.1329f*y-.0083f*z);
        out[2]=code(1.6605f*x-.5876f*y-.0728f*z);
        out[3]=255;
    }
    void narrow(uint8_t *bgra,int count) const {
        for (int i=0;i<count;i++) pixel(bgra[i*4+2]*257u,bgra[i*4+1]*257u,bgra[i*4]*257u,bgra+i*4);
    }
};
}
