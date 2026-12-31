// What is left out of a film's black bars: g++ -std=c++20 Bars.cpp
#include "../../Engine/Apple/Shaders/PPBars.h"
#include <cassert>
#include <vector>

struct Picture {
    int width, height; bool deep;
    std::vector<uint8_t> light, colour;
    Picture(int w,int h,bool ten) : width(w), height(h), deep(ten), light((size_t)w*h*(ten ? 2 : 1)), colour((size_t)w*h/2*(ten ? 2 : 1)) { fill(0,0,w,h,16,128); }
    void put(std::vector<uint8_t> &to,size_t at,int value) { if (deep) ((uint16_t *)to.data())[at]=(uint16_t)(value<<8); else to[at]=(uint8_t)value; }
    void fill(int left,int top,int right,int bottom,int y,int c) {
        for (int j=top;j<bottom;j++) for (int i=left;i<right;i++) { put(light,(size_t)j*width+i,y); put(colour,(size_t)(j/2)*width+i,c); }
    }
    bars::Cut see(bars::Watch &watch,double ratio) const {
        const size_t row=(size_t)width*(deep ? 2 : 1);
        const changes::Plane p[2]={{light.data(),row,(size_t)width,(size_t)height},{colour.data(),row,(size_t)width,(size_t)height/2}};
        return watch.see(p,deep,ratio,ratio);
    }
};
int main() {
    const double ratio=1361/1080.;
    for (const bool deep : {false,true}) {
        Picture wide(1920,1080,deep);
        wide.fill(0,138,1920,942,90,120);
        bars::Watch watch;
        bars::Cut cut;
        for (int i=0;i<40;i++) cut=wide.see(watch,ratio);
        assert(!cut.any());                         // not at once
        for (int i=0;i<20;i++) cut=wide.see(watch,ratio);
        const int left=1080-cut.top-cut.bottom;
        assert(cut.any() && !cut.left && !cut.right && cut.top<=130 && cut.bottom<=130 && left%16==0 && left<=864 && cut.top%2==0);
        for (const int at : {cut.top,cut.top+left}) assert(std::fabs(at*ratio-std::round(at*ratio))<=.26);
        // Black pictures change nothing, and neither does what compression leaves.
        assert(Picture(1920,1080,deep).see(watch,ratio)==cut);
        Picture dirty=wide; dirty.fill(100,20,140,60,19,127);
        assert(dirty.see(watch,ratio)==cut);
        // Words below the film, or a colour that is as dark as black. The same picture goes through whole already.
        for (const int tint : {128,140}) {
            Picture words=wide; words.fill(900,1040,1000,1060,tint==128 ? 180 : 16,tint);
            bars::Watch copy=watch;
            assert(!words.see(copy,ratio).any());
            for (int i=0;i<40;i++) assert(!wide.see(copy,ratio).any());
            for (int i=0;i<80;i++) cut=wide.see(copy,ratio);
            assert(cut.any());
        }
        // An old series between two bars.
        Picture old(1440,1080,deep);
        old.fill(180,0,1260,1080,60,130);
        bars::Watch beside;
        for (int i=0;i<60;i++) cut=old.see(beside,1);
        assert(cut.left && cut.right && !cut.top && !cut.bottom && (1440-cut.left-cut.right)%16==0 && cut.left<=172 && cut.right<=172 && 1440-cut.left-cut.right<1120);
        // Hardly any, and none at all.
        Picture thin(1920,1080,deep); thin.fill(0,20,1920,1060,90,120);
        Picture whole(1920,1080,deep); whole.fill(0,0,1920,1080,90,120);
        bars::Watch a, b;
        for (int i=0;i<100;i++) assert(!thin.see(a,ratio).any() && !whole.see(b,ratio).any());
        // A studio's sign has smaller bars than the film after it.
        Picture sign(1920,1080,deep); sign.fill(0,60,1920,1020,90,120);
        bars::Watch later;
        for (int i=0;i<60;i++) cut=sign.see(later,ratio);
        const int before=cut.top;
        assert(before);
        for (int i=0;i<120;i++) cut=wide.see(later,ratio);
        assert(cut.top>before);
    }
    // Whatever the screen, what is left has the film in it.
    for (int black=0;black<420;black+=7) for (double by=.5;by<3;by+=.0137) {
        int first, last;
        bars::choose(1080,black,black,by,first,last);
        assert(first>=0 && last>=0 && first<=std::max(0,black-8) && last<=std::max(0,black-8) && first%2==0 && last%2==0);
    }
}
