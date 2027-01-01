#pragma once
#include <algorithm>
#include <climits>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <vector>
#if __ARM_NEON
#include <arm_neon.h>
#endif
#include "PPArea.h"

// What is new in a picture of a drawn film. Often only a mouth or an arm moves, and then nothing else has to be drawn again.
namespace changes {

// One plane of a picture: brightness, or colour with both of its values side by side. Ten bits are in the upper part of sixteen.
struct Plane { const uint8_t *dots; size_t row, across, rows; };

// How far apart two pictures are, in steps of 1/255: the sum over 8 rows for two fields of 8 by 8 each, side by side.
static inline void fieldsApart(const uint8_t *x,size_t rx,const uint8_t *y,size_t ry,bool deep,uint32_t apart[2]) {
#if __ARM_NEON
    if (deep) {
        // Ten bits, in the upper part of sixteen. A quarter of their steps is one of eight bits.
        uint16x8_t one=vdupq_n_u16(0), two=one;
        for (int row=0;row<8;row++) {
            const uint16_t *a=(const uint16_t *)(x+row*rx), *b=(const uint16_t *)(y+row*ry);
            one=vaddq_u16(one,vshrq_n_u16(vabdq_u16(vld1q_u16(a),vld1q_u16(b)),6));
            two=vaddq_u16(two,vshrq_n_u16(vabdq_u16(vld1q_u16(a+8),vld1q_u16(b+8)),6));
        }
        apart[0]=vaddlvq_u16(one)/4; apart[1]=vaddlvq_u16(two)/4;
        return;
    }
    uint16x8_t sum=vdupq_n_u16(0);
    for (int row=0;row<8;row++) sum=vpadalq_u8(sum,vabdq_u8(vld1q_u8(x+row*rx),vld1q_u8(y+row*ry)));
    apart[0]=vaddv_u16(vget_low_u16(sum)); apart[1]=vaddv_u16(vget_high_u16(sum));
#else
    apart[0]=apart[1]=0;
    for (int row=0;row<8;row++) for (int i=0;i<16;i++) apart[i/8]+=deep ? abs(((const uint16_t *)(x+row*rx))[i]-((const uint16_t *)(y+row*ry))[i])>>6 : abs(x[row*rx+i]-y[row*ry+i]);
    if (deep) { apart[0]/=4; apart[1]/=4; }
#endif
}
// Storing a film changes it a little from one picture to the next, so hardly any two are the same to the last value. In 432 pictures of
// drawings that each stay for three, fields of 8 by 8 were half a step to one and a half apart on average while a drawing stayed, and at
// least five for a new one. Slow fades and moving mist are told by the whole picture.
static const uint32_t Most=96;          // one and a half for each of 64
static const double Mean=.15;

class Drawn {
    static const int Cell=32;           // dots of the film
    static const int Widest=1920, Highest=1088;
    std::vector<uint8_t> kept[2];       // what the picture on the screen was made of, a part of it perhaps earlier than the rest
    size_t across[2]={0,0}, rows[2]={0,0};
    bool deep=false, there=false;
    struct Box { int left, top, right, bottom; };       // cells, without the last of each

