#pragma once
// What the sound options do. Both players use this, so a film sounds the same in either.
// With every option off nothing here runs and the sound is left as it is.
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <optional>
#include <vector>

namespace shape {
enum class Place : uint8_t { Left, Right, Centre, Low, LeftBack, RightBack, Back, Other };
using Places=std::vector<Place>;
// The order FLAC and most decoders keep.
inline Places places(int channels) {
    using P=Place;
    switch (channels) {
        case 1: return {P::Centre};
        case 2: return {P::Left,P::Right};
        case 3: return {P::Left,P::Right,P::Centre};
        case 4: return {P::Left,P::Right,P::LeftBack,P::RightBack};
        case 5: return {P::Left,P::Right,P::Centre,P::LeftBack,P::RightBack};
        case 6: return {P::Left,P::Right,P::Centre,P::Low,P::LeftBack,P::RightBack};
        case 7: return {P::Left,P::Right,P::Centre,P::Low,P::Back,P::LeftBack,P::RightBack};
        case 8: return {P::Left,P::Right,P::Centre,P::Low,P::LeftBack,P::RightBack,P::LeftBack,P::RightBack};
        default: return Places((size_t)std::max(0,channels),P::Other);
    }
}

struct Look {
    bool voices=false;      // clearer speech
    bool night=false;       // loud parts softer, quiet ones louder
    bool level=false;       // every film about as loud
    bool bass=false;
    bool stereo=false;      // surround mixed down here instead of by the system
    float boost=1;          // above 1 for more than full volume
    bool any() const { return voices || night || level || bass || stereo || boost>1.001f; }
    bool sameBut(const Look &o) const { return voices==o.voices && night==o.night && level==o.level && bass==o.bass && stereo==o.stereo; }
    bool operator==(const Look &o) const { return sameBut(o) && std::abs(boost-o.boost)<.001f; }
    bool operator!=(const Look &o) const { return !(*this==o); }
};

struct Filter {
    double b0=1,b1=0,b2=0,a1=0,a2=0;
    struct State { double x=0,y=0; };
    double run(State &s,double in) const { const double out=b0*in+s.x; s.x=b1*in-a1*out+s.y; s.y=b2*in-a2*out; return out; }
    static Filter made(double b0,double b1,double b2,double a0,double a1,double a2) { return {b0/a0,b1/a0,b2/a0,a1/a0,a2/a0}; }
    // Robert Bristow-Johnson's formulas.
    static Filter peak(double rate,double f,double q,double dB) {
        const double A=std::pow(10,dB/40), w=2*M_PI*std::min(f,rate*.45)/rate, a=std::sin(w)/(2*q), c=std::cos(w);
        return made(1+a*A,-2*c,1-a*A,1+a/A,-2*c,1-a/A);
    }
    static Filter lowShelf(double rate,double f,double dB) {
        const double A=std::pow(10,dB/40), w=2*M_PI*f/rate, c=std::cos(w), s=std::sin(w)*std::sqrt(2*A);
        return made(A*((A+1)-(A-1)*c+s),2*A*((A-1)-(A+1)*c),A*((A+1)-(A-1)*c-s),(A+1)+(A-1)*c+s,-2*((A-1)+(A+1)*c),(A+1)+(A-1)*c-s);
    }
    static Filter highPass(double rate,double f) {
        const double w=2*M_PI*f/rate, a=std::sin(w)/std::sqrt(2.), c=std::cos(w);
        return made((1+c)/2,-(1+c),(1+c)/2,1+a,-2*c,1-a);
    }
    // The two that ITU-R BS.1770 puts in front of a loudness meter, for any rate.
    static Filter head(double rate) {
        const double K=std::tan(M_PI*1681.974450955533/rate), Q=.7071752369554196, Vh=std::pow(10,3.999843853973347/20), Vb=std::pow(Vh,.4996667741545416), a0=1+K/Q+K*K;
        return {(Vh+Vb*K/Q+K*K)/a0,2*(K*K-Vh)/a0,(Vh-Vb*K/Q+K*K)/a0,2*(K*K-1)/a0,(1-K/Q+K*K)/a0};
    }
    static Filter rumble(double rate) {
        const double K=std::tan(M_PI*38.13547087602444/rate), Q=.5003270373238773, a0=1+K/Q+K*K;
        return {1,-2,1,2*(K*K-1)/a0,(1-K/Q+K*K)/a0};
    }
};

// How loud a film has been so far, by EBU R128: 0.4 second blocks, without the silent and the quiet ones.
class Meter {
    static constexpr int kBins=800;                 // tenths, from -70
    std::array<uint32_t,kBins> bins{};
    std::array<double,4> parts{};                   // the last four tenths of a second
    int filled=0;
public:
    int blocks=0;
    static double loud(double power) { return power>1e-12 ? -.691+10*std::log10(power) : -120; }
    void add(double power) {                        // the mean over a tenth of a second
        parts[(size_t)(filled++&3)]=power;
        if (filled<4) return;
        const double l=loud((parts[0]+parts[1]+parts[2]+parts[3])/4);
        if (l<=-70) return;
        bins[(size_t)std::min(kBins-1,(int)((l+70)*10))]++; blocks++;
    }
    double whole() const {
        auto mean=[&](int from) {
            double sum=0; uint64_t n=0;
            for (int i=std::max(0,from);i<kBins;i++) if (bins[(size_t)i]) { sum+=bins[(size_t)i]*std::pow(10,(i+.5)/100); n+=bins[(size_t)i]; }
            return n ? 10*std::log10(sum/(double)n)-70 : -120;
        };
        const double all=mean(0);
        return all<=-120 ? all : mean((int)((all-10+70)*10));
    }
};

// Copies of it carry on from the same moment.
class Shaper {
    static constexpr int kTaps=32, kBefore=kTaps/2-1, kBetween=7;   // for the peaks between samples
    static constexpr double kTarget=-20, kCeiling=.8913;   // LUFS, and one decibel below full
    Places at;
    int rate=48000, in=2, mixed=2;
    // Loudness
    Filter head, rumble;
    std::vector<std::array<Filter::State,2>> weighted;
    std::vector<double> weight;
    Meter meter;
    double tenth=0; int tenthCount=0;
    double levelNow=0;                              // decibels
    double heard=0;                                 // power, followed for the night mode
    double nightNow=0;
    // Speech and bass
    Filter speech, shelf, clean;
    std::vector<std::array<Filter::State,3>> tone;
    Filter::State middle[2];
    double boostNow=1, gain=1, aim=1;
    int tick=0;
    // Limiter
    int span=0;                                     // frames it looks ahead
    std::vector<float> line;                        // delayed frames
    size_t head_=0;
    std::vector<double> eased;                      // what each moment allows, after release
    std::vector<std::pair<int64_t,double>> lows;     // ascending, for the lowest in the window
    size_t lowsFrom=0;
    double sum=0, last=1, release=0;
    int64_t now=0;
    static const std::array<std::array<float,kTaps>,kBetween> &between() {
        static const auto table=[] {
            std::array<std::array<float,kTaps>,kBetween> t{};
            for (int p=0;p<kBetween;p++) {
                double total=0;
                for (int k=0;k<kTaps;k++) {
                    const double x=(p+1)/(kBetween+1.)-(k-kBefore), w=.5+.5*std::cos(M_PI*x/(kTaps/2+.5));
                    t[(size_t)p][(size_t)k]=(float)(std::abs(x)<1e-9 ? 1 : std::sin(M_PI*x)/(M_PI*x)*w);
                    total+=t[(size_t)p][(size_t)k];
                }
                for (auto &v : t[(size_t)p]) v=(float)(v/total);
            }
            return t;
        }();
        return table;
    }
    size_t frames() const { return line.size()/(size_t)mixed; }
    // Slow decisions, a few hundred times a second.
    void decide() {
        if (look.level) {
            const double wanted=meter.blocks ? std::clamp(kTarget-meter.whole(),-12.,9.)*std::min(1.,meter.blocks/60.) : 0;
            const double step=(meter.blocks<300 ? 1.5 : .4)*32/rate;
            levelNow+=std::clamp(wanted-levelNow,-step,step);
        }
        if (look.night) {
            // Three to one above -30, and quiet speech up to 7 dB louder. What is nearly silent stays that way.
            const double l=Meter::loud(heard)+levelNow, over=l+30;
            const double softened=over<=-5 ? 0 : over<5 ? (over+5)*(over+5)/20 : over;
            nightNow=7*std::clamp((l+65)/15,0.,1.)-softened*2/3;
        }
        aim=std::pow(10,(levelNow+nightNow)/20);
    }
public:
    Look look;
    Shaper(const Look &wanted,int sampleRate,const Places &where)
        : at(where), rate(std::max(8000,sampleRate)), in((int)where.size()), look(wanted) {
        mixed=look.stereo && in>2 ? 2 : in;
        head=Filter::head(rate); rumble=Filter::rumble(rate);
        weighted.resize(at.size()); tone.resize(at.size());
        for (Place p : at) weight.push_back(p==Place::Low ? 0 : p==Place::LeftBack || p==Place::RightBack || p==Place::Back ? 1.41 : 1);
        speech=Filter::peak(rate,2600,.8,3.5); shelf=Filter::lowShelf(rate,95,5); clean=Filter::highPass(rate,75);
        span=rate/200;
        line.assign((size_t)(span+kTaps)*(size_t)mixed,0);
        eased.assign((size_t)span,1); sum=span;
        lows.resize((size_t)span*2+8); lows.clear();
        release=1-std::exp(-1/(.12*rate));
        boostNow=look.boost;
    }
    int channels() const { return mixed; }
    // Frames that what comes out is behind what goes in. The same for every look at one rate.
    int behind() const { return span+kBefore; }
    static int behind(int sampleRate) { return std::max(8000,sampleRate)/200+kBefore; }
    double loudness() const { return meter.whole(); }
    double levelling() const { return levelNow; }
    void setBoost(float to) { look.boost=to; }
    // What was learned about the film, for a fresh start elsewhere in it.
    void learn(const Shaper &o) { if (look.level && o.look.level) { meter=o.meter; levelNow=o.levelNow; aim=gain=std::pow(10,levelNow/20); } }

