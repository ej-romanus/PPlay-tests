#pragma once
#include <algorithm>
#include <array>
#include <cmath>
#include <vector>
#if defined(__ARM_NEON)
#include <arm_neon.h>
#elif defined(__SSSE3__)
#include <tmmintrin.h>
#endif

// Some drawn films were sharpened before they were stored, mostly cartoons from early digital television. Sharpening adds what a picture differs from its own
// blur, so beside every dark line runs a bright rim. Small, it is hardly seen. Drawn crisply at twice the size it is a second line. So it is taken out before
// the network for anime sees the film, and nobody has to guess later what was drawn.
namespace rims {

constexpr float Wide=1.5f, Full=1.3f;       // how wide such a blur is, in dots of half the film, and how much is taken from a film that has clear rims
constexpr int Reach=5, Far=20;       // no dot of the half looks further than `Far`
constexpr int Shares=60;            // from -1 to 2 in steps of a twentieth

// Eight dots at once, for this is done to every picture of such a film. Light is counted in steps of 1/8192 here.
typedef short Eight __attribute__((vector_size(16),aligned(2)));
constexpr float One=8192;
inline Eight &at(short *p) { return *(Eight *)p; }
inline const Eight &at(const short *p) { return *(const Eight *)p; }
inline Eight least(Eight a,Eight b) { return __builtin_elementwise_min(a,b); }
inline Eight most(Eight a,Eight b) { return __builtin_elementwise_max(a,b); }
inline Eight eight(int v) { return Eight{}+(short)v; }
// a*b, rounded, where 32768 stands for 1.
inline Eight times(Eight a,Eight b) {
#if defined(__ARM_NEON)
    return (Eight)vqrdmulhq_s16((int16x8_t)a,(int16x8_t)b);
#elif defined(__SSSE3__)
    return (Eight)_mm_mulhrs_epi16((__m128i)a,(__m128i)b);
#else
    Eight out;
    for (int i=0;i<8;i++) out[i]=(short)((a[i]*b[i]+16384)>>15);
    return out;
#endif
}
typedef float Floats __attribute__((vector_size(32),aligned(4)));
typedef int Ints __attribute__((vector_size(32),aligned(4)));
template<class Light> struct Lights { typedef Light type __attribute__((vector_size(8*sizeof(Light)),aligned(alignof(Light)))); };
template<class Light> inline Floats floats(const Light *p) { return __builtin_convertvector(*(const typename Lights<Light>::type *)p,Floats); }
inline Eight counted(Floats v) { return __builtin_convertvector(__builtin_convertvector(v*One+65536.5f,Ints)-65536,Eight); }

// The film at half its size: `plain` is the colour beside the rims, which an opening leaves, and `most` what sharpening would have added there. An opening can't
// go into narrow corners. There the plain colour is the one close by, `near`. And a bright place can be so narrow that it is all rim: with nothing plain in it to
// compare with, it would come out in spots, so there nothing is taken.
struct Half {
    int w=0, h=0, top=0;            // it may be some rows of a picture only, from `top` on
    int row=0;                      // from one row to the next, a multiple of eight. What lies beyond `w` there is nothing
    std::vector<short> film, a, b, plain, most, near, more, soft;

