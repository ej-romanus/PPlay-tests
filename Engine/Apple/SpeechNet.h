#pragma once
// Whether somebody speaks, told by a small neural network: Silero VAD 6.3, by the Silero Team, under the MIT License. It takes
// 32 thousandths of a second at a time and remembers what was before. Its 240,000 numbers come from App/Player/Tracks/Speech.bin,
// which scripts/models/speech.py makes from the original. Working it out takes a few thousandths of the time that the sound lasts.
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <memory>
#include <string>
#include <vector>

namespace ear {
constexpr int kRate=16000, kChunk=512, kBefore=64;

class SpeechNet {
    static constexpr int kSize=256, kStep=128, kBands=kSize/2+1, kFrames=4, kState=128;
    // A layer that looks at three moments of the one before. The numbers for one input lie side by side, because each input is
    // added to all outputs at once, which the compiler does several at a time.
    struct Layer { int in=0, out=0, step=1; std::vector<float> weights, bias; };
    Layer layers[4]={{kBands,128,1,{},{}},{128,64,2,{},{}},{64,64,2,{},{}},{64,128,1,{},{}}};
    std::vector<float> into, back, gates, last;     // the memory, and what is made of it
    float lastBias=0;
    std::vector<float> waves;                       // the sound's bands: cosine and sine of each, under a window

    static float half(uint16_t h) {
        const int e=(h>>10)&31, m=h&1023;
        const float v=e ? std::ldexp((float)(1024+m),e-25) : std::ldexp((float)m,-24);
        return h&0x8000 ? -v : v;
    }
    static void add(float *__restrict to,const float *__restrict of,float times,int count) { for (int i=0;i<count;i++) to[i]+=of[i]*times; }
    static float squash(float v) { return 1/(1+std::exp(-v)); }
    SpeechNet() = default;
public:
    struct State {
        float h[kState]={}, c[kState]={}, before[kBefore]={};
    };
    // Nothing for anything but the file that belongs to this.
    static std::shared_ptr<const SpeechNet> made(const void *data,size_t size) {
        std::shared_ptr<SpeechNet> net(new SpeechNet);
        size_t count=0;
        for (auto &l : net->layers) count+=(size_t)(3*l.in*l.out+l.out);
        count+=(size_t)(2*4*kState*kState+4*kState+kState+1);
        const auto *bytes=(const uint8_t *)data;
        if (!bytes || size!=4+2*count || memcmp(bytes,"SPN1",4)) return nullptr;
        bytes+=4;
        auto take=[&](std::vector<float> &to,int many) {
            to.resize((size_t)many);
            for (float &v : to) { v=half((uint16_t)(bytes[0]|bytes[1]<<8)); bytes+=2; }
        };
        for (auto &l : net->layers) { take(l.weights,3*l.in*l.out); take(l.bias,l.out); }
        take(net->into,4*kState*kState); take(net->back,4*kState*kState); take(net->gates,4*kState); take(net->last,kState);
        std::vector<float> one; take(one,1); net->lastBias=one[0];
        net->waves.resize(2*kBands*kSize);
        for (int t=0;t<kSize;t++) for (int k=0;k<kBands;k++) {
            const double window=.5-.5*std::cos(2*M_PI*t/kSize), turn=2*M_PI*((k*t)%kSize)/kSize;
            net->waves[(size_t)(t*2*kBands+k)]=(float)(window*std::cos(turn));
            net->waves[(size_t)(t*2*kBands+kBands+k)]=(float)(window*std::sin(turn));
        }
        return net;
    }

