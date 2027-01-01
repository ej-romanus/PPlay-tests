#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include "PPChanges.h"

// The black above and below a film, or beside it, is a fifth to a quarter of its pictures, and shaders and networks work on that as long as on
// anything else. So it is left out before them, and stays black. Every picture is looked at first: one that has something there goes through whole.
namespace bars {

// How many dots are left out at each side.
struct Cut {
    int left=0, top=0, right=0, bottom=0;
    bool any() const { return left || top || right || bottom; }
    bool operator==(const Cut &o) const { return left==o.left && top==o.top && right==o.right && bottom==o.bottom; }
    long rest(int width,int height) const { return (long)(width-left-right)*(height-top-bottom); }
};

// Black is 16 of 255 in a film, and compression leaves a little on it. Colour is around 128.
constexpr int Black=20, Tint=3;
// So many dots of the black stay, so that a network sees at the film's edge what it saw before.
constexpr int Beside=8;

// Whether the dots of a plane from `left` to `right` are black, in the rows from `top` to `bottom`.
inline bool isBlack(const changes::Plane &p,bool colour,bool deep,size_t left,size_t top,size_t right,size_t bottom) {
    if (left>=right) return true;
    for (size_t y=top;y<bottom;y++) {
        unsigned most=0, least=65535;
        const uint8_t *row=p.dots+y*p.row;
        // The compiler makes sixteen of these at a time.
        if (deep) { const uint16_t *at=(const uint16_t *)row; uint16_t a=0, b=65535; for (size_t x=left;x<right;x++) { a=std::max(a,at[x]); b=std::min(b,at[x]); } most=a>>8; least=b>>8; }
        else { uint8_t a=0, b=255; for (size_t x=left;x<right;x++) { a=std::max(a,row[x]); b=std::min(b,row[x]); } most=a; least=b; }
        if (colour ? most>128+Tint || least<128-Tint : most>Black) return false;
    }
    return true;
}
inline bool isBlack(const changes::Plane (&p)[2],bool deep,const Cut &cut) {
    for (int i=0;i<2;i++) {
        const size_t down=i ? 2 : 1, wide=p[i].across, high=p[i].rows, top=cut.top/down, bottom=high-cut.bottom/down;
        // Colour has both of its values beside each other for every two dots, so it is as wide as the film.
        if (!isBlack(p[i],i,deep,0,0,wide,top) || !isBlack(p[i],i,deep,0,bottom,wide,high) ||
            !isBlack(p[i],i,deep,0,top,cut.left,bottom) || !isBlack(p[i],i,deep,wide-cut.right,top,wide,bottom)) return false;
    }
    return true;
}

// How much is black at each side. A picture that is black for more than two fifths says nothing.
inline bool around(const changes::Plane (&p)[2],bool deep,Cut &cut) {
    const changes::Plane &y=p[0];
    const int width=(int)y.across, height=(int)y.rows, high=height*2/5, wide=width*2/5;
    cut=Cut();
    while (cut.top<high && isBlack(y,false,deep,0,cut.top,width,cut.top+1)) cut.top++;
    if (cut.top>=high) return false;
    while (cut.bottom<high && isBlack(y,false,deep,0,height-1-cut.bottom,width,height-cut.bottom)) cut.bottom++;
    if (cut.bottom>=high) return false;
    // From row to row the film can only be found to begin further out.
    cut.left=cut.right=wide;
    for (int row=cut.top;row<height-cut.bottom && (cut.left || cut.right);row++) {
        const uint8_t *dots=y.dots+row*y.row;
        const auto lit=[&](int x) { return (deep ? ((const uint16_t *)dots)[x]>>8 : dots[x])>Black; };
        for (int x=0;x<cut.left;x++) if (lit(x)) { cut.left=x; break; }
        for (int x=0;x<cut.right;x++) if (lit(width-1-x)) { cut.right=x; break; }
    }
    return cut.left<wide && cut.right<wide;
}

// What to leave out of `length` dots of which so many are black before and after the film. `ratio` is how many dots of the screen each becomes.
// What is left begins and ends on whole dots of the screen, as closely as can be, and is a multiple of sixteen, which is what networks take.
inline void choose(int length,int before,int after,double ratio,int &first,int &last) {
    first=last=0;
    before=std::max(0,before-Beside); after=std::max(0,after-Beside);
    if (before+after<16) return;
    const auto off=[&](int at) { return std::fabs(at*ratio-std::round(at*ratio)); };
    double best=1e9;
    for (int left=(length-before-after+15)/16*16;left<length;left+=16) for (int from=(std::max(0,length-left-after)+1)&~1;from<=before && from+left<=length;from+=2) {
        // A quarter of a dot, which nobody sees, is worth as much as sixteen more to work on. Between two that are as good, the worse edge decides.
        const double cost=left+std::max(0.,off(from)-.02)*64+std::max(0.,off(from+left)-.02)*64+std::max(off(from),off(from+left));
        if (cost<best) { best=cost; first=from; last=length-from-left; }
    }
}
inline Cut choose(const Cut &black,int width,int height,double across,double down) {
    Cut cut;
    choose(width,black.left,black.right,across,cut.left,cut.right);
    choose(height,black.top,black.bottom,down,cut.top,cut.bottom);
    // Little isn't worth getting everything ready for another size.
    return cut.rest(width,height)<.94*width*height ? cut : Cut();
}

// Finds the bars of a film while it plays.
class Watch {
    static const int Every=8, Looks=6;      // one of so many pictures, and how many have to agree: two seconds of a film
    Cut now, least;
    int seen=0, looks=0, wrong=0, wait=0;
public:
    void clear() { *this=Watch(); }
    const Cut &cut() const { return now; }
    // What can be left out of this picture.
    Cut see(const changes::Plane (&p)[2],bool deep,double across,double down) {
        const int width=(int)p[0].across, height=(int)p[0].rows;
        if (now.any() && !isBlack(p,deep,now)) {
            // The film changes its shape, or there are words. Longer each time until it is believed again.
            now=Cut(); looks=0; wait=Every*Looks<<std::min(wrong++,7);
        }
        if (wait>0) { wait--; return now; }
        if (seen++%Every) return now;
        Cut black;
        if (!around(p,deep,black)) return now;
        if (!looks++) least=black;
        least={std::min(least.left,black.left),std::min(least.top,black.top),std::min(least.right,black.right),std::min(least.bottom,black.bottom)};
        if (looks<Looks) return now;
        looks=0;
        const Cut next=choose(least,width,height,across,down);
        // More can be left out than after a studio's sign, for one. This picture has to agree as well.
        if (next.any() && (!now.any() || next.rest(width,height)<.95*now.rest(width,height)) && isBlack(p,deep,next)) now=next;
        return now;
    }
};

}
