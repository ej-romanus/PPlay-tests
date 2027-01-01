#pragma once
// Listens for voices, so that subtitles can be put where people talk. It keeps how loud their part of the sound was, fifty
// times a second, and what a neural network says to each moment: whether somebody speaks. What comes of it is in Speech.swift.
#include "SoundShape.h"
#include "SpeechNet.h"
#include <cmath>
#include <cstdint>
#include <limits>
#include <mutex>
#include <vector>

namespace ear {
constexpr int kPace=50;                       // moments a second
constexpr int64_t kMost=12*3600*kPace;        // no film is longer

// For each moment of the film how loud it was in decibels, and how likely it is that somebody spoke, from 0 to 1. Both are NaN
// where nothing was heard yet. Safe from any thread.
class Memory {
    mutable std::mutex guard;
    std::vector<float> levels, voices;
    static void put(std::vector<float> &to,int64_t from,int64_t end,float value) {
        from=std::max<int64_t>(0,from); end=std::min(end,kMost);
        if (from>=end) return;
        if ((size_t)end>to.size()) to.resize((size_t)end,std::numeric_limits<float>::quiet_NaN());
        std::fill(to.begin()+from,to.begin()+end,value);
    }
public:
    void put(int64_t moment,float level) { std::lock_guard<std::mutex> hold(guard); put(levels,moment,moment+1,level); }
    void speaks(int64_t from,int64_t end,float likely) { std::lock_guard<std::mutex> hold(guard); put(voices,from,end,likely); }
    std::vector<float> all() const { std::lock_guard<std::mutex> hold(guard); return levels; }
    std::vector<float> spoken() const { std::lock_guard<std::mutex> hold(guard); return voices; }
};

// The network, once somebody has brought it. Without it only the loudness is known.
inline std::shared_ptr<const SpeechNet> &theNet() { static std::shared_ptr<const SpeechNet> net; return net; }

// Hands the network one channel in the pieces that it wants, and keeps what it says.
class Listener {
    std::shared_ptr<const SpeechNet> net=theNet();
    std::unique_ptr<SpeechNet::State> state;
    Thinner thin;
    float chunk[kChunk];
    int full=0;
    double starts=0, next=-1e9;                     // where in the film the chunk begins, and where the next sound should
    const double rate;
    std::vector<float> one;
    void forget(double at) { *state=SpeechNet::State(); thin.reset(); full=0; starts=next=at; }
public:
    explicit Listener(int rate) : thin(rate), rate(rate) { if (net) state=std::make_unique<SpeechNet::State>(); }
    bool works() const { return net!=nullptr; }
    void begin(size_t frames) { one.clear(); one.reserve(frames); }
    void take(float sample) { one.push_back(sample); }
    void done(double at,double lasts,Memory &memory) {
        if (one.empty()) return;
        if (std::abs(at-next)>.05) forget(at);
        // How much of the film passes in one of the network's samples. It may play faster than it was made.
        const double step=lasts*rate/(double)one.size()/kRate;
        thin.add(one.data(),one.size(),[&](float v) {
            chunk[full++]=v;
            if (full<kChunk) return;
            const double ends=starts+kChunk*step;
            memory.speaks((int64_t)std::ceil(starts*kPace-.5),(int64_t)std::ceil(ends*kPace-.5),net->hear(chunk,*state));
            starts=ends; full=0;
        });
        next=at+lasts;
        // Said anew each time, so that small differences don't add up.
        starts=next-(double)thin.inside()*lasts/(double)one.size()-full*step;
    }
};

// One sound track as it goes by. It may jump.
class Ear {
    std::vector<double> parts;                // of each channel
    shape::Filter low, high;
    shape::Filter::State lows, highs;
    double sum=0;
    int count=0;
    int64_t moment=-1;
    Listener listener;
    static shape::Filter lowPass(double rate,double f) {
        const double w=2*M_PI*std::min(f,rate*.45)/rate, a=std::sin(w)/std::sqrt(2.), c=std::cos(w);
        return shape::Filter::made((1-c)/2,1-c,(1-c)/2,1+a,-2*c,1-a);
    }
public:
    Ear(int rate,const shape::Places &places) : parts(places.size(),0), low(lowPass(rate,2500)), high(shape::Filter::highPass(rate,500)), listener(rate) {
        using P=shape::Place;
        bool centre=false, front=false;
        for (P p : places) { centre|=p==P::Centre; front|=p==P::Left || p==P::Right; }
        // Voices are in the middle. Some films have them left and right too, or only there.
        for (size_t c=0;c<parts.size();c++) {
            const bool side=places[c]==P::Left || places[c]==P::Right;
            parts[c]=places[c]==P::Centre ? 1 : side ? (centre ? .35 : .5) : centre || front ? 0 : 1./(double)parts.size();
        }
    }
    int channels() const { return (int)parts.size(); }
    // at is where the first sample is in the film, in seconds, and lasts how much of the film all of them are.
    template<typename Sample> void hear(const Sample *samples,size_t frames,double at,double lasts,Memory &memory,double full=1) {
        if (!frames || !(lasts>0) || !std::isfinite(at)) return;
        const double step=lasts*kPace/(double)frames, begin=at*kPace;
        const int enough=(int)(.8/step);
        const bool listens=listener.works();
        if (listens) listener.begin(frames);
        for (size_t i=0;i<frames;i++,samples+=parts.size()) {
            const auto now=(int64_t)std::floor(begin+(double)i*step);
            if (now!=moment) {
                if (count>enough) memory.put(moment,(float)(10*std::log10(sum/count+1e-8)));
                moment=now; sum=0; count=0;
            }
            double voice=0;
            for (size_t c=0;c<parts.size();c++) if (parts[c]!=0) voice+=parts[c]*(double)samples[c];
            const double heard=low.run(lows,high.run(highs,voice/full));
            sum+=heard*heard; count++;
            if (listens) listener.take((float)(voice/full*.7));
        }
        if (listens) listener.done(at,lasts,memory);
    }
};
}
