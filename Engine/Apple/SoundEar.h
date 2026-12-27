#pragma once
// Listens for voices, so that subtitles can be put where people talk. It keeps how loud their part of the sound was, fifty
// times a second. Syllables make that go up and down a few times a second, and hardly anything else in a film does. What
// comes of it is in Speech.swift.
#include "SoundShape.h"
#include <cmath>
#include <cstdint>
#include <limits>
#include <mutex>
#include <vector>

namespace ear {
constexpr int kPace=50;                       // moments a second
constexpr int64_t kMost=12*3600*kPace;        // no film is longer

// The loudness of each moment of the film in decibels, or NaN where nothing was heard yet. Safe from any thread.
class Memory {
    mutable std::mutex guard;
    std::vector<float> levels;
public:
    void put(int64_t moment,float level) {
        if (moment<0 || moment>=kMost) return;
        std::lock_guard<std::mutex> hold(guard);
        if ((size_t)moment>=levels.size()) levels.resize((size_t)moment+1,std::numeric_limits<float>::quiet_NaN());
        levels[(size_t)moment]=level;
    }
    std::vector<float> all() const { std::lock_guard<std::mutex> hold(guard); return levels; }
};

// One sound track as it goes by. It may jump.
class Ear {
    std::vector<double> parts;                // of each channel
    shape::Filter low, high;
    shape::Filter::State lows, highs;
    double sum=0;
    int count=0;
    int64_t moment=-1;
    static shape::Filter lowPass(double rate,double f) {
        const double w=2*M_PI*std::min(f,rate*.45)/rate, a=std::sin(w)/std::sqrt(2.), c=std::cos(w);
        return shape::Filter::made((1-c)/2,1-c,(1-c)/2,1+a,-2*c,1-a);
    }
public:
    Ear(int rate,const shape::Places &places) : parts(places.size(),0), low(lowPass(rate,2500)), high(shape::Filter::highPass(rate,500)) {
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
        }
    }
};
}
