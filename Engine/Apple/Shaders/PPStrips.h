#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <vector>

// Makes pictures smaller quickly, for PPSmaller.mm and SMPVMetalGraph.mm. Reading takes longer than adding up, and dots beside each other are
// made of nearly the same ones. So a thread works out four that follow each other, in two lines, and reads each dot for them only once. With
// eight or sixteen at a time the chip runs out of quick memory (29 December, on an M1 Pro).
namespace sizing {

// `span` dots are read for each four, always an even number. Those that a result has to stay between are among the ones from `from` to `to`,
// and `held` says how much of what goes beyond them is taken back, `under` how much at least of what goes below: brightness added up as light has
// little room there, and half of what a bright edge takes away would be a black line beside it (31 December). The same as Strip in the kernels.
struct Strip { int32_t span=0, from=0, to=0; float held=0, scale=1, offset=0, under=0, none=0; };

// From a line's numbers (PPSizing.h) for `count` dots: where the first dot is for every four, what each of the four stays between, counted from
// there, and then for each dot what it counts for the four. As whole numbers that add up to 16384, or even areas wouldn't stay as they are.
// One dot can count for a little more than 1, as others count for less than nothing.
inline std::vector<int16_t> strips(const float *numbers,int taps,int count,Strip &strip) {
    const int groups=(count+3)/4;
    const auto own=[&](int at) { return numbers+(size_t)std::min(at,count-1)*(taps+3); };
    const auto places=[&](int at) { int32_t p[3]; std::memcpy(p,own(at),sizeof(p)); return std::vector<int>(p,p+3); };
    int span=0;
    for (int g=0;g<groups;g++) span=std::max(span,places(g*4+3)[0]+taps-places(g*4)[0]);
    strip.span=span=(span+1)&~1; strip.from=span; strip.to=0;
    std::vector<int16_t> made((size_t)groups*(span+3)*4);
    for (int g=0;g<groups;g++) {
        int16_t *to=&made[(size_t)g*(span+3)*4];
        const int first=to[0]=(int16_t)places(g*4)[0];
        for (int k=0;k<4;k++) {
            const auto p=places(g*4+k);
            to[4+k]=(int16_t)(p[1]-first); to[8+k]=(int16_t)(p[2]-first);
            strip.from=std::min(strip.from,(p[1]-first)&~1); strip.to=std::max(strip.to,p[2]-first);
            const float *shares=own(g*4+k)+3;
            // What rounding leaves goes on to the next dot. All of it on one would show in dark places beside bright ones.
            double sum=0;
            for (int i=0, given=0;i<taps;i++) {
                sum+=shares[i];
                const int until=i==taps-1 ? 16384 : (int)std::lround(sum*16384);
                to[(3+p[0]-first+i)*4+k]=(int16_t)(until-given); given=until;
            }
        }
    }
    return made;
}

// Comes before the kernels that use it. Between both ways a dot has sixteen bits, from half a white below black to half a one above white.
static const char *const StripKernels=R"metal(
#include <metal_stdlib>
using namespace metal;
struct Strip { int span, from, to; float held, scale, offset, under, none; };
constexpr sampler quads(coord::normalized,address::clamp_to_edge,filter::nearest);
constant float Room=.5, Below=.25, Far=1e6;
// What the film's numbers are made into before they are added up.
struct AsTheyAre { float4 operator()(float4 value) const { return value; } };
// Two lines of `Parts` parts each. `sums` has both lines of the first part, and then those of the second.
template <int Parts,typename Film,typename Read=AsTheyAre>
void strip(Film film,constant Strip &strip,constant short4 *numbers,uint four,uint pair,bool across,thread float4 *sums,Read read=Read()) {
    constant short4 *own=numbers+four*uint(strip.span+3);
    const int first=own[0].x;
    const short4 left=own[1], right=own[2];
    const float2 size=1/float2(film.get_width(),film.get_height());
    float4 low[Parts*2], high[Parts*2];
    for (int p=0;p<Parts*2;p++) { sums[p]=0; low[p]=Far; high[p]=-Far; }
    for (int i=0;i<strip.span;i+=2) {
        // Four dots at once, around a corner: two that follow each other, and the same two of the line beside it.
        const float along=float(first+i+1), beside=float(pair*2+1);
        const float2 at=(across ? float2(along,beside) : float2(beside,along))*size;
        float one[Parts*2], next[Parts*2];
        for (int part=0;part<Parts;part++) {
            const float4 q=read(float4(part ? film.gather(quads,at,int2(0),component::y) : film.gather(quads,at,int2(0),component::x)));
            one[part*2]=q.w; one[part*2+1]=across ? q.x : q.z;
            next[part*2]=across ? q.z : q.x; next[part*2+1]=q.y;
        }
        const float4 a=float4(own[3+i]), b=float4(own[4+i]);
        for (int p=0;p<Parts*2;p++) sums[p]+=one[p]*a+next[p]*b;
        if (i<strip.from || i>strip.to) continue;
        const bool4 isOne=short(i)>=left && short(i)<=right, isNext=short(i+1)>=left && short(i+1)<=right;
        for (int p=0;p<Parts*2;p++) {
            low[p]=min(low[p],min(select(float4(Far),float4(one[p]),isOne),select(float4(Far),float4(next[p]),isNext)));
            high[p]=max(high[p],max(select(float4(-Far),float4(one[p]),isOne),select(float4(-Far),float4(next[p]),isNext)));
        }
    }
    // Held back where it would leave halos.
    for (int p=0;p<Parts*2;p++) {
        const float4 sum=sums[p]*(1/16384.f);
        const float4 kept=clamp(sum,low[p],high[p]), share=select(float4(strip.held),float4(max(strip.held,strip.under)),sum<low[p]);
        sums[p]=mix(sum,kept,share)*strip.scale+strip.offset;
    }
}
#define STRIP(name,Film,Out) kernel void name(texture2d<Film> film [[texture(0)]], texture2d<Out,access::write> out [[texture(16)]], \
    constant short4 *numbers [[buffer(1)]], constant Strip &line [[buffer(2)]], constant uint2 &start [[buffer(4)]], uint2 at [[thread_position_in_grid]])
// The film is read as numbers up to 1, or as whole ones, which `scale` makes the same.
#define ACROSS(light,colour,Film) \
STRIP(light,Film,float) { \
    at+=start; \
    if (at.x*4>=out.get_width() || at.y*2>=out.get_height()) return; \
    float4 sums[2]; \
    strip<1>(film,line,numbers,at.x,at.y,true,sums); \
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) out.write(float4(sums[s][k]*Room+Below),uint2(at.x*4+k,at.y*2+s)); \
} \
STRIP(colour,Film,float) { \
    at+=start; \
    if (at.x*4>=out.get_width() || at.y*2>=out.get_height()) return; \
    float4 sums[4]; \
    strip<2>(film,line,numbers,at.x,at.y,true,sums); \
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) out.write(float4(sums[s][k]*Room+Below,sums[2+s][k]*Room+Below,0,0),uint2(at.x*4+k,at.y*2+s)); \
}
)metal";

}
