// The sound options, checked with tones and noise whose loudness and peaks are known.
#include "SoundShape.h"
#include <cassert>
#include <chrono>
#include <cstdio>
#include <functional>
#include <random>
using namespace shape;
using Sound=std::vector<float>;
static double dB(double v) { return 20*std::log10(std::max(1e-9,v)); }
static Sound made(int rate,int channels,double seconds,const std::function<double(double,int)> &f) {
    Sound s;
    for (int i=0;i<(int)(seconds*rate);i++) for (int c=0;c<channels;c++) s.push_back((float)f(i/(double)rate,c));
    return s;
}
static Sound through(Shaper &s,const Sound &x,int channels) { Sound y; s.run(x.data(),x.size()/(size_t)channels,y); return y; }
static double rms(const Sound &s,int channels,int channel,double from,double to,int rate) {
    double sum=0; long n=0;
    for (long i=(long)(from*rate);i<(long)(to*rate) && (size_t)(i*channels+channel)<s.size();i++,n++) sum+=std::pow(s[(size_t)(i*channels+channel)],2);
    return dB(std::sqrt(sum/std::max(1l,n)));
}
// Eight times as many samples, for a second opinion on the peaks between them.
static double truePeak(const Sound &s,int channels,int channel) {
    const long n=(long)s.size()/channels; double most=0;
    for (long i=32;i<n-32;i++) {
        const double a=std::abs(s[(size_t)(i*channels+channel)]);
        most=std::max(most,a);
        if (a<.5) continue;
        for (int p=1;p<8;p++) {
            double v=0;
            for (int k=-31;k<=32;k++) { const double x=p/8.-k; v+=s[(size_t)((i+k)*channels+channel)]*std::sin(M_PI*x)/(M_PI*x)*(.5+.5*std::cos(M_PI*x/33)); }
            most=std::max(most,std::abs(v));
        }
    }
    return most;
}
static double tone(double t,double f) { return std::sin(2*M_PI*f*t); }

