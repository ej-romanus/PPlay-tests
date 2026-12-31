// Whether voices are heard where they are, with the network that goes into the app. voice.raw is a made-up voice (flite) that
// says "Where have you been all this time?", 16,000 times a second.
#include "SoundEar.h"
#include <cassert>
#include <cstdio>
#include <fstream>
#include <iterator>
#include <random>
using namespace ear;

static std::string file(const char *name) {
    std::ifstream f(name,std::ios::binary);
    return {std::istreambuf_iterator<char>(f),{}};
}
static std::vector<float> voice;
static double said(double seconds) {
    const double at=seconds*16000;
    const auto i=(size_t)std::max(0.,at);
    return at<0 || i+1>=voice.size() ? 0 : voice[i]+(voice[i+1]-voice[i])*(at-(double)i);
}
// Surround sound with somebody at 2 and at 7 seconds, and a rumble all along.
static std::vector<float> film(int rate,double from,double to) {
    std::vector<float> s;
    for (int64_t i=(int64_t)(from*rate);i<(int64_t)(to*rate);i++) {
        const double t=(double)i/rate, low=.05*std::sin(2*M_PI*60*t);
        for (int c=0;c<6;c++) s.push_back((float)(low+(c==2 ? .6*(said(t-2)+said(t-7)) : 0)));
    }
    return s;
}
static void play(Ear &ear,const std::vector<float> &s,int rate,double at,double speed,size_t frames,Memory &memory) {
    for (size_t i=0;i*6<s.size();i+=frames) {
        const size_t count=std::min(frames,s.size()/6-i);
        ear.hear(&s[i*6],count,at+(double)i/rate*speed,(double)count/rate*speed,memory);
    }
}
static float most(const std::vector<float> &v,double from,double to) {
    float m=0;
    for (auto i=(size_t)(from*50);i<(size_t)(to*50);i++) { assert(i<v.size()); assert(!std::isnan(v[i])); m=std::max(m,v[i]); }
    return m;
}
static double begins(const std::vector<float> &v,double after) {
    for (auto i=(size_t)(after*50);i<v.size();i++) if (v[i]>.5) return (double)i/50;
    return -1;
}

int main() {
    const std::string raw=file("scripts/converter-tests/voice.raw"), numbers=file("App/Player/Tracks/Speech.bin");
    for (size_t i=0;i+1<raw.size();i+=2) voice.push_back((float)(int16_t)((uint8_t)raw[i]|(uint8_t)raw[i+1]<<8)/32768.f);
    assert(voice.size()>20000);
    const shape::Places places=shape::places(6);
    {   // Without the network the loudness is known all the same.
        Memory memory; Ear ear(48000,places);
        play(ear,film(48000,0,4),48000,0,1,1024,memory);
        assert(memory.spoken().empty() && memory.all().size()>190);
    }
    assert(!SpeechNet::made(numbers.data(),numbers.size()-2) && !SpeechNet::made(nullptr,0));
    theNet()=SpeechNet::made(numbers.data(),numbers.size());
    assert(theNet());
    for (int rate : {48000,44100,96000,16000,22050}) for (size_t frames : {256,1536,4800}) {
        Memory memory; Ear ear(rate,places);
        play(ear,film(rate,0,10),rate,0,1,frames,memory);
        const auto v=memory.spoken();
        const double first=begins(v,0), second=begins(v,5);
        if (!(std::abs(first-2.2)<.15 && std::abs(second-first-5)<.08)) { printf("%d %zu: %.2f %.2f\n",rate,frames,first,second); return 1; }
        assert(most(v,.1,1.9)<.5 && most(v,4.2,6.9)<.5 && most(v,2.5,3)>.9);
    }
    {   // Faster than it was made, and from somewhere in the middle.
        Memory memory; Ear ear(48000,places);
        play(ear,film(48000,0,5),48000,0,1,1024,memory);
        play(ear,film(48000,0,5),48000,100,1.25,1024,memory);
        const auto v=memory.spoken();
        assert(std::isnan(v[60*50]) && std::abs(begins(v,100)-102.75)<.2);
    }
    {   // Numbers that are none pass by.
        Memory memory; Ear ear(48000,places);
        std::vector<float> broken(6*4800,std::numeric_limits<float>::quiet_NaN());
        ear.hear(broken.data(),4800,0,.1,memory);
        play(ear,film(48000,.1,5),48000,.1,1,1024,memory);
        assert(most(memory.spoken(),2.5,3)>.9);
    }
    puts("SoundEar: voices are heard where they are");
}