    // How likely it is, from 0 to 1, that somebody speaks at the end of these 512 samples.
    float hear(const float *samples,State &s) const {
        float x[kBefore+kChunk+kBefore], a[kFrames*kBands], b[kFrames*128];
        memcpy(x,s.before,sizeof s.before);
        for (int i=0;i<kChunk;i++) x[kBefore+i]=std::isfinite(samples[i]) ? samples[i] : 0;
        const int end=kBefore+kChunk;
        for (int i=0;i<kBefore;i++) x[end+i]=x[end-2-i];
        memcpy(s.before,x+kChunk,sizeof s.before);
        for (int f=0;f<kFrames;f++) {
            float parts[2*kBands]={};
            for (int t=0;t<kSize;t++) add(parts,&waves[(size_t)(t*2*kBands)],x[f*kStep+t],2*kBands);
            for (int k=0;k<kBands;k++) a[f*kBands+k]=std::sqrt(parts[k]*parts[k]+parts[kBands+k]*parts[kBands+k]);
        }
        int frames=kFrames;
        float *from=a, *to=b;
        for (const Layer &l : layers) {
            const int made=(frames-1)/l.step+1;
            for (int f=0;f<made;f++) {
                float *out=to+f*l.out;
                memcpy(out,l.bias.data(),(size_t)l.out*4);
                for (int k=0;k<3;k++) {
                    const int at=f*l.step+k-1;
                    if (at<0 || at>=frames) continue;
                    for (int i=0;i<l.in;i++) if (const float v=from[at*l.in+i]; v!=0) add(out,&l.weights[(size_t)((k*l.in+i)*l.out)],v,l.out);
                }
                for (int i=0;i<l.out;i++) out[i]=std::max(0.f,out[i]);
            }
            frames=made;
            std::swap(from,to);
        }
        float g[4*kState];
        memcpy(g,gates.data(),sizeof g);
        for (int i=0;i<kState;i++) {
            add(g,&into[(size_t)(i*4*kState)],from[i],4*kState);
            add(g,&back[(size_t)(i*4*kState)],s.h[i],4*kState);
        }
        float sum=lastBias;
        for (int i=0;i<kState;i++) {
            s.c[i]=squash(g[kState+i])*s.c[i]+squash(g[i])*std::tanh(g[2*kState+i]);
            s.h[i]=squash(g[3*kState+i])*std::tanh(s.c[i]);
            sum+=std::max(0.f,s.h[i])*last[(size_t)i];
        }
        return squash(sum);
    }
};

// Brings one channel of any rate to 16,000 samples a second, a few at a time. What is above 8 kHz goes.
class Thinner {
    int up=1, down=1, taps=0;
    std::vector<float> table;                       // for each place between two samples
    std::vector<float> held;
    int64_t place=0;                                // of the next one, in parts of a sample, from held[0]
public:
    explicit Thinner(int rate) {
        int a=std::max(1,rate), b=kRate;
        while (b) { const int r=a%b; a=b; b=r; }
        up=kRate/a; down=std::max(1,rate)/a;
        const double cut=std::min(1.,(double)up/down)*.94, reach=12/cut;
        taps=2*(int)std::ceil(reach);
        table.resize((size_t)(up*taps));
        for (int p=0;p<up;p++) {
            double sum=0;
            for (int i=0;i<taps;i++) {
                const double x=i-taps/2+1-(double)p/up, w=std::abs(x)<reach ? .5+.5*std::cos(M_PI*x/reach) : 0;
                const double v=w*(std::abs(x)<1e-9 ? cut : std::sin(M_PI*cut*x)/(M_PI*x));
                table[(size_t)(p*taps+i)]=(float)v; sum+=v;
            }
            for (int i=0;i<taps;i++) table[(size_t)(p*taps+i)]/=(float)sum;
        }
        reset();
    }
    // Silence before, so that the first to come out stands at the first that went in.
    void reset() { held.assign((size_t)(taps/2-1),0.f); place=0; }
    // How many samples of those that went in haven't had their turn yet.
    int64_t inside() const { return (int64_t)held.size()-(taps/2-1)-place/up; }
    template<typename Give> void add(const float *samples,size_t count,Give give) {
        held.insert(held.end(),samples,samples+count);
        while ((size_t)(place/up+taps)<=held.size()) {
            const float *x=held.data()+place/up, *t=&table[(size_t)((place%up)*taps)];
            float v=0;
            for (int i=0;i<taps;i++) v+=x[i]*t[i];
            give(v);
            place+=down;
        }
        const size_t done=std::min(held.size(),(size_t)(place/up));
        held.erase(held.begin(),held.begin()+(std::ptrdiff_t)done);
        place-=(int64_t)done*up;
    }
};
}