    // For the rows `from` to before `to` of the half.
    template<class Light> void look(const Light *all,size_t step,int width,int height,int from,int to) { shrink(all,step,width,height,from,to); find(); }
    template<class Light> void shrink(const Light *all,size_t step,int width,int height,int from,int to) {
        top=std::max(0,from-Far); w=width/2; h=std::min(height/2,to+Far)-top; row=(w+7)&~7;
        film.resize((size_t)row*h);
        for (int y=0;y<h;y++) {
            const Light *one=all+2*(size_t)(top+y)*step, *two=one+step; short *o=&film[(size_t)y*row];
            int x=0;
            for (;x+8<=w;x+=8) {
                const Floats left=floats(one+2*x)+floats(two+2*x), right=floats(one+2*x+8)+floats(two+2*x+8);
                at(o+x)=counted((__builtin_shufflevector(left,right,0,2,4,6,8,10,12,14)+__builtin_shufflevector(left,right,1,3,5,7,9,11,13,15))*.25f);
            }
            for (;x<w;x++) o[x]=(short)std::lround(((float)one[2*x]+(float)one[2*x+1]+(float)two[2*x]+(float)two[2*x+1])*(One/4));
        }
    }
    // Without the last part where only the strength of the rims is asked for.
    void find(std::vector<int> *shares=nullptr) {
        for (auto v : {&a,&b,&plain,&most,&near,&more,&soft}) v->resize(film.size());
        const size_t size=film.size();
        // An opening: the least of all around, then the most of all around. The shape is 5 across and 3 down, and 5 down in the middle.
        disc<false>(film,a,2); disc<true>(a,b,2);
        bell(b,plain,.5f,1);
        bell(plain,soft,Wide,Reach);
        for (size_t i=0;i<size;i+=8) at(&most[i])=rims::most(Eight{},at(&plain[i])-at(&soft[i]));
        disc<true>(plain,near,3);
        bell(film,soft,Wide,Reach);
        for (size_t i=0;i<size;i+=8) at(&more[i])=rims::most(Eight{},at(&near[i])-at(&soft[i]));
        // The same opening with a shape of 9, and then out again as far.
        disc<false>(a,b,2); disc<true>(b,a,2); disc<true>(a,b,2); disc<true>(b,a,2); disc<true>(a,b,2);
        if (shares) { count(*shares); return; }
        // How surely something plain is there: 1 where the two are less than .06 apart, and nothing from .12 on. 1 is 8191 here.
        constexpr int apart=(int)(.06f*One);
        const Eight much=eight(32768*8191/(32*apart));
        for (size_t i=0;i<size;i+=8) at(&a[i])=8191-times((least(rims::most(at(&near[i])-at(&b[i]),eight(apart)),eight(2*apart))-(short)apart)*32,much);
        bell(a,b,Wide,Reach);
        for (size_t i=0;i<size;i+=8) { const Eight sure=at(&b[i])*4; at(&most[i])=times(at(&most[i]),sure); at(&more[i])=times(at(&more[i]),sure); }
    }

private:
    // How strong the rims are: what is brighter than the plain colour further away, as a share of what sharpening would add, where that is most. A film without
    // rims has about nothing there, or less.
    void count(std::vector<int> &shares) {
        shares.assign(Shares,0);
        for (int y=1;y<h-1;y++) for (int x=1;x<w-1;x++) {
            const size_t i=(size_t)y*row+x; const float own=most[i];
            if (own<.05f*One || b[i]>.85f*One || near[i]-b[i]>.06f*One) continue;
            int beside=0;
            for (int j=-1;j<=1;j++) for (int k=-1;k<=1;k++) beside=std::max(beside,(int)most[i+j*row+k]);
            if (own<.9f*beside) continue;
            shares[std::clamp((int)((film[i]-b[i])/own*20+20),0,Shares-1)]++;
        }
    }
    template<bool Up> static Eight pick(Eight p,Eight q) { return Up ? rims::most(p,q) : least(p,q); }
    std::vector<short> line, sides[3];
    // The most or the least within `r` dots across, for each row. Beyond the edge there is nothing.
    template<bool Up> void across(const short *in,short *out,int r) {
        short *l=line.data()+8;
        std::copy(in,in+w,l);
        for (int x=0;x<row;x+=8) {
            Eight o=at(l+x);
            for (int i=1;i<=r;i++) o=pick<Up>(o,pick<Up>(at(l+x-i),at(l+x+i)));
            at(out+x)=o;
        }
    }
    template<bool Up> void disc(const std::vector<short> &in,std::vector<short> &out,int r) {
        // r=2: a row of 5 up to one dot up and down, the dot itself two up and down. r=3: 7, 7, 5 and the dot itself.
        for (int i=0;i<2;i++) sides[i].resize(in.size());
        line.assign(row+16,Up ? -32768 : 32767);
        for (int y=0;y<h;y++) { across<Up>(&in[(size_t)y*row],&sides[0][(size_t)y*row],r); if (r==3) across<Up>(&in[(size_t)y*row],&sides[1][(size_t)y*row],2); }
        for (int y=0;y<h;y++) {
            const short *from[6], *own=&sides[0][(size_t)y*row]; short *o=&out[(size_t)y*row]; int many=0;
            for (int i=1;i<=r;i++) for (int j : {y-i,y+i}) if (j>=0 && j<h) from[many++]=&(i==1 ? sides[0] : i==r ? in : sides[1])[(size_t)j*row];
            for (int x=0;x<row;x+=8) {
                Eight v=at(own+x);
                for (int i=0;i<many;i++) v=pick<Up>(v,at(from[i]+x));
                at(o+x)=v;
            }
        }
    }
    void bell(const std::vector<short> &in,std::vector<short> &out,float wide,int r) {
        float part[Reach+1], sum=0;
        for (int i=0;i<=r;i++) { part[i]=std::exp(-(float)(i*i)/(2*wide*wide)); sum+=i ? 2*part[i] : part[i]; }
        Eight k[Reach+1]; int rest=32768;
        for (int i=r;i>0;i--) { const int v=(int)std::lround(32768*part[i]/sum); k[i]=eight(v); rest-=2*v; }
        k[0]=eight(rest);
        sides[2].resize(in.size());
        for (int y=0;y<h;y++) {
            const short *own=&in[(size_t)y*row], *up[Reach+1], *down[Reach+1]; short *o=&sides[2][(size_t)y*row];
            for (int i=1;i<=r;i++) { up[i]=&in[(size_t)std::max(0,y-i)*row]; down[i]=&in[(size_t)std::min(h-1,y+i)*row]; }
            for (int x=0;x<row;x+=8) {
                Eight v=times(at(own+x),k[0]);
                for (int i=1;i<=r;i++) v+=times(at(up[i]+x)+at(down[i]+x),k[i]);
                at(o+x)=v;
            }
        }
        line.resize(row+16);
        for (int y=0;y<h;y++) {
            const short *from=&sides[2][(size_t)y*row]; short *l=line.data()+8, *o=&out[(size_t)y*row];
            std::fill(line.begin(),line.begin()+8,from[0]); std::copy(from,from+w,l); std::fill(line.begin()+8+w,line.end(),from[w-1]);
            for (int x=0;x<row;x+=8) {
                Eight v=times(at(l+x),k[0]);
                for (int i=1;i<=r;i++) v+=times(at(l+x-i)+at(l+x+i),k[i]);
                at(o+x)=v;
            }
        }
    }
};

// Takes the rims out of some rows of the film, from `from` to before `to`. Nothing gets darker than the plain colour beside it.
template<class Light> void take(const Half &half,float much,Light *film,size_t step,int from,int to) {
    const int w=half.w, h=half.h, row=half.row;
    film+=2*half.top*step; from-=2*half.top; to-=2*half.top;
    std::vector<short> rows[4];
    for (auto &r : rows) r.resize(row+16);
    const std::vector<short> *planes[4]={&half.plain,&half.most,&half.near,&half.more};
    const Eight amount=eight((int)std::lround(much*16384));
    typedef typename Lights<Light>::type Some;
    for (int y=from;y<std::min(to,2*h);y++) {
        const int own=y/2, other=std::clamp(y&1 ? own+1 : own-1,0,h-1);
        for (int i=0;i<4;i++) {
            const short *a=planes[i]->data()+(size_t)own*row, *b=planes[i]->data()+(size_t)other*row; short *o=rows[i].data()+8;
            for (int x=0;x<row;x+=8) at(o+x)=at(a+x)+((at(b+x)-at(a+x)+2)>>2);
            o[-1]=o[0]; std::fill(o+w,o+row+8,o[w-1]);
        }
        const short *plain=rows[0].data()+8, *most=rows[1].data()+8, *near=rows[2].data()+8, *more=rows[3].data()+8;
        Light *dots=film+(size_t)y*step;
        // Of eight dots that lie at `x` of the half, and on the side `by` of it.
        const auto taken=[&](Eight s,int x,int by) {
            const auto there=[&](const short *r) { const Eight a=at(r+x), b=at(r+x+by); return a+((b-a+2)>>2); };
            const auto less=[&](const short *colour,const short *rim) { return least(rims::most(s-there(colour),Eight{}),times(there(rim)*2,amount)); };
            return rims::most(less(plain,most),less(near,more));
        };
        for (int x=0;x<w;x+=8) {
            Light last[16]; Light *d=dots+2*x;
            if (x+8>w) { std::copy(d,d+2*(w-x),last); std::fill(last+2*(w-x),last+16,Light(0)); d=last; }
            const Floats one=floats(d), two=floats(d+8); const Eight a=counted(one), b=counted(two);
            const Eight left=taken(__builtin_shufflevector(a,b,0,2,4,6,8,10,12,14),x,-1), right=taken(__builtin_shufflevector(a,b,1,3,5,7,9,11,13,15),x,1);
            *(Some *)d=__builtin_convertvector(one-__builtin_convertvector((Eight)__builtin_shufflevector(left,right,0,8,1,9,2,10,3,11),Floats)*(1/One),Some);
            *(Some *)(d+8)=__builtin_convertvector(two-__builtin_convertvector((Eight)__builtin_shufflevector(left,right,4,12,5,13,6,14,7,15),Floats)*(1/One),Some);
            if (d==last) std::copy(last,last+2*(w-x),dots+2*x);
        }
    }
}

// What was found in a film so far. A single picture says little, for a light edge may be painted. Taken together, 54 films and series fell in two heaps.
struct Seen {
    std::array<double,Shares> all={};
    double many=0;
    void add(const std::vector<int> &shares) {
        if (many>600000) { many/=2; for (auto &a : all) a/=2; }
        for (int i=0;i<Shares;i++) { all[i]+=shares[i]; many+=shares[i]; }
    }
    // How much is to be taken, of what sharpening would have added.
    float much() const {
        if (many<15000) return 0;
        double sum=0; int i=0;
        while (i<Shares-1 && sum+all[i]<.7*many) sum+=all[i++];
        const float share=(float)((i+(all[i]>0 ? (.7*many-sum)/all[i] : 0))/20-1);
        return Full*std::clamp((share-.36f)/.1f,0.f,1.f);
    }
};
}
