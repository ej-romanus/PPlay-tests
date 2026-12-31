#pragma once
// Pictures that are stored in two halves, every other row in each. In old television the halves are of two moments, and what moves gets combs. But many
// films are only stored that way, as on discs with 25 pictures a second: their pictures are whole, and making each half a picture of its own costs them
// every other row.
#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdlib>

namespace combs {
// Whether a picture's halves differ. In a whole picture a row is about as much like the next one as like the one after that. With a comb it is much
// more like the second. Looks at squares of 8 dots, because often only something small moves. Of 1056 pictures from films of all kinds, in three sizes,
// this found all that were woven from two moments, but for 53 that were dark and hardly moved. Of the whole ones it took 2 of 704 in 4K and 1080p for
// combed, and 44 of 352 with 670 dots in a row, where a line is as thin as a row. Those are then only treated as if they were.
template <class Dot> bool differ(const Dot *dots,ptrdiff_t row,int width,int height,int bits) {
    constexpr int Side=8;
    const int across=width/Side, down=(height-2)/Side, enough=std::max(2,across*down/2000), noise=(Side*Side/4)<<std::max(0,bits-8);
    int found=0;
    for (int j=0;j<down;j++) for (int i=0;i<across;i++) {
        int next=0, second=0;
        for (int y=0;y<Side;y++) {
            const Dot *p=dots+(j*Side+y)*row+i*Side, *q=p+row, *r=q+row;
            for (int x=0;x<Side;x++) { next+=std::abs((int)p[x]-(int)q[x]); second+=std::abs((int)p[x]-(int)r[x]); }
        }
        if (next>second*2+noise && ++found>=enough) return true;
    }
    return false;
}

// Films with a new moment in every half have combs in one picture after the other as long as anything moves. One that was made longer for American
// television has two in a row and then three without. So after twelve in a row the rest counts too, also what is too dark or too slow to tell. That ends
// after ten seconds of whole pictures, because it can have been a logo before the film, or a shot of blinds. Several parts of a film can be looked at
// at the same time, so this is only about right then.
class Row {
    std::atomic<int> _differ{0}, _whole{0};
    std::atomic<bool> _halved{false};
public:
    // Whether this picture's halves count as two moments.
    bool take(bool differs) {
        if (differs) { _whole=0; if (++_differ>=12) _halved=true; }
        else { _differ=0; if (++_whole>=250) _halved=false; }
        return differs || _halved;
    }
};
}
