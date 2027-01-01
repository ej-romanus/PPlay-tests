// How far a film's red and blue lie beside its green: g++ -std=c++20 Aside.cpp
#include "../../Engine/Apple/Shaders/PPAside.h"
#include <cassert>
#include <cmath>
#include <vector>

// A drawing with slanted lines and dots, softened a little, with red and blue moved by a part of a dot and stored in ten bits with colour at half size.
struct Picture {
    static const int W=1280, H=720;
    std::vector<uint16_t> light, colour;
    static float ink(float x,float y) {
        float dark=0;
        for (const float slope : {.3f,-1.4f,4.f}) { const float far=std::fabs(std::fmod(std::fabs(x*slope-y),61.f*std::sqrt(1+slope*slope))/std::sqrt(1+slope*slope)-30); dark=std::max(dark,1/(1+std::exp((far-1.5f)*3))); }
        const float a=std::fmod(x,97.f)-48, b=std::fmod(y,83.f)-41;
        return std::max(dark,1/(1+std::exp((std::sqrt(a*a+b*b)-9)*3)));
    }
    // `parts` is how much of the shift each of the five fields across has.
    Picture(const aside::Shift &by,const std::vector<float> &parts={1,1,1,1,1}) : light(W*H), colour(W*H/2) {
        const float r[2]={by.red[0],by.red[1]}, b[2]={by.blue[0],by.blue[1]};
        std::vector<float> cb(W*H), cr(W*H);
        for (int y=0;y<H;y++) for (int x=0;x<W;x++) {
            const float k=parts[std::clamp((x-(W-aside::Wide)/2)/(aside::Wide/5),0,4)];
            const float red=.78f-.7f*ink(x-k*r[0],y-k*r[1]), green=.66f-.6f*ink(x,y), blue=.58f-.5f*ink(x-k*b[0],y-k*b[1]), l=.2126f*red+.7152f*green+.0722f*blue;
            light[y*W+x]=(uint16_t)((int)std::lround(l*876+64)<<6); cb[y*W+x]=(blue-l)/1.8556f; cr[y*W+x]=(red-l)/1.5748f;
        }
        for (int y=0;y<H/2;y++) for (int x=0;x<W/2;x++) for (int k=0;k<2;k++) {
            const auto &c=k ? cr : cb;
            float sum=0;
            for (int j=0;j<2;j++) for (int i=-1;i<=1;i++) sum+=(i ? 1 : 2)*c[(2*y+j)*W+std::clamp(2*x+i,0,W-1)]/8;
            colour[y*W+2*x+k]=(uint16_t)((int)std::lround(sum*896+512)<<6);
        }
    }
    bool measure(aside::Shift &found) const {
        const aside::Colours film={{1/(876.f*64),-64/876.f},{1/(896.f*64),-512/896.f},{1.5748f,.18733f,.46813f,1.8556f}};
        return aside::measure(light.data(),W,colour.data(),W,W,H,film,found);
    }
};
static bool near(float a,float b,float by) { return std::fabs(a-b)<by; }

int main() {
    aside::Shift found;
    assert(Picture({}).measure(found));
    assert(!found.any());
    const aside::Shift moved={{.55f,.55f},{.45f,-.18f}};
    assert(Picture(moved).measure(found));
    assert(near(found.red[0],.55f,.15f) && near(found.red[1],.55f,.15f) && near(found.blue[0],.45f,.15f) && near(found.blue[1],-.18f,.1f));
    // Fields that say more or less of it, all the same way, are enough. Fields that say the opposite are not.
    assert(Picture(moved,{1,1.42f,.58f,1.42f,.58f}).measure(found));
    assert(near(found.red[0],.55f,.2f) && near(found.red[1],.55f,.2f));
    assert(Picture(moved,{1,-1,.6f,-1,1.4f}).measure(found));
    assert(!found.any());
    // Flat colour says nothing.
    Picture flat({});
    std::fill(flat.light.begin(),flat.light.end(),(uint16_t)(500<<6)); std::fill(flat.colour.begin(),flat.colour.end(),(uint16_t)(512<<6));
    assert(!flat.measure(found));

    // The first picture of a shot is measured, and a few after it. What was found stays while it is much the same.
    aside::Watch watch;
    std::vector<uint8_t> one(320*180,60), other(320*180,120);
    const auto asked=[&](const std::vector<uint8_t> &picture,int times) { int sum=0; for (int i=0;i<times;i++) sum+=watch.wants(picture.data(),320,320,180); return sum; };
    assert(asked(one,1)==1 && asked(one,2)==0 && asked(one,1)==1 && asked(one,20)==1 && asked(one,96*3)==3);
    assert(asked(other,1)==1 && asked(other,2)==0);
    // An answer about the shot before comes too late.
    watch.add(moved,watch.shot()-1); assert(!watch.shift().any());
    watch.add(moved,watch.shot()); assert(watch.shift()==moved);
    aside::Shift little=moved; little.red[0]+=.05f;
    watch.add(little,watch.shot()); assert(watch.shift()==moved);
    watch.add({},watch.shot()); assert(!watch.shift().any());
    watch.add(moved,watch.shot()); assert(watch.shift()==moved);
    // Later on, one picture that says something else is asked about again soon, and only counts if the next says the same.
    assert(asked(other,44)==2 && asked(other,2)==1);
    watch.add({},watch.shot()); assert(watch.shift()==moved);
    assert(asked(other,6)==0 && asked(other,1)==1);
    watch.add(moved,watch.shot()); assert(watch.shift()==moved && asked(other,40)==0);
    watch.add({},watch.shot()); watch.add({},watch.shot()); assert(!watch.shift().any());
    // What was asked before it was cleared isn't taken either.
    const int then=watch.shot();
    watch.clear(); watch.add(moved,then); assert(!watch.shift().any());
}
