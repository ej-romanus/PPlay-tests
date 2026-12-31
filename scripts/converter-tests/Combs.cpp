#include "Combs.h"
#include <cassert>
#include <cmath>
#include <cstdio>
#include <vector>
// A picture with soft shapes, fine rows and noise, moved to the side, in 8 or 10 bits.
template <class Dot> static std::vector<Dot> picture(int w,int h,double moved,int bits,unsigned seed) {
    std::vector<Dot> p((size_t)w*h);
    const int one=1<<(bits-8);
    for (int y=0;y<h;y++) for (int x=0;x<w;x++) {
        const double at=x-moved;
        double v=110+50*std::sin(at/19)*std::cos(y/23.)+30*(std::fmod(at+y*.5+4000,64)<9)+(y>h/2 && y%6<1 ? 40 : 0);
        seed=seed*1103515245+12345;
        v+=(int)(seed>>16&3)-1.5;
        p[(size_t)y*w+x]=(Dot)std::lround(v*one);
    }
    return p;
}
template <class Dot> static void check(int bits) {
    const int w=640,h=360;
    const auto a=picture<Dot>(w,h,0,bits,1), b=picture<Dot>(w,h,5,bits,2), c=picture<Dot>(w,h,0,bits,3);
    assert(!combs::differ(a.data(),w,w,h,bits) && !combs::differ(b.data(),w,w,h,bits));
    auto weave=[&](std::vector<Dot> one,const std::vector<Dot> &other,int from=0,int to=1<<30) {
        for (int y=1;y<h;y+=2) for (int x=from;x<std::min(w,to);x++) one[(size_t)y*w+x]=other[(size_t)y*w+x];
        return one;
    };
    assert(combs::differ(weave(a,b).data(),w,w,h,bits));
    // Another moment in which nothing moved is only other noise.
    assert(!combs::differ(weave(a,c).data(),w,w,h,bits));
    // Something small that moves counts too.
    assert(combs::differ(weave(a,b,64,128).data(),w,w,h,bits));
    // Upside down, as some decoders hand a picture over.
    assert(!combs::differ(a.data()+(size_t)(h-1)*w,-w,w,h,bits));
    const std::vector<Dot> flat((size_t)w*h,(Dot)(16<<(bits-8)));
    assert(!combs::differ(flat.data(),w,w,h,bits));
    for (int small : {0,1,7,8,9,10}) combs::differ(flat.data(),small,small,small,bits);
}
int main() {
    check<uint8_t>(8);
    check<uint16_t>(10);
    // Two of five pictures, as in films made longer for American television, never are a row: each stays what it is.
    combs::Row row;
    for (int i=0;i<2000;i++) assert(row.take(i%5<2)==(i%5<2));
    // Real television is one, and then also what can't be told. After ten seconds of whole pictures it was only something before the film.
    for (int i=0;i<11;i++) row.take(true);
    assert(!row.take(false));
    for (int i=0;i<12;i++) row.take(true);
    int still=0;
    while (row.take(false)) still++;
    assert(still==249 && !row.take(false));
    puts("Combs passed");
}
