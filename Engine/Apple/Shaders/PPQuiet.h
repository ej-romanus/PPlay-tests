#pragma once
// Takes the noise off calm places of a film and leaves the rest. For each two by two dots, how much the 10 by 10 around them differ is held
// against how much this film's noise differs at that brightness. Where there is no more than noise, the mean takes over, and where there is much
// more, the film stays as it is. How strong the noise is comes from the film: each part of a picture is looked at in four places, and the calmest
// of all parts have nothing in them but noise. So a clean film loses nothing. After the guided filter by He, Sun and Tang. How it was chosen, and
// what else was tried: docs/superpowers/plans/2026-12-30-less-noise.md.
//
// Brightness and colour go through it by themselves, in seven steps each: across, cells, curve, share, spread, both ways, and done. All but the
// last are half as wide and high as the film. Every thread makes four dots of a line there, for which it reads eight.
namespace quiet {
static const char *const Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
constant int Around=2, All=Around*2+1, Bands=8, Steps=64;
// The square of a difference is so small that sixteen bits hold it better this much larger.
constant float Larger=1024;
// Noise is looked for between these, of all from black to white.
constant float Least=.15f/255, Most=6.f/255;

struct Eight { float3 v[All+3]; };
inline Eight line(texture2d<float> from,uint2 at,bool across) {
    Eight all;
    const int most=int(across ? from.get_width() : from.get_height())-1;
    for (int i=0;i<All+3;i++) {
        const uint place=uint(clamp(int(across ? at.x : at.y)+i-Around,0,most));
        all.v[i]=from.read(across ? uint2(place,at.y) : uint2(at.x,place)).rgb;
    }
    return all;
}

// The mean of ten by two dots, and how much they differ. Colour has two numbers, whose differences count together.
template<bool Tint> void acrossOf(texture2d<float> film,texture2d<float,access::write> out,uint2 four) {
    const uint2 at=uint2(four.x*4,four.y);
    if (at.x>=out.get_width() || at.y>=out.get_height()) return;
    const int2 most=int2(film.get_width(),film.get_height())-1;
    float2 middle=0, sums[All+3], squares[All+3];
    for (int i=0;i<All+3;i++) {
        sums[i]=squares[i]=0;
        for (int n=0;n<4;n++) {
            const float2 value=film.read(uint2(clamp((int2(at)+int2(i-Around,0))*2+int2(n&1,n>>1),int2(0),most))).rg;
            if (!i && !n) middle=value;
            sums[i]+=value-middle; squares[i]+=(value-middle)*(value-middle);
        }
    }
    for (int k=0;k<4;k++) {
        float2 sum=0, square=0;
        for (int i=k;i<k+All;i++) { sum+=sums[i]; square+=squares[i]; }
        sum/=All*4; square=max(square/(All*4)-sum*sum,0.f)*Larger;
        const float2 mean=middle+sum;
        out.write(Tint ? float4(mean,square.x+square.y,0) : float4(mean.x,square.x,0,0),uint2(at.x+k,at.y));
    }
}
kernel void quietAcross(texture2d<float> film [[texture(0)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { acrossOf<false>(film,out,at); }
kernel void quietAcrossTint(texture2d<float> film [[texture(0)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { acrossOf<true>(film,out,at); }

// The calmest of four places in each part of the picture: how bright it is, and how much it differs.
template<bool Tint> void cellsOf(texture2d<float> rows,texture2d<float,access::write> out,uint2 at) {
    const uint2 parts=uint2(out.get_width(),out.get_height());
    if (any(at>=parts)) return;
    const float2 size=float2(rows.get_width(),rows.get_height());
    float2 best=float2(0,1);
    for (int n=0;n<4;n++) {
        const int2 place=int2((float2(at)+float2(n&1,n>>1)*.5f+.25f)*size/float2(parts));
        float2 middle=0, sum=0; float inner=0, square=0;
        for (int j=-Around;j<=Around;j++) {
            const float3 row=rows.read(uint2(uint(place.x),uint(clamp(place.y+j,0,int(size.y)-1)))).rgb;
            const float2 mean=Tint ? row.rg : float2(row.r,0);
            if (j==-Around) middle=mean;
            sum+=mean-middle; square+=dot(mean-middle,mean-middle); inner+=Tint ? row.b : row.g;
        }
        sum/=All;
        const float apart=sqrt(max(inner/All/Larger+square/All-dot(sum,sum),0.f));
        if (apart<best.y) best=float2(Tint ? .5f : middle.x+sum.x,apart);
    }
    out.write(float4(best,0,0),at);
}
kernel void quietCells(texture2d<float> rows [[texture(0)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { cellsOf<false>(rows,out,at); }
kernel void quietCellsTint(texture2d<float> rows [[texture(0)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { cellsOf<true>(rows,out,at); }

// How strong the noise is in each of eight bands of brightness.
constant float Finest=.1f/255, Octaves=7;       // from there to 128 times as much, in 64 steps
inline float calmest(thread const ushort *counts,uint all) {
    const float wanted=all*.15f;
    float before=0;
    for (int i=0;i<Steps;i++) {
        const float now=before+counts[i];
        if (now>=wanted && counts[i]) return Finest*exp2((i+(wanted-before)/counts[i])*Octaves/Steps);
        before=now;
    }
    return 0;
}
kernel void quietCurve(texture2d<float> cells [[texture(0)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) {
    if (at.x>=uint(Bands) || at.y>=1) return;
    // The band itself, both beside it, and all.
    ushort counts[4][Steps]={};
    uint sums[4]={};
    for (uint y=0;y<cells.get_height();y++) for (uint x=0;x<cells.get_width();x++) {
        const float2 cell=cells.read(uint2(x,y)).rg;
        // Black bars, and what is as white as it gets, have none.
        if (cell.y<=Least || cell.x<=.02f || cell.x>=.98f) continue;
        const int step=clamp(int(log2(cell.y/Finest)*Steps/Octaves),0,Steps-1), band=clamp(int(cell.x*Bands),0,Bands-1);
        counts[3][step]++; sums[3]++;
        for (int k=0;k<3;k++) if (band==clamp(int(at.x)+k-1,0,Bands-1)) { counts[k][step]++; sums[k]++; }
    }
    float noise=0;
    if (sums[3]>=24) {
        const float all=calmest(counts[3],sums[3]);
        for (int k=0;k<3;k++) {
            // A band with few parts goes by all of them. One in which everything has a pattern would take that for noise, so there is a limit.
            const float own=sums[k] ? calmest(counts[k],sums[k]) : all;
            noise+=min(mix(all,own,min(1.f,sums[k]/80.f)),all*1.5f)*(k==1 ? .5f : .25f);
        }
    }
    // The calmest of four, and of those the calmest: noise as a whole is a quarter stronger.
    out.write(float4(min(noise*1.25f,Most)),at);
}

// How much of the film stays, and what takes the place of the rest.
template<bool Tint> void shareOf(texture2d<float> rows,texture2d<float> curve,texture2d<float,access::write> out,uint2 four) {
    const uint2 at=uint2(four.x,four.y*4);
    if (at.x>=out.get_width() || at.y>=out.get_height()) return;
    const Eight all=line(rows,at,false);
    const float2 middle=Tint ? all.v[3].rg : float2(all.v[3].r,0);
    for (int k=0;k<4;k++) {
        float2 sum=0; float inner=0, square=0;
        for (int i=k;i<k+All;i++) {
            const float2 d=(Tint ? all.v[i].rg : float2(all.v[i].r,0))-middle;
            sum+=d; square+=dot(d,d); inner+=Tint ? all.v[i].b : all.v[i].g;
        }
        sum/=All;
        const float2 mean=middle+sum;
        const float apart=max(inner/All/Larger+square/All-dot(sum,sum),0.f), place=clamp((Tint ? .5f : mean.x)*Bands-.5f,0.f,Bands-1.f);
        const uint low=min(uint(place),uint(Bands-2));
        const float noise=mix(curve.read(uint2(low,0)).r,curve.read(uint2(low+1,0)).r,place-low);
        // A tenth of it stays everywhere, or skin and cloth would look like plastic.
        const float stays=noise>0 ? max(1-2*noise*noise/max(apart,1e-9f),.1f) : 1;
        out.write(Tint ? float4(mean*(1-stays),stays,0) : float4(mean.x*(1-stays),stays,0,0),uint2(at.x,at.y+k));
    }
}
kernel void quietShare(texture2d<float> rows [[texture(0)]],texture2d<float> curve [[texture(1)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { shareOf<false>(rows,curve,out,at); }
kernel void quietShareTint(texture2d<float> rows [[texture(0)]],texture2d<float> curve [[texture(1)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { shareOf<true>(rows,curve,out,at); }

// Each dot goes by the mean of what all the squares say that it is in, so nothing begins or ends with an edge.
inline float4 mean(thread const Eight &all,int k) {
    float3 sum=0;
    for (int i=k;i<k+All;i++) sum+=all.v[i];
    return float4(sum/All,0);
}
kernel void quietSpread(texture2d<float> share [[texture(0)]],texture2d<float,access::write> out [[texture(16)]],uint2 four [[thread_position_in_grid]]) {
    const uint2 at=uint2(four.x*4,four.y);
    if (at.x>=out.get_width() || at.y>=out.get_height()) return;
    const Eight all=line(share,at,true);
    for (int k=0;k<4;k++) out.write(mean(all,k),uint2(at.x+k,at.y));
}
kernel void quietSpreadDown(texture2d<float> share [[texture(0)]],texture2d<float,access::write> out [[texture(16)]],uint2 four [[thread_position_in_grid]]) {
    const uint2 at=uint2(four.x,four.y*4);
    if (at.x>=out.get_width() || at.y>=out.get_height()) return;
    const Eight all=line(share,at,false);
    for (int k=0;k<4;k++) out.write(mean(all,k),uint2(at.x,at.y+k));
}
template<bool Tint,bool Ten> void doneOf(texture2d<float> share,texture2d<float> film,texture2d<float,access::write> out,uint2 at) {
    constexpr sampler between(coord::normalized,address::clamp_to_edge,filter::linear);
    if (at.x>=out.get_width() || at.y>=out.get_height()) return;
    const float3 part=share.sample(between,(float2(at)+.5f)/2/float2(share.get_width(),share.get_height())).rgb;
    const float2 own=film.read(at).rg;
    float2 value=Tint ? part.rg+part.b*own : float2(part.r+part.g*own.r,0);
    // The film's ten bits in sixteen. A fine pattern hides the steps between them, half as strong as one, so that what is left alone stays right.
    if (Ten) value=clamp(floor(value*65535/64+.25f+.5f*fract(52.9829189f*fract(dot(float2(at),float2(.06711056f,.00583715f))))),0.f,1023.f)*64/65535;
    out.write(float4(value,0,1),at);
}
kernel void quietDone(texture2d<float> share [[texture(0)]],texture2d<float> film [[texture(1)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { doneOf<false,false>(share,film,out,at); }
kernel void quietDoneTint(texture2d<float> share [[texture(0)]],texture2d<float> film [[texture(1)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { doneOf<true,false>(share,film,out,at); }
kernel void quietTen(texture2d<float> share [[texture(0)]],texture2d<float> film [[texture(1)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { doneOf<false,true>(share,film,out,at); }
kernel void quietTenTint(texture2d<float> share [[texture(0)]],texture2d<float> film [[texture(1)]],texture2d<float,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]) { doneOf<true,true>(share,film,out,at); }
)metal";
}
