#pragma once
// The second picture layer of Dolby Vision profile 7, which 4K Blu-rays have. Apple has no decoder for it, so PPlay puts
// the two together: the metadata says how the first layer (HDR10) is bent, and what the second one, at half the size,
// adds to it. The result has 12 bits. The sums follow ETSI GS CCM 001. Nothing here is Apple's, so Linux tests it.
#include <cmath>
#include <cstdint>
#include <cstring>
#include <vector>
#include "DolbyConvert.h"

// What the graphics chip does as well. The same text is compiled here and by Metal, so the tests are about both.
// Neither comments with quotes nor macros can be in it.
#define DOLBY_BOTH(...) __VA_ARGS__ namespace dolby { static const char *const sums=#__VA_ARGS__; }
DOLBY_BOTH(
namespace dolby {
struct Tables {
    float low[4];                   // where each part of the first layer begins and ends, from 0 to 1
    float high[4];
    float cross[2][8][22];          // for the two colours: a constant, then seven terms for each of three powers
    short bent[3][1024];            // what the first layer becomes, in 12 bits
    short rest[3][1024];            // what the second one adds
    unsigned char mixed[2][1024];   // the colour depends on all three parts: 1 and which of cross, or 0
    unsigned char powers[2][8];
    int odd;                        // every second picture has the opposite pattern
    int spare[3];
};
inline int within(int v,int low,int high) { return v<low ? low : v>high ? high : v; }
// Between four dots of the second layer, whose own are in the middle of four of the first.
inline int between(int near,int beside,int above,int far) { return (9*near+3*beside+3*above+far+8)>>4; }
// The colours of both lie on the same corner, so every second one is there already. First down, then across.
inline int down(int near,int far) { return (192*near+64*far+128)>>8; }
inline int across(int a,int b,int c,int d,int e,int f,int g,int h) {
    return within((22*(a+h)+94*(b+g)-524*(c+f)+2456*(d+e)+2048)>>12,0,1023);
}
// How bright the first layer is where a colour lies: three dots of each of two lines.
inline int centre(int a,int b,int c,int d,int e,int f) { return (((a+2*b+c+2)>>2)+((d+2*e+f+2)>>2)+1)>>1; }
template <typename T> inline int mix(T table,int part,int which,int y,int u,int v) {
    float one[7];
    float a=y/1024.0f;
    float b=u/1024.0f;
    float c=v/1024.0f;
    a=a<table->low[0] ? table->low[0] : a>table->high[0] ? table->high[0] : a;
    b=b<table->low[1] ? table->low[1] : b>table->high[1] ? table->high[1] : b;
    c=c<table->low[2] ? table->low[2] : c>table->high[2] ? table->high[2] : c;
    one[0]=a; one[1]=b; one[2]=c; one[3]=a*b; one[4]=a*c; one[5]=b*c; one[6]=a*b*c;
    float sum=table->cross[part][which][0];
    for (int i=0;i<7;i++) {
        float power=one[i];
        for (int k=0;k<table->powers[part][which];k++) { sum+=table->cross[part][which][1+7*k+i]*power; power*=one[i]; }
    }
    sum=sum*4096.0f+0.5f;
    return !(sum>0.0f) ? 0 : sum>4095.0f ? 4095 : int(sum);
}
template <typename T> inline int light(T table,int y,int second) {
    return within(table->bent[0][within(y,0,1023)]+table->rest[0][within(second,0,1023)],0,4095);
}
template <typename T> inline int colour(T table,int part,int y,int u,int v,int second) {
    int own=within(part ? v : u,0,1023);
    int which=table->mixed[part][own];
    int first=which ? mix(table,part,which-1,y,u,v) : table->bent[part+1][own];
    return within(first+table->rest[part+1][within(second,0,1023)],0,4095);
}
// From 12 bits to the 10 that a screen gets. A pattern two dots wide keeps what is between them.
inline int fewer(int v,int x,int y,int odd,int most) {
    int step=(x&1) ? ((y&1) ? 1 : 2) : ((y&1) ? 3 : 0);
    return within((v+(odd ? 3-step : step))>>2,64,most);
}
// The two colours. Whoever uses what follows says first how to read a dot of a plane: one(plane,x,y) and two(plane,x,y).
struct Two { int u; int v; };
template <typename T,typename A,typename B> inline int lightAt(T table,A first,B second,int x,int y,int wide,int high) {
    int near=x>>1;
    int row=y>>1;
    int beside=within(near+((x&1) ? 1 : -1),0,wide/2-1);
    int over=within(row+((y&1) ? 1 : -1),0,high/2-1);
    int added=between(one(second,near,row),one(second,beside,row),one(second,near,over),one(second,beside,over));
    return fewer(light(table,one(first,x,y),added),x,y,table->odd,940);
}
template <typename B> inline Two downAt(B second,int x,int y,int wide,int high) {
    int near=y>>1;
    x=within(x,0,wide-1);
    Two a=two(second,x,near);
    Two b=two(second,x,within(near+((y&1) ? 1 : -1),0,high-1));
    a.u=down(a.u,b.u);
    a.v=down(a.v,b.v);
    return a;
}
// x and y count colours, and so do wide and high, which are those of the first layer.
template <typename T,typename A,typename C,typename D> inline Two colourAt(T table,A light,C first,D second,int x,int y,int wide,int high) {
    Two added=downAt(second,x>>1,y,wide/2,high/2);
    if (x&1) {
        Two c[8];
        for (int i=0;i<8;i++) c[i]=downAt(second,(x>>1)+i-3,y,wide/2,high/2);
        added.u=across(c[0].u,c[1].u,c[2].u,c[3].u,c[4].u,c[5].u,c[6].u,c[7].u);
        added.v=across(c[0].v,c[1].v,c[2].v,c[3].v,c[4].v,c[5].v,c[6].v,c[7].v);
    }
    int left=x ? 2*x-1 : 0;
    int bright=centre(one(light,left,2*y),one(light,2*x,2*y),one(light,2*x+1,2*y),one(light,left,2*y+1),one(light,2*x,2*y+1),one(light,2*x+1,2*y+1));
    Two own=two(first,x,y);
    Two all;
    all.u=fewer(colour(table,0,bright,own.u,own.v,added.u),x+1,y,table->odd,960);
    all.v=fewer(colour(table,1,bright,own.u,own.v,added.v),x+1,y+1,table->odd,960);
    return all;
}
}
)