int main() {
    std::mt19937 dice(7); std::normal_distribution<double> noise(0,1);
    // The meter agrees with the standard: a 997 Hz tone at -20 on both sides is -20 LUFS, at any rate.
    for (int rate : {44100,48000,96000,192000}) {
        Look l; l.level=true; Shaper s(l,rate,places(2));
        through(s,made(rate,2,5,[](double t,int){ return .1*tone(t,997); }),2);
        assert(std::abs(s.loudness()+20)<.15);
    }
    // Films that are too quiet or too loud end up alike.
    for (double start : {-32.,-26.,-12.}) {
        Look l; l.level=true; Shaper s(l,48000,places(2));
        const double a=std::pow(10,start/20);
        const Sound y=through(s,made(48000,2,60,[&](double t,int){ return a*tone(t,997)*(.8+.2*tone(t,.3)); }),2);
        const double after=rms(y,2,0,50,60,48000)+3.01, want=std::clamp(-20-(start-1.9),-12.,9.)+start-1.9;
        assert(std::abs(after-want)<1);
        assert(std::abs(rms(y,2,0,0,.4,48000)+3.01-start)<3);          // and it gets there slowly
    }
    // Nothing goes over the ceiling, between the samples either, whatever is done to it.
    for (int rate : {44100,48000,96000}) for (int channels : {1,2,6,8}) {
        Look l; l.boost=2; l.voices=l.bass=l.night=true; l.stereo=channels>2;
        Shaper s(l,rate,places(channels));
        const Sound y=through(s,made(rate,channels,2,[&](double t,int c){ return std::clamp((std::fmod(t,.5)<.05 ? .5 : .05)*noise(dice)+.6*tone(t,rate/4.+c*3+.1)*(std::fmod(t,.7)<.3),-1.,1.); }),channels);
        assert(s.channels()==(channels>2 ? 2 : channels) && y.size()==(size_t)(2*rate*s.channels()));
        // The noise differs a little from one C++ library to the next, and so does the highest peak.
        for (int c=0;c<s.channels();c++) assert(truePeak(y,s.channels(),c)<.935);
    }
    {   // More than full volume makes quiet sound louder by just that, and a loud tone stays a clean tone.
        Look l; l.boost=1.5f; Shaper s(l,48000,places(2));
        const Sound y=through(s,made(48000,2,1,[](double t,int){ return .1*tone(t,440); }),2);
        assert(std::abs(rms(y,2,0,.2,1,48000)-dB(.15/std::sqrt(2)))<.02);
        Shaper loud(l,48000,places(2));
        const Sound z=through(loud,made(48000,2,2,[](double t,int){ return .9*tone(t,440); }),2);
        double in=0, other=0;                                          // what is left after taking the tone out
        double a=0,b=0; const long from=48000, n=48000;
        for (long i=0;i<n;i++) { const double v=z[(size_t)((from+i)*2)], w=2*M_PI*440*i/48000.; a+=v*std::cos(w)*2/n; b+=v*std::sin(w)*2/n; }
        for (long i=0;i<n;i++) { const double w=2*M_PI*440*i/48000., e=z[(size_t)((from+i)*2)]-a*std::cos(w)-b*std::sin(w); other+=e*e; in+=z[(size_t)((from+i)*2)]*z[(size_t)((from+i)*2)]; }
        printf("A tone 2.6 dB over the ceiling comes out with %.3f%% distortion\n",100*std::sqrt(other/in));
        assert(std::sqrt(other/in)<.003);
    }
    {   // At night explosions come down and whispers up.
        Look l; l.night=true; Shaper s(l,48000,places(6));
        const Sound x=made(48000,6,12,[&](double t,int c){ return c==3 ? 0 : (t<4 ? .01 : t<8 ? .5 : .01)*tone(t,300+c*40); });
        const Sound y=through(s,x,6);
        const double quiet=rms(y,6,2,2,4,48000)-rms(x,6,2,2,4,48000), loud=rms(y,6,2,6,8,48000)-rms(x,6,2,6,8,48000);
        printf("At night quiet sound gains %.1f dB and loud sound loses %.1f\n",quiet,-loud);
        assert(quiet>3 && loud<-9);
        Shaper hush(l,48000,places(2));
        const Sound h=made(48000,2,2,[&](double,int){ return 3e-5*noise(dice); });
        assert(rms(through(hush,h,2),2,0,1,2,48000)-rms(h,2,0,1,2,48000)<1.5);   // hiss stays hiss
    }
    {   // Speech comes forward, in surround and in stereo.
        Look l; l.voices=true; Shaper s(l,48000,places(6)), t2(l,48000,places(2));
        const Sound y=through(s,made(48000,6,1,[](double t,int c){ return .05*tone(t,c==2 ? 2600 : 700); }),6);
        assert(rms(y,6,2,.2,1,48000)-rms(y,6,0,.2,1,48000)>6);
        const Sound z=through(t2,made(48000,2,1,[](double t,int c){ return .05*tone(t,2600)+(c ? -.05 : .05)*tone(t,700); }),2);
        Sound mid,side; for (size_t i=0;i<z.size();i+=2) { mid.push_back((z[i]+z[i+1])/2); side.push_back((z[i]-z[i+1])/2); }
        assert(rms(mid,1,0,.2,1,48000)-rms(side,1,0,.2,1,48000)>6);
    }
    {   // Mixed down, every channel is still there, the bass channel too.
        for (int channel=0;channel<8;channel++) {
            Look l; l.stereo=true; Shaper s(l,48000,places(8));
            const Sound y=through(s,made(48000,8,.5,[&](double t,int c){ return c==channel ? .2*tone(t,60) : 0; }),8);
            const double left=rms(y,2,0,.1,.5,48000), right=rms(y,2,1,.1,.5,48000), all=10*std::log10(std::pow(10,left/10)+std::pow(10,right/10)), was=dB(.2/std::sqrt(2));
            assert(all>was-3.2 && all<was+.2);
        }
        Look l; l.stereo=true; Shaper s(l,48000,places(2)); assert(s.channels()==2);
    }
    {   // In pieces it is the same as in one go, and a copy carries on where the first left off.
        Look l; l.voices=l.night=l.level=l.bass=true; l.boost=1.3f;
        const Sound x=made(48000,6,6,[&](double t,int c){ return .3*noise(dice)*(std::fmod(t,1)<.3)+.1*tone(t,200+c*70); });
        Shaper whole(l,48000,places(6)), parts(l,48000,places(6));
        const Sound a=through(whole,x,6);
        Sound b; size_t done=0;
        for (size_t step=1;done<x.size()/6;step=step*7%4999+1) {
            const size_t n=std::min(step,x.size()/6-done);
            Shaper copy=parts; copy.run(x.data()+done*6,n,b); parts=copy; done+=n;
        }
        assert(a==b);
    }
    // On the way to the speakers: untouched when off, and every sample in its place when options come and go.
    for (int size : {64,512,1024,4096}) for (bool stereo : {false,true}) {
        const int rate=48000; Live live(rate,places(6));
        const Sound x=made(rate,6,8,[&](double t,int c){ return .2*tone(t,100+c*30)+.02*tone(t,1000); });
        const size_t total=x.size()/6;
        std::vector<Sound> heard(1);                                   // by frame of the film
        Sound out; int begins=0; int64_t reached=0; bool wide=true;
        double jump=0; float before=0; bool have=false; int mixes=0;
        for (size_t at=0;at+(size_t)size<=total;at+=(size_t)size) {
            const double t=at/(double)rate;
            Look l; if (t>1 && t<3) l.night=true; if (t>2 && t<4) l.voices=true; if (t>5 && t<6) { l.stereo=stereo; l.boost=1.2f; }
            const bool changed=live.feed(x.data()+at*6,(size_t)size,l,out,begins);
            if (!changed) { assert(reached==(int64_t)at); if (t>.1 && (t<1 || t>7)) assert(!l.any()); reached+=size; before=x[(at+(size_t)size-1)*6]; have=true; continue; }
            // Nothing missing and nothing twice.
            size_t frames=0;
            const int now=l.stereo && stereo ? 2 : 6;
            for (int channels : {now,6,2}) if (out.size()%(size_t)channels==0) { frames=out.size()/(size_t)channels; if ((int64_t)at+begins==reached && live.channels()==channels) break; }
            const size_t channels=(size_t)(frames ? out.size()/frames : 6);
            wide=channels==6; mixes+=!wide;
            if (frames) {
                assert((int64_t)at+begins==reached);
                if (have && wide) jump=std::max(jump,(double)std::abs(out[0]-before));
                for (size_t n=1;n<frames;n++) if (wide) jump=std::max(jump,(double)std::abs(out[n*channels]-out[(n-1)*channels]));
                before=out[(frames-1)*channels]; have=wide;
            }
            reached+=(int64_t)frames;
        }
        assert(jump<.02);                                              // no clicks: the tone itself moves by .0053 a sample
        assert(reached==(int64_t)(total/(size_t)size*(size_t)size));   // all through at the end
        assert(!stereo || mixes);
    }
    {   // For Apple's hook as many come out as went in, always, and off means the same samples a little later.
        Live live(48000,places(2),true);
        Sound x=made(48000,2,1,[&](double,int){ return .2*noise(dice); }), all, out; int begins=0;
        for (size_t at=0;at<48000;at+=480) { assert(live.feed(x.data()+at*2,480,Look{},out,begins) && out.size()==960 && begins==-Shaper::behind(48000)); all.insert(all.end(),out.begin(),out.end()); }
        const size_t late=(size_t)Shaper::behind(48000)*2;
        assert(std::equal(all.begin()+(long)late,all.end(),x.begin()));
    }
    {   // Quick enough for eight channels at the highest rate.
        Look l; l.voices=l.night=l.level=l.bass=l.stereo=true; l.boost=2; Shaper s(l,192000,places(8));
        const Sound x=made(192000,8,1,[&](double t,int){ return .7*tone(t,997); });
        const auto start=std::chrono::steady_clock::now(); through(s,x,8);
        const double took=std::chrono::duration<double>(std::chrono::steady_clock::now()-start).count();
        Shaper usual(l,48000,places(6)); const Sound z=made(48000,6,1,[&](double t,int){ return .7*tone(t,997); });
        const auto then=std::chrono::steady_clock::now(); through(usual,z,6);
        printf("One second of 7.1 at 192 kHz takes %.0f ms, of 5.1 at 48 kHz %.0f ms\n",took*1000,std::chrono::duration<double>(std::chrono::steady_clock::now()-then).count()*1000);
        assert(took<.5);
    }
    puts("Sound options passed");
}
