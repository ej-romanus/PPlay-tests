#pragma once
#include <algorithm>
#include <vector>
#include "PPArea.h"

// Where the network for anime has to look again when only a part of a drawing is new. It is prepared for one size, so beside the one for the whole picture
// there is one for a window of a little more than a quarter of it. One or two of those hold what is new, or else it does the whole picture.
namespace windows {

// How far around a change the network's picture changes as well, and how much beyond that it has to see to make just what it would make of the whole picture.
// Its nine layers see 18 dots of the film at most, and what finishes the lines (PPKeeper.h) another 27, both ever less towards the end. The small network
// that tells paint sees further, but what is so far away hardly changes what it says.
constexpr int Spread=16, Around=32;
// Where a window begins, and the part of the picture that is taken from it. In dots of the film.
struct Window { int left, top; PPArea part; };

// So large that two beside each other reach from one edge of the picture to the other. The network's own size is a multiple of 16.
inline int side(int whole) { return (whole/2+Around+15)&~15; }

// One direction of it: from where to where the picture has to be taken, and where a window that holds that begins, or -1.
struct Reach { int from, to; };
inline int begin(Reach part,int size,int whole) {
    const int from=std::max(0,part.from-Around), to=std::min(whole,part.to+Around), at=std::min(from&~15,whole-size);
    return to<=at+size ? at : -1;
}
struct Box { Reach across, down; bool any=false; };
inline void join(Box &box,const PPArea &area,int width,int height) {
    const Reach across={std::max(0,(int)area.x-Spread),std::min(width,(int)(area.x+area.width)+Spread)}, down={std::max(0,(int)area.y-Spread),std::min(height,(int)(area.y+area.height)+Spread)};
    if (!box.any) { box={across,down,true}; return; }
    box.across={std::min(box.across.from,across.from),std::max(box.across.to,across.to)};
    box.down={std::min(box.down.from,down.from),std::max(box.down.to,down.to)};
}

// The picture has width by height dots, the network takes wide by high, which is that or a little more, and a window takes side(wide) by side(high).
// Nothing where they don't hold all of it.
inline std::vector<Window> over(const std::vector<PPArea> &areas,int width,int height,int wide,int high) {
    const int across=side(wide), down=side(high);
    std::vector<Window> out;
    const auto add=[&](const Box &box) {
        const int left=begin(box.across,across,wide), top=begin(box.down,down,high);
        if (left<0 || top<0) return false;
        out.push_back({left,top,{(uint32_t)box.across.from,(uint32_t)box.down.from,(uint32_t)(box.across.to-box.across.from),(uint32_t)(box.down.to-box.down.from)}});
        return true;
    };
    Box all;
    for (const PPArea &area:areas) join(all,area,width,height);
    if (!all.any || add(all)) return out;
    // In two groups, the first of them always with the first area.
    const size_t count=areas.size();
    if (count<=9) for (unsigned which=1;which<1u<<(count-1);which++) {
        Box one, two;
        join(one,areas[0],width,height);
        for (size_t i=1;i<count;i++) join(which>>(i-1)&1 ? two : one,areas[i],width,height);
        out.clear();
        if (add(one) && add(two)) return out;
    }
    // Or one thing that is too long for one window, in two halves.
    for (int i=0;i<2;i++) {
        Box one=all, two=all;
        Reach &first=i ? one.across : one.down, &second=i ? two.across : two.down;
        const int middle=(first.from+first.to)/2&~1;
        first.to=second.from=middle;
        out.clear();
        if (add(one) && add(two)) return out;
    }
    out.clear();
    return out;
}
}