    static long size(const Box &b,int grow,int width,int height) {
        const long x=std::max(0,b.left*Cell-grow), y=std::max(0,b.top*Cell-grow), r=std::min(width,b.right*Cell+grow), d=std::min(height,b.bottom*Cell+grow);
        return (r-x)*(d-y)+4096;        // and a little for each by itself
    }
    void copy(const Plane &now,int plane,size_t left,size_t top,size_t right,size_t bottom) {
        const size_t wide=deep ? 2 : 1, length=across[plane]*wide;
        right=std::min(right,across[plane]); bottom=std::min(bottom,rows[plane]);
        for (size_t y=top;y<bottom;y++) memcpy(&kept[plane][y*length+left*wide],now.dots+y*now.row+left*wide,(right-left)*wide);
    }
public:
    enum Answer { Same, Parts, All };
    static bool takes(size_t width,size_t height) { return width<=Widest && height<=Highest; }
    void clear() { there=false; }
    void take(const Plane (&now)[2],bool ten) {
        deep=ten; there=true;
        for (int i=0;i<2;i++) {
            across[i]=now[i].across; rows[i]=now[i].rows;
            kept[i].resize(across[i]*rows[i]*(deep ? 2 : 1));
            copy(now[i],i,0,0,across[i],rows[i]);
        }
    }
    // Where the picture isn't the one that was drawn last, in areas that don't have to be drawn beyond this many dots. All of it if they
    // would be more than this part of the picture. What it says is new counts as drawn from then on.
    Answer look(const Plane (&now)[2],bool ten,int grow,double part,std::vector<PPArea> &areas) {
        areas.clear();
        const int width=(int)now[0].across, height=(int)now[0].rows;
        if (!takes(width,height) || width<64 || height<64 || now[1].across<32 || now[1].rows<16) { there=false; return All; }
        if (!there || ten!=deep || across[0]!=now[0].across || rows[0]!=now[0].rows || across[1]!=now[1].across || rows[1]!=now[1].rows) { take(now,ten); return All; }
        uint64_t cells[Highest/Cell+1]={};
        const int wide=(width+Cell-1)/Cell, high=(height+Cell-1)/Cell, bands[]={(int)(rows[0]+7)/8,(int)(rows[1]+7)/8};
        uint64_t stays[]={0,0}, fields[]={0,0};
        int found=0;
        const int enough=(int)(wide*high*part);
        const size_t value=deep ? 2 : 1;
        // Bands far from each other first, because a new drawing is told by one of those.
        for (int from=0;from<11;from++) for (int plane=0;plane<2;plane++) for (int band=(from+5)%11;band<bands[plane];band+=11) {
            const size_t length=across[plane]*value, y=std::min<size_t>(band*8,rows[plane]-8);
            uint64_t &cell=cells[std::min<size_t>(y*(plane+1)/Cell,high-1)], &below=cells[std::min<size_t>((y+7)*(plane+1)/Cell,high-1)];
            uint64_t seen=0;
            for (size_t i=0;i<across[plane];i+=16) {
                const size_t x=std::min(i,across[plane]-16);
                uint32_t apart[2];
                fieldsApart(now[plane].dots+y*now[plane].row+x*value,now[plane].row,&kept[plane][y*length+x*value],length,deep,apart);
                for (int k=0;k<2;k++) {
                    // Both values of colour are beside each other, and each stands for two dots across.
                    if (apart[k]>Most) seen|=1ULL<<((x+k*8)/Cell)|1ULL<<std::min<size_t>((x+k*8+7)/Cell,wide-1);
                    else { stays[plane]+=apart[k]; fields[plane]++; }
                }
            }
            found+=__builtin_popcountll(seen&~cell);
            cell|=seen;
            if (&below!=&cell) { found+=__builtin_popcountll(seen&~below); below|=seen; }
            if (found>enough) { take(now,ten); return All; }
        }
        for (int plane=0;plane<2;plane++) if (stays[plane]>fields[plane]*64*Mean) { take(now,ten); return All; }
        if (!found) return Same;
        // Boxes around what belongs together, and those joined that are less work in one.
        std::vector<Box> boxes;
        for (int y=0;y<high;y++) while (cells[y]) {
            const int x=__builtin_ctzll(cells[y]);
            Box box={x,y,x+1,y+1};
            cells[y]&=~(1ULL<<x);
            for (bool more=true;more;) {
                more=false;
                const int left=std::max(0,box.left-1), right=std::min(wide,box.right+1);
                const uint64_t beside=(right-left>=64 ? ~0ULL : (1ULL<<(right-left))-1)<<left;
                for (int j=std::max(0,box.top-1);j<std::min(high,box.bottom+1);j++) if (const uint64_t hit=cells[j]&beside) {
                    cells[j]&=~hit; more=true;
                    box.left=std::min(box.left,__builtin_ctzll(hit)); box.right=std::max(box.right,64-__builtin_clzll(hit));
                    box.top=std::min(box.top,j); box.bottom=std::max(box.bottom,j+1);
                }
            }
            boxes.push_back(box);
            if (boxes.size()>64) { take(now,ten); return All; }
        }
        while (boxes.size()>1) {
            long best=boxes.size()>8 ? LONG_MIN : 0;
            size_t one=0, two=0;
            for (size_t i=0;i<boxes.size();i++) for (size_t j=i+1;j<boxes.size();j++) {
                const Box &a=boxes[i], &b=boxes[j], both={std::min(a.left,b.left),std::min(a.top,b.top),std::max(a.right,b.right),std::max(a.bottom,b.bottom)};
                const long saved=size(a,grow,width,height)+size(b,grow,width,height)-size(both,grow,width,height);
                if (saved>best || (!two && saved==best)) { best=saved; one=i; two=j; }
            }
            if (!two) break;
            Box &a=boxes[one]; const Box b=boxes[two];
            a={std::min(a.left,b.left),std::min(a.top,b.top),std::max(a.right,b.right),std::max(a.bottom,b.bottom)};
            boxes.erase(boxes.begin()+two);
        }
        long all=0;
        for (const Box &b:boxes) all+=size(b,grow,width,height);
        if (all>part*width*height) { take(now,ten); return All; }
        for (const Box &b:boxes) {
            const int right=std::min(width,b.right*Cell), bottom=std::min(height,b.bottom*Cell);
            areas.push_back({(uint32_t)(b.left*Cell),(uint32_t)(b.top*Cell),(uint32_t)(right-b.left*Cell),(uint32_t)(bottom-b.top*Cell)});
            copy(now[0],0,b.left*Cell,b.top*Cell,right,bottom);
            // Colour has half as many dots, with two values each.
            copy(now[1],1,b.left*Cell,b.top*Cell/2,(size_t)(right+1)/2*2,(size_t)(bottom+1)/2);
        }
        return Parts;
    }
    static double sizeOf(const std::vector<PPArea> &areas,int grow,int width,int height) {
        long all=0;
        for (const PPArea &a:areas) all+=size({(int)a.x/Cell,(int)a.y/Cell,(int)(a.x+a.width+Cell-1)/Cell,(int)(a.y+a.height+Cell-1)/Cell},grow,width,height);
        return all/(double)(width*(long)height);
    }
};

}
