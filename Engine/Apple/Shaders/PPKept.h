#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <vector>

// A network that draws lines crisper than the film has them now and then takes a shade beside a line for the line's own blur, and draws it as part of
// the line. So what it made is compared with the film: made small again and as blurred as the film is, it has to be the film. What is missing is given
// back (PPKeeper.h). For that the film's blur has to be known, and how much of what it shows is only noise. Both are found here.
namespace kept {

// `blur` is how wide the bell is that makes ours as soft as the film, in dots of the film, and `noise` how much a dot differs from those around it.
struct Fit { float blur=0, noise=0; bool any() const { return blur>0; } };

// An old, soft film isn't equally soft all over, and its lines fade out further than a bell. What a wider one explains is no shade that the network left out but
// the film's own haze, and stays out. A crisp film has none of that, and there every shade counts.
inline float widest(const Fit &fit) { return fit.blur*(1+.6f*std::clamp(2*fit.blur-1.5f,0.f,1.f)); }

// How bold lines get. From one side of an edge to the other it is `narrow` dots of the large picture, the edge gets at most `most` times as steep, one that
// is softer than `soft` dots is meant to be soft, and a dark line gets deeper by the share `deep` of what it differs from its surroundings, or paler.
struct Lines { float narrow=1.1f, most=4, soft=2.9f, deep=0; };
// For the places of the slider, from as drawn (-2) to boldest (2).
inline Lines lines(int bold) {
    switch (std::clamp(bold,-2,2)) {
        case -2: return {1.6f,4,2.9f,-.16f};
        case -1: return {1.3f,4,2.9f,-.08f};
        case 1: return {1,4,2.9f,.07f};
        case 2: return {.9f,5,3.1f,.15f};
        default: return {};
    }
}

constexpr float Least=.2f, Step=.075f;
constexpr int Steps=20, Reach=6;        // as many blurs are tried, and none looks further than that

// A bell with its middle first. All of it together is 1.
inline void bell(float wide,int reach,float *out) {
    float sum=0;
    for (int i=0;i<=reach;i++) { out[i]=std::exp(-(float)(i*i)/(2*wide*wide)); sum+=i ? 2*out[i] : out[i]; }
    for (int i=0;i<=reach;i++) out[i]/=sum;
}
inline void blurred(const std::vector<float> &a,int w,int h,float wide,int reach,std::vector<float> &spare,std::vector<float> &out) {
    float k[Reach+1]; bell(wide,reach,k);
    // Beyond its edge a picture goes on as it ends.
    for (int y=0;y<h;y++) {
        const float *in=&a[y*w]; float *o=&spare[y*w];
        for (int x=0;x<w;x++) o[x]=k[0]*in[x];
        for (int i=1;i<=reach;i++) {
            for (int x=i;x<w-i;x++) o[x]+=k[i]*(in[x-i]+in[x+i]);
            for (int x=0;x<w;x++) { if (x>=i && x<w-i) { x=std::max(x,w-i-1); continue; } o[x]+=k[i]*(in[std::max(0,x-i)]+in[std::min(w-1,x+i)]); }
        }
    }
    for (int y=0;y<h;y++) {
        float *o=&out[y*w]; const float *in=&spare[y*w];
        for (int x=0;x<w;x++) o[x]=k[0]*in[x];
        for (int i=1;i<=reach;i++) {
            const float *above=&spare[std::max(0,y-i)*w], *below=&spare[std::min(h-1,y+i)*w];
            for (int x=0;x<w;x++) o[x]+=k[i]*(above[x]+below[x]);
        }
    }
}

// The busiest field of a picture, and what ours became there, as small as the film.
struct Field { int w=0, h=0; std::vector<float> film, ours; float noise=0; };

// `film` and `large` give light from 0 to 1 at a dot, the second one of a picture twice as large. Quick, for both may be written to right after. A picture
// that has hardly any edges gives nothing.
template<class Film,class Large> Field look(const Film &film,const Large &large,int width,int height) {
    const int w=std::min(384,width), h=std::min(216,height);
    if (w<64 || h<64) return {};
    int left=0, top=0; float most=-1;
    const int across=std::max(1,width/w), down=std::max(1,height/h), apart=5;
    for (int j=0;j<down;j++) for (int i=0;i<across;i++) {
        const int x0=i*w, y0=j*h; float sum=0;
        for (int y=y0+2;y<y0+h-2;y+=apart) for (int x=x0+2;x<x0+w-2;x+=apart) sum+=std::fabs(film(x-2,y)+film(x+2,y)+film(x,y-2)+film(x,y+2)-4*film(x,y));
        if (sum>most) { most=sum; left=x0; top=y0; }
    }
    if (most/((w/apart)*(h/apart))<.01f) return {};
    Field field={w,h,std::vector<float>(w*h),std::vector<float>(w*h)};
    for (int y=0;y<h;y++) for (int x=0;x<w;x++) {
        const int u=2*(left+x), v=2*(top+y);
        field.film[y*w+x]=film(left+x,top+y); field.ours[y*w+x]=(large(u,v)+large(u+1,v)+large(u,v+1)+large(u+1,v+1))/4;
    }
    std::vector<float> noise;
    for (int y=1;y<height-1;y+=11) for (int x=1;x<width-1;x+=11) {
        float sum=0;
        for (int j=-1;j<=1;j++) for (int i=-1;i<=1;i++) sum+=film(x+i,y+j);
        noise.push_back(std::fabs(film(x,y)-sum/9));
    }
    std::nth_element(noise.begin(),noise.begin()+noise.size()/2,noise.end());
    field.noise=noise[noise.size()/2];
    return field;
}
// Which bell makes ours the film there. This one takes some milliseconds.
inline Fit measure(const Field &field) {
    const int w=field.w, h=field.h;
    if (!w || !h) return {};
    const std::vector<float> &f=field.film, &a=field.ours;
    std::vector<float> s(w*h), b(w*h), c(w*h);
    float far[Steps];
    std::fill(far,far+Steps,-1.f);
    const auto off=[&](int i) {
        if (i<0 || i>=Steps) return INFINITY;
        if (far[i]>=0) return far[i];
        blurred(a,w,h,Least+Step*i,Reach,s,b);
        for (int k=0;k<w*h;k++) b[k]-=f[k];
        blurred(b,w,h,.8f,2,s,c);
        double sum=0;
        for (int y=4;y<h-4;y++) { float row=0; for (int x=4;x<w-4;x++) row+=c[y*w+x]*c[y*w+x]; sum+=row; }
        return far[i]=(float)sum;
    };
    // It gets better up to the right one and then worse again, so not all are tried.
    int best=1;
    for (int i=1;i<Steps;i+=3) if (off(i)<off(best)) best=i;
    for (int i : {best-2,best-1,best+1,best+2}) if (off(i)<off(best)) best=i;
    return {Least+Step*best,field.noise};
}

// A few dots from all over a picture, by which another scene is told from the same one going on.
constexpr int Spots=32*18;
template<class Film> void spots(const Film &film,int width,int height,float *out) {
    for (int y=0;y<18;y++) for (int x=0;x<32;x++) *out++=film((2*x+1)*width/64,(2*y+1)*height/36);
}
inline bool cut(const float *before,const float *now) {
    float sum=0;
    for (int i=0;i<Spots;i++) sum+=std::fabs(now[i]-before[i]);
    return sum>.06f*Spots;
}

// A film is about as soft from one picture to the next. Another scene may not be, and is believed at once.
inline Fit settled(const Fit &before,const Fit &now) {
    if (!before.any() || !now.any()) return now.any() ? now : before;
    if (std::fabs(now.blur-before.blur)>.2f || now.noise>before.noise*2+.001f || before.noise>now.noise*2+.001f) return now;
    return {before.blur+(now.blur-before.blur)/4,before.noise+(now.noise-before.noise)/4};
}
}