    void run(const float *x,size_t count,std::vector<float> &out) {
        const bool touched=look.any();
        const size_t start=out.size(), size=frames();
        out.resize(start+count*(size_t)mixed);
        float *to=out.data()+start;
        std::array<double,32> c{};
        const double attack=1-std::exp(-1/(.008*rate)), fall=1-std::exp(-1/(.35*rate)), smooth=1-std::exp(-1/(.006*rate));
        const auto &fir=between();
        for (size_t n=0;n<count;n++,x+=in,to+=mixed,now++) {
            for (int k=0;k<in;k++) c[(size_t)k]=x[k];
            if (touched) {
                if (look.level || look.night) {
                    double power=0;
                    for (int k=0;k<in;k++) if (weight[(size_t)k]>0) {
                        auto &s=weighted[(size_t)k];
                        const double v=rumble.run(s[1],head.run(s[0],c[(size_t)k]));
                        power+=weight[(size_t)k]*v*v;
                    }
                    heard+=(power-heard)*(power>heard ? attack : fall);
                    tenth+=power;
                    if (++tenthCount>=rate/10) { meter.add(tenth/tenthCount); tenth=0; tenthCount=0; }
                }
                if (!(tick++&31)) decide();
                gain+=(aim-gain)*smooth; boostNow+=(look.boost-boostNow)*smooth;
                if (look.voices) speak(c);
                if (look.bass) for (int k=0;k<in;k++) {
                    const Place p=at[(size_t)k];
                    if (p==Place::Left || p==Place::Right || in==1) c[(size_t)k]=shelf.run(tone[(size_t)k][1],c[(size_t)k]);
                    else if (p==Place::Low) c[(size_t)k]*=1.5;
                }
                if (mixed!=in) mix(c);
                const double g=gain*boostNow;
                for (int k=0;k<mixed;k++) c[(size_t)k]*=g;
            }
            // Into the line, and out again as many frames later as it takes to see a peak coming.
            float *slot=line.data()+head_*(size_t)mixed;
            for (int k=0;k<mixed;k++) slot[k]=(float)c[(size_t)k];
            double allowed=1;
            if (touched) {
                float most=0;
                for (int k=0;k<mixed;k++) {
                    float seen[kTaps];
                    size_t i=head_+size-(size_t)(kTaps-1);
                    for (int t=0;t<kTaps;t++,i++) seen[t]=line[(i%size)*(size_t)mixed+(size_t)k];
                    most=std::max(most,std::abs(seen[kBefore]));
                    // Nothing between small samples comes near the ceiling.
                    float near=0; for (float v : seen) near=std::max(near,std::abs(v));
                    if (near>.4f) for (auto &f : fir) { float v=0; for (int t=0;t<kTaps;t++) v+=seen[t]*f[(size_t)t]; most=std::max(most,std::abs(v)); }
                }
                allowed=most>kCeiling ? kCeiling/most : 1;
            }
            // The lowest of the last few moments, eased back slowly, then averaged so that it never jumps.
            while (lows.size()>lowsFrom && lows.back().second>=allowed) lows.pop_back();
            lows.push_back({now,allowed});
            while (lows[lowsFrom].first<now-span) lowsFrom++;
            const double low=lows[lowsFrom].second;
            if (lowsFrom>(size_t)span) { lows.erase(lows.begin(),lows.begin()+(long)lowsFrom); lowsFrom=0; }
            last=std::min(low,last+(1-last)*release);
            if (last>.999999) last=std::min(low,1.);
            double &old=eased[(size_t)(now%span)];
            sum+=last-old; old=last;
            if (now%span==0) { sum=0; for (double v : eased) sum+=v; }
            const double hold=sum/span;
            const float *from=line.data()+((head_+size-(size_t)behind())%size)*(size_t)mixed;
            if (hold>=.9999999) for (int k=0;k<mixed;k++) to[k]=from[k];
            else for (int k=0;k<mixed;k++) to[k]=(float)(from[k]*hold);
            head_=head_+1==size ? 0 : head_+1;
        }
    }
private:
    void speak(std::array<double,32> &c) {
        int centre=-1, left=-1, right=-1;
        for (int k=0;k<in;k++) { if (at[(size_t)k]==Place::Centre) centre=k; if (at[(size_t)k]==Place::Left) left=k; if (at[(size_t)k]==Place::Right) right=k; }
        if (centre>=0) {
            // Films keep speech in the centre.
            auto &s=tone[(size_t)centre];
            c[(size_t)centre]=speech.run(s[0],clean.run(s[2],c[(size_t)centre]))*(in>1 ? 1.33 : 1);
            for (int k=0;k<in;k++) if (k!=centre && at[(size_t)k]!=Place::Low) c[(size_t)k]*=.84;
        } else if (left>=0 && right>=0) {
            // In stereo it is what both sides have in common.
            const double both=(c[(size_t)left]+c[(size_t)right])/2, apart=(c[(size_t)left]-c[(size_t)right])/2*.8;
            const double said=speech.run(middle[0],both)*1.19;
            c[(size_t)left]=said+apart; c[(size_t)right]=said-apart;
        }
    }
    // Keeps the bass channel, which most players drop, and as loud as before. The limiter takes care of the peaks.
    void mix(std::array<double,32> &c) {
        double l=0, r=0;
        for (int k=0;k<in;k++) {
            const double v=c[(size_t)k];
            switch (at[(size_t)k]) {
                case Place::Left: l+=v; break;
                case Place::Right: r+=v; break;
                case Place::LeftBack: l+=v*.7071; break;
                case Place::RightBack: r+=v*.7071; break;
                case Place::Back: l+=v*.5; r+=v*.5; break;
                default: l+=v*.7071; r+=v*.7071;
            }
        }
        c[0]=l; c[1]=r;
    }
};

// Sound that is on its way to the speakers. Options come and go without a click or a lost sample.
class Live {
    int rate=0;
    Places at;
    bool constant=false;
    std::optional<Shaper> current, before;
    int faded=0;
    size_t skip=0;
    std::vector<float> past;                        // the last twentieth of a second, as it came
    size_t length() const { return past.size()/std::max<size_t>(1,at.size()); }
    Shaper fresh(const Look &look) const {
        Shaper s(look,rate,at);
        if (current) s.learn(*current);
        std::vector<float> unused;
        s.run(past.data(),length(),unused);
        return s;
    }
    void remember(const float *x,size_t frames) {
        const size_t most=(size_t)std::max(rate/20,Shaper::behind(rate))*at.size(), size=frames*at.size();
        if (size>=most) past.assign(x+size-most,x+size);
        else { if (past.size()+size>most) past.erase(past.begin(),past.begin()+(long)(past.size()+size-most)); past.insert(past.end(),x,x+size); }
    }
public:
    // constant: as many frames have to come out as went in, so it always runs, a little late.
    Live(int sampleRate,const Places &where,bool constant=false) : rate(sampleRate), at(where), constant(constant) { reset(); }
    bool fits(int sampleRate,const Places &where) const { return rate==sampleRate && at==where; }
    // After a seek.
    void reset() {
        std::optional<Shaper> known;
        if (current) { known.emplace(current->look,rate,at); known->learn(*current); }
        before.reset(); faded=0; skip=0;
        past.assign((size_t)std::max(rate/20,Shaper::behind(rate))*at.size(),0);
        if (constant && !known) known.emplace(Look{},rate,at);
        current=std::move(known);
    }
    int channels() const { return current ? current->channels() : (int)at.size(); }
    // False when it can go on as it came. Else out holds what to play, which begins this many frames after x did.
    bool feed(const float *x,size_t frames,Look wanted,std::vector<float> &out,int &begins) {
        out.clear(); begins=0;
        if (constant) wanted.stereo=false;
        if (!current && !wanted.any()) { remember(x,frames); return false; }
        if (!current) {
            current.emplace(fresh(wanted)); skip=(size_t)current->behind();
            if (current->channels()==(int)at.size()) { before.emplace(fresh(Look{})); faded=0; }
        } else if (current->look!=wanted) {
            if (wanted.any() && current->look.sameBut(wanted)) current->setBoost(wanted.boost);
            else if (!before) {
                Shaper next=fresh(wanted);
                if (next.channels()==current->channels()) { before=std::move(current); faded=0; }
                current.emplace(std::move(next));
            }   // else once this change is through
        }
        begins=-current->behind();
        current->run(x,frames,out);
        const size_t wide=(size_t)current->channels();
        if (before) {
            std::vector<float> old;
            before->run(x,frames,old);
            const int over=rate/30;
            for (size_t n=0;n<frames && faded<over;n++,faded++) {
                const float a=(float)faded/(float)over;
                for (size_t k=0;k<wide;k++) out[n*wide+k]=old[n*wide+k]*(1-a)+out[n*wide+k]*a;
            }
            if (faded>=over) before.reset();
        }
        remember(x,frames);
        if (skip) {
            const size_t gone=std::min(skip,frames);
            out.erase(out.begin(),out.begin()+(long)(gone*wide));
            skip-=gone; begins+=(int)gone;
        }
        if (!constant && !before && !current->look.any()) {
            // What is still on its way through comes straight from the source.
            const size_t left=(size_t)current->behind()*at.size();
            if (!skip) out.insert(out.end(),past.end()-(long)left,past.end());
            else out.insert(out.end(),past.end()-(long)(left-skip*at.size()),past.end());
            current.reset(); skip=0;
        }
        return true;
    }
};
}
