#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <vector>

// Some studios move red and blue away from green by a part of a dot, everywhere in the picture, for the look of a lens: Frieren has red 0.45 dots
// further right and down. Beside every line that leaves pink on one side and blue on the other, and enlarging makes it wider. Here it is found.
namespace aside {

// What a film stores of colour is half as large as its light, so of the finest edges only two thirds of a shift are left to see. That was measured
// with pictures without one that were shifted by a known part of a dot and stored that way.
constexpr float Kept=1.5f;

// How far red and blue lie from green, in dots of the film, to the right and down.
struct Shift {
    float red[2]={0,0}, blue[2]={0,0};
    bool any() const { return red[0] || red[1] || blue[0] || blue[1]; }
    bool operator==(const Shift &o) const { return red[0]==o.red[0] && red[1]==o.red[1] && blue[0]==o.blue[0] && blue[1]==o.blue[1]; }
};
inline float apart(const Shift &a,const Shift &b) {
    return std::max({std::fabs(a.red[0]-b.red[0]),std::fabs(a.red[1]-b.red[1]),std::fabs(a.blue[0]-b.blue[0]),std::fabs(a.blue[1]-b.blue[1])});
}
// Less than a seventh of a dot between two answers is chance.
inline bool alike(const Shift &a,const Shift &b) { return a.any()==b.any() && apart(a,b)<=.15f; }
// How the film's numbers become red, green and blue, as SMPVVideo has it.
struct Colours { float y[2], c[2], mix[4]; };

// The middle of the picture is looked at, in fields, and each has its say. So a bright lamp doesn't decide for all.
constexpr int Wide=960, High=540, Across=5, Down=3;

// Fine detail of one colour: a little softer, and then what stands out.
inline void detail(std::vector<float> &a,int w,int h,std::vector<float> &b) {
    static const float t[4]={.33268f,.23509f,.08295f,.01462f};       // a bell 1.2 dots wide
    for (int y=0;y<h;y++) {
        const float *in=&a[y*w]; float *out=&b[y*w];
        for (int x=0;x<w;x++) out[x]=0;
        for (int x=3;x<w-3;x++) out[x]=t[0]*in[x]+t[1]*(in[x-1]+in[x+1])+t[2]*(in[x-2]+in[x+2])+t[3]*(in[x-3]+in[x+3]);
    }
    for (int y=3;y<h-3;y++) {
        const float *q=&b[y*w]; float *out=&a[y*w];
        for (int x=0;x<w;x++) out[x]=t[0]*q[x]+t[1]*(q[x-w]+q[x+w])+t[2]*(q[x-2*w]+q[x+2*w])+t[3]*(q[x-3*w]+q[x+3*w]);
    }
    std::fill(b.begin(),b.end(),0.f);
    for (int y=4;y<h-4;y++) { const float *q=&a[y*w]; float *out=&b[y*w]; for (int x=4;x<w-4;x++) out[x]=q[x-1]+q[x+1]+q[x-w]+q[x+w]-4*q[x]; }
}
inline float middle(std::vector<float> &v) { std::nth_element(v.begin(),v.begin()+v.size()/2,v.end()); return v[v.size()/2]; }

// NO where the picture has too few edges to tell, and none found where it has no shift. `Dot` is what the film stores: eight bits, or ten in the upper part of sixteen.
template<class Dot> bool measure(const Dot *light,size_t lightRow,const Dot *colour,size_t colourRow,int width,int height,const Colours &film,Shift &found) {
    const int w=std::min(Wide,width)&~1, h=std::min(High,height)&~1, left=((width-w)/2)&~1, top=((height-h)/2)&~1;
    if (w<320 || h<180) return false;
    std::vector<float> part[3], spare(w*h);
    for (auto &p:part) p.resize(w*h);
    const int lastX=width/2-1, lastY=height/2-1;
    for (int y=0;y<h;y++) {
        // Colour lies on the left one of two dots, and between two rows.
        const int row=(top+y)>>1, other=std::clamp(row+((y&1) ? 1 : -1),0,lastY);
        const Dot *in=light+(top+y)*lightRow+left, *near=colour+row*colourRow, *far=colour+other*colourRow;
        float *r=&part[0][y*w], *g=&part[1][y*w], *b=&part[2][y*w];
        for (int x=0;x<w;x++) {
            const int at=(left+x)>>1, next=std::min(at+(x&1),lastX);
            const float u=.375f*(near[2*at]+near[2*next])+.125f*(far[2*at]+far[2*next]), v=.375f*(near[2*at+1]+near[2*next+1])+.125f*(far[2*at+1]+far[2*next+1]);
            const float l=in[x]*film.y[0]+film.y[1], cb=u*film.c[0]+film.c[1], cr=v*film.c[0]+film.c[1];
            r[x]=l+cr*film.mix[0]; g[x]=l-cb*film.mix[1]-cr*film.mix[2]; b[x]=l+cb*film.mix[3];
        }
    }
    for (auto &p:part) { detail(p,w,h,spare); p.swap(spare); }
    std::vector<float> said[4];
    const std::vector<float> &green=part[1];
    for (int j=0;j<Down;j++) for (int i=0;i<Across;i++) {
        // The least squares of colour = k * (green moved by a little), for both at once: green, and how it rises to the right and down.
        double a[3][3]={}, sum[2][3]={};
        const int x0=std::max(5,i*w/Across), x1=std::min(w-5,(i+1)*w/Across), y0=std::max(5,j*h/Down), y1=std::min(h-5,(j+1)*h/Down);
        for (int y=y0;y<y1;y++) {
            float row[12]={};
            for (int x=x0;x<x1;x++) {
                const int at=y*w+x;
                const float g=green[at], gx=(green[at-1]-green[at+1])/2, gy=(green[at-w]-green[at+w])/2, r=part[0][at], b=part[2][at];
                const float add[12]={g*g,g*gx,g*gy,gx*gx,gx*gy,gy*gy,r*g,r*gx,r*gy,b*g,b*gx,b*gy};
                for (int k=0;k<12;k++) row[k]+=add[k];
            }
            a[0][0]+=row[0]; a[0][1]+=row[1]; a[0][2]+=row[2]; a[1][1]+=row[3]; a[1][2]+=row[4]; a[2][2]+=row[5];
            for (int k=0;k<3;k++) { sum[0][k]+=row[6+k]; sum[1][k]+=row[9+k]; }
        }
        const double dots=std::max(1,(x1-x0)*(y1-y0));
        if (a[0][0]/dots<.004*.004) continue;       // nothing but flat colour
        a[1][0]=a[0][1]; a[2][0]=a[0][2]; a[2][1]=a[1][2];
        const auto of=[](const double (&m)[3][3]) { return m[0][0]*(m[1][1]*m[2][2]-m[1][2]*m[2][1])-m[0][1]*(m[1][0]*m[2][2]-m[1][2]*m[2][0])+m[0][2]*(m[1][0]*m[2][1]-m[1][1]*m[2][0]); };
        const double whole=of(a);
        // Edges that all run one way say nothing of how far it is along them.
        if (!(whole>1e-3*a[0][0]*a[1][1]*a[2][2])) continue;
        float way[4]; bool like=true;
        for (int k=0;k<2;k++) {
            double part[3];
            for (int c=0;c<3;c++) { double m[3][3]; for (int y=0;y<3;y++) for (int x=0;x<3;x++) m[y][x]=x==c ? sum[k][y] : a[y][x]; part[c]=of(m)/whole; }
            like=like && part[0]>.3;        // or that colour has other edges than green here
            way[2*k]=Kept*float(part[1]/part[0]); way[2*k+1]=Kept*float(part[2]/part[0]);
        }
        if (like) for (int k=0;k<4;k++) said[k].push_back(way[k]);
    }
    if (said[0].size()<5) return false;
    // Fields have to agree on it, three of five, or nearly all have to point the same way and half of them be near. A field with few edges is often far off
    // by itself, though the whole is plain to see. In 910 pictures of 52 anime and cartoons the first found 73 and both together 95. Each of the 22 has
    // less colour beside its lines once it is put back, up to 38% less, and in the shows that have none not one more is found.
    std::vector<float> each[4], off;
    for (int k=0;k<4;k++) each[k]=said[k];
    const Shift all={{middle(each[0]),middle(each[1])},{middle(each[2]),middle(each[3])}};
    for (size_t i=0;i<said[0].size();i++) off.push_back(apart({{said[0][i],said[1][i]},{said[2][i],said[3][i]}},all));
    std::sort(off.begin(),off.end());
    const float far=apart(all,Shift());
    const auto along=[](const Shift &a,const Shift &b) { return a.red[0]*b.red[0]+a.red[1]*b.red[1]+a.blue[0]*b.blue[0]+a.blue[1]*b.blue[1]; };
    size_t same=0;
    for (size_t i=0;i<off.size();i++) if (along({{said[0][i],said[1][i]},{said[2][i],said[3][i]}},all)>.4f*along(all,all)) same++;
    const bool agree=off[(off.size()*3-1)/5]<=std::max(.1f,.35f*far) || (off[(off.size()-1)/2]<=.5f*far && same*20>=off.size()*17);
    found=far>=.2f && far<1.5f && agree ? all : Shift();
    return true;
}

// Some films have it in all their shots and some only in a few, so each shot is looked at by itself.
class Watch {
public:
    static const int Across=32, Down=18;
private:
    static const int New=12;            // steps of 255 between two pictures, on average, when the second is of another shot
    static const int Early=24;          // so many pictures into a shot, one answer is enough
    uint8_t before[Across*Down];
    bool there=false;
    int since=0, number=0;
    Shift now;
    // What the last answer said, if that was something new in the middle of a shot, and when the next picture is asked.
    Shift other;
    bool doubts=false;
    int again=0;
public:
    void clear() { const int last=number; *this=Watch(); number=last+1; }
    const Shift &shift() const { return now; }
    // Which shot it is in. An answer takes some milliseconds, and the next shot can have begun by then.
    int shot() const { return number; }
    // Whether this picture should be measured: the first of a shot, two soon after it, which may have begun with a flash, and then one now and then.
    template<class Dot> bool wants(const Dot *light,size_t row,int width,int height) {
        long sum=0;
        for (int y=0;y<Down;y++) for (int x=0;x<Across;x++) {
            const Dot dot=light[(size_t)((2*y+1)*height/(2*Down))*row+(size_t)((2*x+1)*width/(2*Across))];
            const uint8_t value=sizeof(Dot)==2 ? uint8_t(dot>>8) : uint8_t(dot);
            uint8_t &old=before[y*Across+x];
            sum+=std::abs((int)value-old); old=value;
        }
        if (!there || sum>(long)New*Across*Down) { since=0; number++; doubts=false; }
        there=true;
        const int at=since++;
        return at==0 || at==3 || at==12 || at%96==48 || (doubts && at==again);
    }
    // It stays as it is while answers are alike, so that colours don't move as long as a shot goes on. Later in a shot a flash, or something out of
    // focus that goes by, can hide it for a moment, so there two pictures have to say the same before anything changes.
    void add(const Shift &one,int of) {
        if (of!=number) return;
        if (alike(one,now)) { doubts=false; return; }
        if (since<=Early || (doubts && alike(one,other))) { now=one; doubts=false; return; }
        other=one; doubts=true; again=since+6;
    }
};

}
