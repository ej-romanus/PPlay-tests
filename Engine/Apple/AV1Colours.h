#pragma once
// What an AV1 film says about its own colours, in the header that its decoder gets. The file's label is often missing.
#include <cstddef>
#include <cstdint>

namespace av1 {
struct Colours { unsigned primaries=2, transfer=2, matrix=2; bool full=false; };
// p is the setup, as both MP4 and MKV store it: four bytes and then the header. Everything stays unknown (2) where it doesn't say.
inline Colours colours(const uint8_t *p,size_t n) {
    Colours none;
    size_t at=4;
    while (at<n) {
        const uint8_t head=p[at++];
        if (head&4) at++;
        uint64_t size=n-at;
        if (head&2) {
            size=0;
            for (int i=0;i<8 && at<n;i++) { const uint8_t b=p[at++]; size|=(uint64_t)(b&127)<<(7*i); if (!(b&128)) break; }
        }
        if (at>n || size>n-at) return none;
        if ((head>>3&15)!=1) { at+=(size_t)size; continue; }
        // The header itself, one bit after the other.
        const uint8_t *h=p+at;
        const size_t end=(size_t)size*8;
        size_t bit=0;
        auto take=[&](int count) { uint64_t v=0; while (count--) { v=v<<1 | (bit<end ? h[bit/8]>>(7-bit%8)&1 : 0); bit++; } return v; };
        const auto profile=take(3);
        take(1);
        if (take(1)) return none;                            // a single picture
        int delay=0;                                         // bits of a delay, if there are any
        if (take(1)) {
            take(64);
            if (take(1)) { int zeros=0; while (bit<end && !take(1)) zeros++; if (zeros<32) take(zeros); }
            if (take(1)) { delay=(int)take(5)+1; take(42); }
        }
        const bool waits=take(1);
        for (int left=(int)take(5);left>=0;left--) {
            take(12);
            if (take(5)>7) take(1);
            if (delay && take(1)) take(delay*2+1);
            if (waits && take(1)) take(4);
        }
        const int wide=(int)take(4)+1, high=(int)take(4)+1;
        take(wide+high);
        if (take(1)) take(7);
        take(7);
        const bool ordered=take(1);
        if (ordered) take(2);
        const bool screen=take(1) || take(1);
        if (screen && !take(1)) take(1);
        if (ordered) take(3);
        take(3);
        if (take(1) && profile==2) take(1);
        const bool grey=profile!=1 && take(1);
        Colours c;
        if (take(1)) { c.primaries=(unsigned)take(8); c.transfer=(unsigned)take(8); c.matrix=(unsigned)take(8); }
        if (grey || c.primaries!=1 || c.transfer!=13 || c.matrix) c.full=take(1); else c.full=true;
        return bit<=end ? c : none;
    }
    return none;
}
}