namespace dolby {
struct Piece { int powers=0; bool mixed=false; double c[22]={}; };       // plain: c[0]+c[1]x+c[2]x², else like cross
struct Curve { std::vector<int> ends; std::vector<Piece> pieces; };      // one more end than pieces
struct Rest { int zero=0; int64_t most=0, slope=0, least=0; };
struct Recipe {
    int fraction=0;                 // bits behind the point in Rest
    Curve curves[3];
    Rest rests[3];
    bool adds=false;                // the second layer has a picture. Without, it's there only for its form
};
enum class Read { Bad, Same, New };     // Same: it is the one of the picture before

// Bits of the metadata. After the end there are only zeros, and it says so.
class Bits {
    const mkv::Bytes &_d; size_t _at, _end;
public:
    bool ok=true;
    Bits(const mkv::Bytes &d,size_t from,size_t to) : _d(d), _at(from*8), _end(to*8) {}
    uint64_t take(int n) {
        if (n<0 || n>32 || _at+(size_t)n>_end) { ok=false; return 0; }
        uint64_t v=0;
        while (n--) { v=v<<1|((uint8_t)_d[_at>>3]>>(7-(_at&7))&1); _at++; }
        return v;
    }
    int64_t count() {                   // Exp-Golomb
        int zeros=0;
        while (ok && !take(1)) if (++zeros>31) ok=false;
        return ok ? (int64_t)((1ull<<zeros)-1+take(zeros)) : 0;
    }
    int64_t either() { const int64_t v=count(); return v&1 ? (v+1)/2 : -(v/2); }
};

// nal is a whole metadata unit. Anything unusual is Bad, and then the picture stays Apple's.
inline Read readRecipe(const uint8_t *nal,size_t size,Recipe &out) {
    const mkv::Bytes d=bare(nal,size);
    if (d.empty()) return Read::Bad;
    Bits b(d,1,d.size()-5);
    Recipe r;
    if (b.take(6)!=2) return Read::Bad;
    const uint64_t format=b.take(11);
    b.take(8);                                          // profile and level
    if (!b.take(1) || format&0x700) return Read::Bad;
    b.take(1);
    if (b.take(2)) return Read::Bad;                    // numbers with a fixed point only
    r.fraction=(int)b.count();
    b.take(2);
    if (b.take(1)) return Read::Bad;                    // full range
    const int64_t first=b.count(), second=b.count(), whole=b.count();
    b.take(5);
    const bool alone=b.take(1);
    b.take(1);
    if (!b.ok || r.fraction<12 || r.fraction>23 || first!=2 || (second&255)!=2 || whole!=4) return Read::Bad;
    if (b.take(1)) return b.ok ? Read::Same : Read::Bad;
    b.count(); b.count(); b.count();
    for (auto &curve : r.curves) {
        const int64_t ends=b.count()+2;
        if (!b.ok || ends>9) return Read::Bad;
        int at=0;
        for (int64_t i=0;i<ends;i++) {
            at+=(int)b.take(10);
            if (at>1023) return Read::Bad;                  // two can be the same, and then the later part counts
            curve.ends.push_back(at);
        }
    }
    if (!alone) { if (b.take(3)) return Read::Bad; b.take(20); }
    if (b.count() || b.count()) return Read::Bad;       // the picture is in one part
    const double one=(double)(1<<r.fraction);
    auto number=[&] { const double all=(double)b.either(); return all+(double)b.take(r.fraction)/one; };
    for (int c=0;c<3;c++) for (size_t i=1;i<r.curves[c].ends.size();i++) {
        Piece p;
        const int64_t kind=b.count();
        if (kind==1 && c) {
            p.mixed=true;
            p.powers=(int)b.take(2)+1;
            if (p.powers>3) return Read::Bad;
            p.c[0]=number();
            for (int k=0;k<7*p.powers;k++) p.c[1+k]=number();
        } else if (!kind) {
            const int64_t more=b.count();
            if (more>1 || (!more && b.take(1))) return Read::Bad;
            p.powers=(int)more+1;
            for (int k=0;k<=p.powers;k++) p.c[k]=number();
        } else return Read::Bad;
        if (!b.ok) return Read::Bad;
        r.curves[c].pieces.push_back(p);
    }
    if (!alone) for (auto &rest : r.rests) {
        rest.zero=(int)b.take(10);
        for (int64_t *v : {&rest.most,&rest.slope,&rest.least}) { *v=b.count()<<r.fraction; *v+=(int64_t)b.take(r.fraction); }
        if (rest.most>4ll<<r.fraction || rest.slope>4ll<<r.fraction || rest.least>4ll<<r.fraction) return Read::Bad;
        r.adds|=rest.slope || rest.least;
    }
    if (!b.ok) return Read::Bad;
    out=std::move(r);
    return Read::New;
}

inline void fill(const Recipe &r,bool odd,Tables &t) {
    memset(&t,0,sizeof t);
    t.odd=odd;
    for (int c=0;c<3;c++) {
        const Curve &curve=r.curves[c];
        t.low[c]=curve.ends.front()/1024.f; t.high[c]=curve.ends.back()/1024.f;
        for (int code=0;code<1024;code++) {
            // Past either end it stays level.
            const int at=within(code,curve.ends.front(),curve.ends.back());
            size_t i=0;
            while (i+1<curve.pieces.size() && at>=curve.ends[i+1]) i++;
            const Piece &p=curve.pieces[i];
            if (p.mixed) { t.mixed[c-1][code]=(unsigned char)(i+1); continue; }
            const double x=at/1024., v=(p.c[0]+x*(p.c[1]+x*p.c[2]))*4096;
            t.bent[c][code]=(short)std::floor(std::fmin(std::fmax(v,0),4095)+.5);
        }
        if (c) for (size_t i=0;i<curve.pieces.size();i++) if (curve.pieces[i].mixed) {
            t.powers[c-1][i]=(unsigned char)curve.pieces[i].powers;
            for (int k=0;k<22;k++) t.cross[c-1][i][k]=(float)curve.pieces[i].c[k];
        }
        if (!r.adds) continue;
        const Rest &rest=r.rests[c];
        const int less=r.fraction-12;
        for (int code=0;code<1024;code++) {
            const int64_t far=std::abs(code-rest.zero);
            if (!far) continue;
            // The middle of the step it was rounded to.
            const int64_t v=std::min(((2*far-1)*rest.slope+2*rest.least)>>(less+1),std::min(rest.most>>less,(int64_t)4095));
            t.rest[c][code]=(short)(code<rest.zero ? -v : v);
        }
    }
}

// Takes the second layer out of a frame, as units with four bytes for their size, and the last metadata it has.
// False if the frame is not valid.
inline bool splitFrame(const uint8_t *p,size_t size,unsigned lengthSize,mkv::Bytes &second,mkv::Bytes &said) {
    for (size_t at=0;at<size;) {
        if (size-at<lengthSize) return false;
        const size_t n=(size_t)mkv::number(p+at,lengthSize);
        at+=lengthSize;
        if (n<2 || n>size-at) return false;
        const int type=p[at]>>1&63;
        if (type==62) said=mkv::bytes(p+at,n);
        if (type==63 && n>4) {
            for (int i=3;i>=0;i--) second+=(char)((n-2)>>(8*i));
            second.append((const char *)p+at+2,n-2);
        }
        at+=n;
    }
    return true;
}
}
