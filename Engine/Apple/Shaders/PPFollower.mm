#import "PPFollower.h"
#include <algorithm>
#include <iterator>

// The same as Soft in the kernels.
struct Soft {
    float start[2], by[2];                                  // where the first dot of the screen lies among the blocks, and how far the next is
    float across[4], down[4];                               // how much of light goes to a dot of colour: one dot before it, its own, and one after it
    float nearAcross[4], nearDown[4], wideAcross[4], wideDown[4];   // makes light as soft as colour is on this screen, and as soft as the nine dots around one
    float scale[2], more, sharp, instead, most, least, trust, from, damp, comp, bg;
};

// In a film with real people, cloth of two colours can be equally light. Red then changes a lot with next to nothing in light, and the grain in light, which
// colour never had, becomes teeth of red and green along the edge. So there the two have to go together before anything is done, and large slopes where
// light doesn't fully explain colour are damped in proportion to slope squared (which is how much luma grain would be amplified).
static void keepsGrainOut(Soft &soft) { soft.from=.2f; soft.trust=4; soft.damp=2; }

// How soft colour is along one axis depends on how many dots of the film there are for one of the screen. Fitted to films, for those that are enlarged
// with the network that makes both, and for those that get smaller with PPSmaller's curves.
static void softAxis(double step,bool grows,float near[4],float wide[4]) {
    struct Fit { double step; float beside, two; };
    static constexpr Fit Larger[]={{.4,.5118f,-.0399f},{.5,.4073f,-.0573f},{.6,.3369f,-.0609f},{.7,.2630f,-.0542f},{.7934,.2046f,-.0453f},{.9,.1549f,-.0366f}};
    static constexpr Fit Smaller[]={{1,.3270f,-.0372f},{1.11,.3334f,-.0616f},{1.25,.3059f,-.0671f},{1.4,.2707f,-.0652f},{1.5868,.2307f,-.0603f},{1.8,.1904f,-.0494f},
        {2,.1664f,-.0423f},{2.4,.1518f,-.0378f}};
    const Fit *b=grows ? std::begin(Larger) : std::begin(Smaller), *last=(grows ? std::end(Larger) : std::end(Smaller))-1, *a=b;
    step=std::min(std::max(step,b->step),last->step);
    while (b->step<step) a=b++;
    const float part=a==b ? 0 : (float)((step-a->step)/(b->step-a->step)), beside=a->beside+(b->beside-a->beside)*part, two=a->two+(b->two-a->two)*part;
    const float middle=1-2*(beside+two);
    near[0]=middle; near[1]=beside; near[2]=two;
    // The mean of three of those would take seven dots. What is on the outermost ones counts on those before them.
    wide[0]=(middle+2*beside)/3; wide[1]=(middle+beside+two)/3; wide[2]=(beside+2*two)/3;
}
static Soft softFor(const double step[2],bool grows) {
    Soft soft={};
    softAxis(step[0],grows && step[0]<1,soft.nearAcross,soft.wideAcross);
    softAxis(step[1],grows && step[1]<1,soft.nearDown,soft.wideDown);
    // `more` is how much more colour gets where it is too soft, `sharp` the same for what is finest of all, and `instead` how much of colour's own
    // finest detail light's takes the place of. `most` is the most that changes, of 1023. `least` is fine detail that is too little to tell, and
    // `trust` how soon the two are taken to go together, once they do by more than `from` of 1. In 1080p a dot of colour is six of this screen's, so more
    // of it is missing.
    soft.most=60; soft.instead=1;
    soft.more=grows ? 1.5f : 1; soft.sharp=grows ? 4 : 3; soft.least=grows ? 10 : 3; soft.trust=grows ? 6.5f : 10;
    return soft;
}

static const char *const Kernels=R"metal(
#include <metal_stdlib>
using namespace metal;
struct Soft { float2 start, by; float4 across, down, nearAcross, nearDown, wideAcross, wideDown; float2 scale; float more, sharp, instead, most, least, trust, from, damp, comp, bg; };
constexpr sampler quads(coord::normalized,address::clamp_to_edge,filter::nearest);
constexpr sampler between(coord::normalized,address::clamp_to_edge,filter::linear);
// An ordinary film comes here once light and colour have met, as red, green and blue. HDR has them apart, as numbers of ten bits.
constant bool Met [[function_constant(0)]];
constant bool Apart=!Met;
// How many dots of colour a block has each way. The finest detail of two by two is all that they have.
constant bool Small [[function_constant(1)]];
constant bool Big=!Small;
constant int Block=Small ? 2 : 4;
// How much red, green and blue there is in light, and how colour goes into them: red's into red, blue's into green, red's into green, blue's into blue.
struct Mix { float4 light, colour; };
// The four dots from this one on. They come as those below, left and right, and then those above, right and left.
template <typename T> float4 firsts(texture2d<T> from,float2 dot) { return float4(from.gather(quads,(dot+1)/float2(from.get_width(),from.get_height()),int2(0),component::x)); }
template <typename T> float4 seconds(texture2d<T> from,float2 dot) { return float4(from.gather(quads,(dot+1)/float2(from.get_width(),from.get_height()),int2(0),component::y)); }
template <typename T> float4 thirds(texture2d<T> from,float2 dot) { return float4(from.gather(quads,(dot+1)/float2(from.get_width(),from.get_height()),int2(0),component::z)); }
// What each dot has that the four it is one of don't all have.
half4 fineAbove(half4 above,half4 below) { const half4 sums=above+above.yxwz+below+below.yxwz; return above-sums/4; }
// What light, blue and red do in every block of the film's own dots of colour, by themselves and together, and then only what is finest of them. All
// of it in steps of ten bits, and an eighth of the squares, which half floats can hold for the hardest edge there is. 4 by 4 dots at a time.
kernel void blocksOf(texture2d<ushort> light [[texture(0),function_constant(Apart)]],texture2d<ushort> colour [[texture(1),function_constant(Apart)]],
                     texture2d<float> light1 [[texture(5),function_constant(Met)]],texture2d<float> colour1 [[texture(6),function_constant(Met)]],
                     texture2d<half,access::write> one [[texture(2)]],texture2d<half,access::write> two [[texture(3)]],
                     texture2d<half,access::write> three [[texture(4),function_constant(Big)]],
                     texture2d<half,access::write> one4 [[texture(7),function_constant(Small)]],texture2d<half,access::write> two4 [[texture(8),function_constant(Small)]],
                     texture2d<half,access::write> dn4 [[texture(9),function_constant(Small)]],constant Soft &by [[buffer(0)]],uint2 at [[thread_position_in_grid]]) {
    const uint2 blocks=uint2(one.get_width(),one.get_height());
    if (any(at*(4/Block)>=blocks)) return;
    // Counted from a dot in the middle, half floats are exact enough.
    const uint2 dot=at*4;
    float3 base;
    if (Met) base=float3(light1.read(min(dot*2+4,uint2(light1.get_width(),light1.get_height())-1)).x*by.scale.x,
        colour1.read(min(dot+2,uint2(colour1.get_width(),colour1.get_height())-1)).xy*by.scale.y);
    else base=float3(float(light.read(min(dot*2+4,uint2(light.get_width(),light.get_height())-1)).x)*by.scale.x,
        float2(colour.read(min(dot+2,uint2(colour.get_width(),colour.get_height())-1)).xy)*by.scale.y);
    // Light where colour's dots are, and as soft as they are: from the film's dots -1 to 7, two by two.
    const half4 across=half4(by.across), down=half4(by.down);
    half4 l[4], u[4], v[4];
    for (int j=0;j<5;j++) {
        half4 before[2], own[2]; half2 last=0;
        for (int i=0;i<5;i++) {
            const float2 from=float2(dot*2)-1+2*float2(i,j);
            const half4 four=half4((Met ? firsts(light1,from) : firsts(light,from))*by.scale.x-base.x);
            if (i==4) { last=four.wx; continue; }
            before[0][i]=four.w; own[0][i]=four.z; before[1][i]=four.x; own[1][i]=four.y;
        }
        const half4 above=across.x*before[0]+across.y*own[0]+across.z*half4(before[0].yzw,last.x);
        const half4 below=across.x*before[1]+across.y*own[1]+across.z*half4(before[1].yzw,last.y);
        if (j) l[j-1]+=down.z*above;
        if (j<4) l[j]=down.x*above+down.y*below;
    }
    for (int j=0;j<2;j++) {
        half4 blue[2], red[2];
        for (int i=0;i<2;i++) {
            const float2 from=float2(dot)+2*float2(i,j);
            blue[i]=half4((Met ? firsts(colour1,from) : firsts(colour,from))*by.scale.y-base.y);
            red[i]=half4((Met ? seconds(colour1,from) : seconds(colour,from))*by.scale.y-base.z);
        }
        u[j*2]=half4(blue[0].wz,blue[1].wz); u[j*2+1]=half4(blue[0].xy,blue[1].xy);
        v[j*2]=half4(red[0].wz,red[1].wz); v[j*2+1]=half4(red[0].xy,red[1].xy);
    }
    if (Small) {
        float3 sm[4]; float sv[4]; float4 sp[4];
        for (int j=0;j<2;j++) {
            const half4 a=l[j*2], b=l[j*2+1], c=u[j*2], d=u[j*2+1], e=v[j*2], f=v[j*2+1];
            for (int i=0;i<2;i++) {
                const float4 y=float4(i ? half4(a.zw,b.zw) : half4(a.xy,b.xy)), p=float4(i ? half4(c.zw,d.zw) : half4(c.xy,d.xy)), q=float4(i ? half4(e.zw,f.zw) : half4(e.xy,f.xy)), q25=.25;
                const float3 mean=float3(metal::dot(y,q25),metal::dot(p,q25),metal::dot(q,q25));
                const float vy=max(metal::dot(y,y)/4-mean.x*mean.x,0.f)/8;
                const float4 pr=(float4(metal::dot(y,p),metal::dot(y,q),metal::dot(p,p),metal::dot(q,q))/4-float4(mean.x*mean.yz,mean.yz*mean.yz))/8;
                const int idx=j*2+i;
                sm[idx]=mean+base-512; sv[idx]=vy; sp[idx]=pr;
                const uint2 to=at*2+uint2(i,j);
                if (!any(to>=blocks)) { one.write(half4(half3(sm[idx]),half(vy)),to); two.write(half4(pr),to); }
            }
        }
        const float3 here=sm[0];
        float3 mean=0, dn=0; float4 pairs=0; float lightSum=0;
        for (int j=0;j<2;j++) for (int i=0;i<2;i++) {
            const int ci=(at.x*2+i<blocks.x) ? i : 0, cj=(at.y*2+j<blocks.y) ? j : 0, idx=cj*2+ci;
            const float3 off=sm[idx]-here;
            mean+=.25f*off; lightSum+=.25f*(sv[idx]*8+off.x*off.x); pairs+=.25f*(sp[idx]*8+float4(off.x*off.yz,off.yz*off.yz));
            dn+=.25f*float3(sv[idx],sp[idx].xy);
        }
        const float vy=max(lightSum-mean.x*mean.x,0.f);
        const float4 pr=pairs-float4(mean.x*mean.yz,mean.yz*mean.yz);
        one4.write(half4(half3(here+mean),half(vy/8)),at);
        two4.write(half4(pr/8),at);
        dn4.write(half4(half3(dn),0),at);
        return;
    }
    float3 mean=0, fines=0; float4 pairs=0; float square=0;
    for (int j=0;j<4;j++) {
        const float4 a=float4(l[j]), b=float4(u[j]), c=float4(v[j]), all=1;
        mean+=float3(metal::dot(a,all),metal::dot(b,all),metal::dot(c,all));
        square+=metal::dot(a,a); pairs+=float4(metal::dot(a,b),metal::dot(a,c),metal::dot(b,b),metal::dot(c,c));
        const int other=j^1;
        const float4 fine=float4(fineAbove(l[j],l[other]));
        fines+=float3(metal::dot(fine,fine),metal::dot(fine,float4(fineAbove(u[j],u[other]))),metal::dot(fine,float4(fineAbove(v[j],v[other]))));
    }
    mean/=16; square=max(square/16-mean.x*mean.x,0.f)/8; pairs=(pairs/16-float4(mean.x*mean.yz,mean.yz*mean.yz))/8; fines/=16*8;
    one.write(half4(half3(mean+base-512),half(square)),at);
    two.write(half4(pairs),at);
    three.write(half4(half3(fines),0),at);
}
// `changes` has how much of light's detail goes to blue and red, and how much of what is finest of all. `keeps` has how much of its own finest
// detail colour gives up for that. The blocks around count as well, so that nothing jumps from one to the next.
kernel void howTheyGoTogether(texture2d<float,access::read> one [[texture(0)]],texture2d<float,access::read> two [[texture(1)]],
                              texture2d<float,access::read> three [[texture(2),function_constant(Big)]],
                              texture2d<half,access::write> changes [[texture(3)]],texture2d<half,access::write> keeps [[texture(4)]],
                              constant Soft &by [[buffer(0)]],uint2 at [[thread_position_in_grid]]) {
    const int2 last=int2(one.get_width(),one.get_height())-1;
    if (any(int2(at)>last)) return;
    // Counted from the block in the middle.
    const float3 here=one.read(at).xyz;
    float3 mean=0, fines=0; float4 pairs=0; float light=0;
    for (int y=-1;y<=1;y++) for (int x=-1;x<=1;x++) {
        const uint2 p=uint2(clamp(int2(at)+int2(x,y),int2(0),last));
        const float share=(x ? .25f : .5f)*(y ? .25f : .5f);
        const float4 a=one.read(p), b=two.read(p);
        const float3 off=a.xyz-here;
        mean+=share*off; light+=share*(a.w*8+off.x*off.x); pairs+=share*(b*8+float4(off.x*off.yz,off.yz*off.yz));
        fines+=share*8*(Small ? float3(a.w,b.xy) : three.read(p).xyz);
    }
    light=max(light-mean.x*mean.x,0.f)+5;
    const float2 both=pairs.xy-mean.x*mean.yz, tint=max(pairs.zw-mean.yz*mean.yz,0.f)+1;
    const float2 slope=clamp(both/light,-4.f,4.f), sure=clamp(both*both/(light*tint),0.f,1.f);
    // Where much of colour isn't explained by light (three paints in a drawing, or iso-luminant cloth), 20 steps or more, less is done.
    const float2 rest=(tint-1)*(1-sure)/400, calm=1/(1+rest*rest);
    // How much of the finest detail that light says there should be is gone from colour. Large slopes on noisy edges are damped by slope^2*(1-r^2).
    float2 close=clamp((sure-by.from)*by.trust,0.f,1.f);
    if (by.damp>0) close/=1+by.damp*slope*slope*(1-sure);
    const float2 gate=by.from>0 ? close*calm : calm, instead=by.instead*sure*gate;
    const float2 gone=(1-clamp(slope*fines.yz/(slope*slope*fines.x+by.least),0.f,1.f))*close;
    const float2 kept=slope*gate;
    changes.write(half4(half2(kept*(1+by.more*gone)),half2(kept*(by.sharp*gone)+slope*instead)),at);
    keeps.write(half4(half2(instead),0,0),at);
}
// Four by four dots of the screen at once, from the eight by eight around them.
kernel void followed(texture2d<ushort> light [[texture(0),function_constant(Apart)]],texture2d<ushort> colour [[texture(1),function_constant(Apart)]],
                     texture2d<float> film [[texture(5),function_constant(Met)]],constant Mix &meets [[buffer(1),function_constant(Met)]],
                     texture2d<half> changes [[texture(2)]],texture2d<half> keeps [[texture(3)]],texture2d<ushort,access::write> out [[texture(4),function_constant(Apart)]],
                     texture2d<float,access::write> shown [[texture(6),function_constant(Met)]],constant Soft &by [[buffer(0)]],uint2 at [[thread_position_in_grid]]) {
    const uint2 dot=at*4, size=Met ? uint2(shown.get_width(),shown.get_height()) : uint2(out.get_width(),out.get_height());
    if (any(dot>=size)) return;
    const uint2 middle=min(dot+2,size-1);
    float3 base;
    if (Met) {
        const float4 own=film.read(middle);
        const float sum=metal::dot(own.xyz,meets.light.xyz);
        base=float3(sum*876,(own.z-sum)*(896/meets.colour.w),(own.x-sum)*(896/meets.colour.x));
    } else base=float3(float(light.read(middle).x),float2(colour.read(middle).xy))/64;
    // Each dot's own light and colour, light as soft as colour and softer still, and the sums of the nine dots around it.
    const half4 nearA=half4(by.nearAcross), nearD=half4(by.nearDown), wideA=half4(by.wideAcross), wideD=half4(by.wideDown);
    half4 own[4], soft[4]={}, softer[4]={}, blue[4], red[4], blues[4]={}, reds[4]={};
    for (int j=0;j<4;j++) {
        half4 l[2][2], u[2][2], v[2][2];                    // above and below, left and right
        for (int i=0;i<4;i++) {
            const float2 from=float2(dot)-2+2*float2(i,j);
            half4 y, b, r;
            if (Met) {
                const float4 r_=firsts(film,from), g_=seconds(film,from), b_=thirds(film,from), sum=r_*meets.light.x+g_*meets.light.y+b_*meets.light.z;
                y=half4(sum*876-base.x); b=half4((b_-sum)*(896/meets.colour.w)-base.y); r=half4((r_-sum)*(896/meets.colour.x)-base.z);
            } else { y=half4(firsts(light,from)/64-base.x); b=half4(firsts(colour,from)/64-base.y); r=half4(seconds(colour,from)/64-base.z); }
            const int side=i/2, k=i%2*2;
            l[0][side][k]=y.w; l[0][side][k+1]=y.z; l[1][side][k]=y.x; l[1][side][k+1]=y.y;
            u[0][side][k]=b.w; u[0][side][k+1]=b.z; u[1][side][k]=b.x; u[1][side][k+1]=b.y;
            v[0][side][k]=r.w; v[0][side][k+1]=r.z; v[1][side][k]=r.x; v[1][side][k+1]=r.y;
        }
        for (int s=0;s<2;s++) {
            const int row=2*j+s-2;
            const half4 a=l[s][0], b=l[s][1], here=half4(a.zw,b.xy), sides=half4(a.yzw,b.x)+half4(a.w,b.xyz), ends=a+b;
            const half4 one=nearA.x*here+nearA.y*sides+nearA.z*ends, two=wideA.x*here+wideA.y*sides+wideA.z*ends;
            for (int y=0;y<4;y++) { const int far=abs(row-y); if (far<3) { soft[y]+=nearD[far]*one; softer[y]+=wideD[far]*two; } }
            if (row<-1 || row>4) continue;
            const half4 c=half4(u[s][0].zw,u[s][1].xy), d=half4(v[s][0].zw,v[s][1].xy);
            const half4 three=c+half4(u[s][0].yzw,u[s][1].x)+half4(u[s][0].w,u[s][1].xyz), six=d+half4(v[s][0].yzw,v[s][1].x)+half4(v[s][0].w,v[s][1].xyz);
            for (int y=0;y<4;y++) if (abs(row-y)<2) { blues[y]+=three; reds[y]+=six; }
            if (row>=0 && row<4) { own[row]=here; blue[row]=c; red[row]=d; }
        }
    }
    for (int y=0;y<4;y++) {
        const half4 fine=own[y]-soft[y], finest=soft[y]-softer[y], b=blue[y]-blues[y]/9, r=red[y]-reds[y]/9;
        for (int x=0;x<4;x++) {
            const uint2 to=dot+uint2(x,y);
            if (any(to>=size)) continue;
            // Between the middles of four blocks.
            const float2 place=by.start+by.by*float2(to);
            const half4 gets=changes.sample(between,place);
            const float2 more=clamp(float2(gets.xy*fine[x]+gets.zw*finest[x]-keeps.sample(between,place).xy*half2(b[x],r[x])),-by.most,by.most);
            if (Met) {
                const float2 tint=more/896;
                shown.write(film.read(to)+float4(tint.y*meets.colour.x,-tint.x*meets.colour.y-tint.y*meets.colour.z,tint.x*meets.colour.w,0),to);
            } else out.write(ushort4(ushort2(clamp(round(float2(blue[y][x],red[y][x])+base.yz+more),0.f,1023.f))<<6,0,0),to);
        }
    }
}
// ---- Dual-scale (2x2 + 4x4) Guided HDR downscale path ----
static void tentSolve(texture2d<float,access::read> one,texture2d<float,access::read> two,int2 at,int2 last,constant Soft &by,
                      thread float2 &slope,thread float2 &sure,thread float2 &gate,thread float &mg,thread float2 &mt) {
    const float3 here=one.read(uint2(at)).xyz;
    float3 mean=0; float4 pairs=0; float light=0;
    for (int y=-1;y<=1;y++) for (int x=-1;x<=1;x++) {
        const uint2 p=uint2(clamp(at+int2(x,y),int2(0),last));
        const float share=(x ? .25f : .5f)*(y ? .25f : .5f);
        const float4 a=one.read(p), b=two.read(p);
        const float3 off=a.xyz-here;
        mean+=share*off; light+=share*(a.w*8+off.x*off.x); pairs+=share*(b*8+float4(off.x*off.yz,off.yz*off.yz));
    }
    mg=here.x+mean.x; mt=here.yz+mean.yz;
    light=max(light-mean.x*mean.x,0.f)+5;
    const float2 both=pairs.xy-mean.x*mean.yz, tint=max(pairs.zw-mean.yz*mean.yz,0.f)+1;
    slope=clamp(both/light,-4.f,4.f); sure=clamp(both*both/(light*tint),0.f,1.f);
    const float2 rest=(tint-1)*(1-sure)/400, calm=1/(1+rest*rest);
    float2 close=clamp((sure-by.from)*by.trust,0.f,1.f);
    if (by.damp>0) close/=1+by.damp*slope*slope*(1-sure);
    gate=by.from>0 ? close*calm : calm;
}
kernel void solve4(texture2d<float,access::read> one4 [[texture(0)]],texture2d<float,access::read> two4 [[texture(1)]],
                   texture2d<float,access::read> dn4 [[texture(2)]],texture2d<half,access::write> c0 [[texture(3)]],
                   texture2d<half,access::write> c1 [[texture(4)]],texture2d<half,access::write> c2 [[texture(5)]],
                   constant Soft &by [[buffer(0)]],uint2 at [[thread_position_in_grid]]) {
    const int2 last=int2(one4.get_width(),one4.get_height())-1;
    if (any(int2(at)>last)) return;
    float2 slope, sure, gate, mt; float mg;
    tentSolve(one4,two4,int2(at),last,by,slope,sure,gate,mg,mt);
    float3 dn=0;
    for (int y=-1;y<=1;y++) for (int x=-1;x<=1;x++) {
        const uint2 p=uint2(clamp(int2(at)+int2(x,y),int2(0),last));
        dn+=((x ? .25f : .5f)*(y ? .25f : .5f))*dn4.read(p).xyz;
    }
    c0.write(half4(half2(slope),half2(sure)),at);
    c1.write(half4(half2(gate),half(mg),half(dn.x)),at);
    c2.write(half4(half2(mt),half2(dn.yz)),at);
}
kernel void blend2(texture2d<float,access::read> one2 [[texture(0)]],texture2d<float,access::read> two2 [[texture(1)]],
                   texture2d<float> c0 [[texture(2)]],texture2d<float> c1 [[texture(3)]],texture2d<float> c2 [[texture(4)]],
                   texture2d<half,access::write> rawB [[texture(5)]],texture2d<half,access::write> rawR [[texture(6)]],
                   constant Soft &by [[buffer(0)]],uint2 at [[thread_position_in_grid]]) {
    const int2 last=int2(one2.get_width(),one2.get_height())-1;
    if (any(int2(at)>last)) return;
    float2 s2, r2, g2s, mt2; float mg2;
    tentSolve(one2,two2,int2(at),last,by,s2,r2,g2s,mg2,mt2);
    const float2 uv=(float2(at)+.5f)/float2(c0.get_width()*2,c0.get_height()*2);
    const float4 a0=c0.sample(between,uv), a1=c1.sample(between,uv), a2=c2.sample(between,uv);
    const float2 s4=a0.xy, r4=a0.zw, g4=a1.xy, mt4=a2.xy, N4=a2.zw*8;
    const float mg4=a1.z, D4=a1.w*8;
    const float2 w2=clamp((r2-r4)*4.f,0.f,1.f);
    const float2 slope=mix(s4,s2,w2), gate=mix(g4,g2s,w2), mt=mix(mt4,mt2,w2);
    const float2 mg=mix(float2(mg4),float2(mg2),w2);
    const float2 s2D=slope*slope*D4;
    const float2 kept=clamp(slope*N4/(s2D+1e-4f),0.f,1.f);
    const float2 missClean=clamp(((1-kept)*(D4/(D4+2.f))-.25f)/.75f,0.f,1.f);
    const float2 has=clamp(slope*N4/(s2D+3.f),0.f,1.f);
    const float2 missEnc=clamp((1-has-.15f)/.85f,0.f,1.f);
    const float2 g2=clamp(max(missClean,float2(by.comp))*gate,0.f,1.f);
    const float2 slopeEff=slope*(1+by.bg*by.comp*missEnc*gate);
    const float2 kL=slopeEff*gate, kA2=slopeEff*g2, kB=(mt-slopeEff*mg)*g2;
    rawB.write(half4(half(kL.x),half(kA2.x),half(kB.x),half(g2.x)),at);
    rawR.write(half4(half(kL.y),half(kA2.y),half(kB.y),half(g2.y)),at);
}
// Exact replicate-padded 3x3 tent filter via 4 hardware bilinear samples.
kernel void smooth2(texture2d<half> rawB [[texture(0)]],texture2d<half> rawR [[texture(1)]],
                    texture2d<half,access::write> coeffB [[texture(2)]],texture2d<half,access::write> coeffR [[texture(3)]],
                    uint2 at [[thread_position_in_grid]]) {
    const uint2 size=uint2(coeffB.get_width(),coeffB.get_height());
    if (any(at>=size)) return;
    const float2 inv=1/float2(size), p00=float2(at)*inv, p10=float2(at+uint2(1,0))*inv, p01=float2(at+uint2(0,1))*inv, p11=float2(at+uint2(1,1))*inv;
    const half4 sb=.25h*(rawB.sample(between,p00)+rawB.sample(between,p10)+rawB.sample(between,p01)+rawB.sample(between,p11));
    const half4 sr=.25h*(rawR.sample(between,p00)+rawR.sample(between,p10)+rawR.sample(between,p01)+rawR.sample(between,p11));
    coeffB.write(sb,at); coeffR.write(sr,at);
}
// Fast single-filter application for dual-scale HDR: 16x16 threads output 32x32 via shared-memory 5x5 near(L) and gathered colour.
kernel void followedMS(texture2d<ushort> light [[texture(0)]],texture2d<ushort> colour [[texture(1)]],
                       texture2d<half> coeffB [[texture(2)]],texture2d<half> coeffR [[texture(3)]],
                       texture2d<ushort,access::write> out [[texture(4)]],constant Soft &by [[buffer(0)]],
                       uint2 tid [[thread_position_in_threadgroup]],uint2 gid [[threadgroup_position_in_grid]]) {
    threadgroup half sh[36][36];
    const uint2 size=uint2(out.get_width(),out.get_height());
    const float2 baseDot=float2(gid*32)-2;
    const int flat=int(tid.y*16+tid.x);
    for (int k=flat;k<324;k+=256) {
        const int gx=k%18, gy=k/18;
        const half4 y=half4(firsts(light,baseDot+2*float2(gx,gy))/64.f-512.f);
        sh[gy*2][gx*2]=y.w; sh[gy*2][gx*2+1]=y.z;
        sh[gy*2+1][gx*2]=y.x; sh[gy*2+1][gx*2+1]=y.y;
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    const uint2 dot=gid*32+tid*2;
    if (any(dot>=size)) return;
    const half3 nA=half3(by.nearAcross.xyz), nD=half3(by.nearDown.xyz);
    const int tx=int(tid.x)*2+2, ty=int(tid.y)*2+2;
    half2 ln0=0, ln1=0;
    for (int dy=-2;dy<=3;dy++) {
        const half2 h=half2(sh[ty+dy][tx],sh[ty+dy][tx+1]);
        const half2 s=half2(sh[ty+dy][tx-1]+sh[ty+dy][tx+1],sh[ty+dy][tx]+sh[ty+dy][tx+2]);
        const half2 e=half2(sh[ty+dy][tx-2]+sh[ty+dy][tx+2],sh[ty+dy][tx-1]+sh[ty+dy][tx+3]);
        const half2 r=nA.x*h+nA.y*s+nA.z*e;
        if (dy<=2) ln0+=nD[abs(dy)]*r;
        if (dy>=-1) ln1+=nD[abs(dy-1)]*r;
    }
    const half4 ub=half4(firsts(colour,float2(dot))/64.f-512.f), ur=half4(seconds(colour,float2(dot))/64.f-512.f);
    const float4 ls=float4(sh[ty][tx],sh[ty][tx+1],sh[ty+1][tx],sh[ty+1][tx+1]);
    const float4 lns=float4(float2(ln0),float2(ln1)), dl=ls-lns;
    const float4 csB=float4(ub.w,ub.z,ub.x,ub.y), csR=float4(ur.w,ur.z,ur.x,ur.y);
    for (int i=0;i<4;i++) {
        const uint2 to=dot+uint2(i&1,i>>1);
        if (any(to>=size)) continue;
        const float2 place=by.start+by.by*float2(to);
        const float4 kb=float4(coeffB.sample(between,place)), kr=float4(coeffR.sample(between,place));
        const float2 more=clamp(float2(kb.x*dl[i]+kb.y*lns[i]+kb.z-kb.w*csB[i],kr.x*dl[i]+kr.y*lns[i]+kr.z-kr.w*csR[i]),-by.most,by.most);
        out.write(ushort4(ushort2(clamp(round(float2(csB[i],csR[i])+512+more),0.f,1023.f))<<6,0,0),to);
    }
}
)metal";

// The same as Mix in the kernels.
struct Mix { float light[4], colour[4]; };

static NSArray<id<MTLComputePipelineState>> *makeSteps(id<MTLDevice> device,BOOL met) {
    NSError *error=nil;
    id<MTLLibrary> library=[device newLibraryWithSource:@(Kernels) options:nil error:&error];
    auto build=[&](NSString *name,bool isMet,bool isSmall) -> id<MTLComputePipelineState> {
        MTLFunctionConstantValues *how=[MTLFunctionConstantValues new];
        [how setConstantValue:&isMet type:MTLDataTypeBool atIndex:0];
        [how setConstantValue:&isSmall type:MTLDataTypeBool atIndex:1];
        id<MTLFunction> fn=[library newFunctionWithName:name constantValues:how error:&error];
        return fn ? [device newComputePipelineStateWithFunction:fn error:&error] : nil;
    };
    NSMutableArray *steps=[NSMutableArray new];
    for (NSString *name in @[@"blocksOf",@"howTheyGoTogether",@"followed"]) {
        id<MTLComputePipelineState> step=build(name,met,met);
        if (step.maxTotalThreadsPerThreadgroup<64) {
#ifdef DEBUG
            NSLog(@"Colour that follows light: %@",error);
#endif
            return nil;
        }
        [steps addObject:step];
    }
    if (!met) {
        id<MTLComputePipelineState> extra[]={build(@"blocksOf",false,true),build(@"solve4",false,true),
            build(@"blend2",false,true),build(@"smooth2",false,true),build(@"followedMS",false,true)};
        for (int i=0;i<5;i++) {
            id<MTLComputePipelineState> s=extra[i];
            if (s.maxTotalThreadsPerThreadgroup<(i==4 ? 256u : 64u)) {
#ifdef DEBUG
                NSLog(@"Colour that follows light (ms): %@",error);
#endif
                return nil;
            }
            [steps addObject:s];
        }
    }
    return steps;
}
// The same three steps for every film. They are made once, and who asks for them meanwhile waits.
static NSArray<id<MTLComputePipelineState>> *stepsOn(id<MTLDevice> device,BOOL met) {
    static NSMutableDictionary<NSNumber *,NSArray *> *known;
    static dispatch_once_t once;
    dispatch_once(&once,^{ known=[NSMutableDictionary dictionary]; });
    @synchronized (known) {
        NSNumber *key=@(device.registryID<<1|(met ? 1 : 0));
        if (!known[key]) known[key]=makeSteps(device,met);
        return known[key];
    }
}

@implementation PPFollower {
    id<MTLDevice> _device;
    BOOL _met;
    NSUInteger _block;                              // how many dots of colour each block has across and down
    id<MTLComputePipelineState> _steps[3];
    id<MTLComputePipelineState> _ms[5];             // dual-scale 2x2+4x4 HDR downscale steps
    id<MTLTexture> _before;                         // where the picture goes first
    NSArray<id<MTLTexture>> *_all;                  // what is known of each block, and what comes of it
    NSArray<id<MTLTexture>> *_msTex;                // dual-scale intermediate textures (2x2 & 4x4)
}
- (instancetype)initWithDevice:(id<MTLDevice>)device { return [self initWithDevice:device met:NO]; }
- (instancetype)initWithDevice:(id<MTLDevice>)device met:(BOOL)met {
    if (!(self=[super init])) return nil;
    _device=device; _met=met; _block=met ? 2 : 4; _sharper=1;
    NSArray<id<MTLComputePipelineState>> *steps=stepsOn(device,met);
    if (!steps) return nil;
    for (int step=0;step<3;step++) _steps[step]=steps[step];
    if (!met) for (int step=0;step<5;step++) _ms[step]=steps[3+step];
    return self;
}
- (id<MTLTexture>)textureOf:(MTLPixelFormat)kind width:(NSUInteger)width height:(NSUInteger)height {
    MTLTextureDescriptor *what=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:kind width:width height:height mipmapped:NO];
    what.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    what.storageMode=MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:what];
}
- (id<MTLTexture>)changesFor:(id<MTLTexture>)colour {
    const NSUInteger across=(colour.width+_block-1)/_block, down=(colour.height+_block-1)/_block;
    if (_all && _all[0].width==across && _all[0].height==down) return _all[3];
    const MTLPixelFormat kinds[]={MTLPixelFormatRGBA16Float,MTLPixelFormatRGBA16Float,MTLPixelFormatRGBA16Float,MTLPixelFormatRGBA16Float,MTLPixelFormatRG16Float};
    NSMutableArray *made=[NSMutableArray new];
    _all=nil;
    for (int i=0;i<5;i++) {
        // What is finest is all there is in a small block.
        id<MTLTexture> one=_met && i==2 ? made[1] : [self textureOf:kinds[i] width:across height:down];
        if (!one) return nil;
        [made addObject:one];
    }
    _all=made;
    return _all[3];
}
- (id<MTLTexture>)placeFor:(NSUInteger)width height:(NSUInteger)height film:(id<MTLTexture>)colour {
    if (![self changesFor:colour]) return nil;
    if (_before.width==width && _before.height==height) return _before;
    _before=nil;
    return _before=[self textureOf:_met ? MTLPixelFormatRGBA16Float : MTLPixelFormatRG16Uint width:width height:height];
}
- (BOOL)ensureMSFor:(id<MTLTexture>)colour {
    const NSUInteger w2=(colour.width+1)/2, h2=(colour.height+1)/2, w4=(w2+1)/2, h4=(h2+1)/2;
    if (_msTex && _msTex[0].width==w2 && _msTex[0].height==h2) return YES;
    _msTex=nil;
    // 0..1: one2, two2 (reused as coeffB, coeffR after blend2); 2..4: one4, two4, dn4 (w4xh4); 5..7: c0, c1, c2 (w4xh4); 8..9: rawB, rawR (w2xh2)
    NSMutableArray *made=[NSMutableArray new];
    for (int i=0;i<10;i++) {
        const BOOL coarse=i>=2 && i<=7;
        id<MTLTexture> t=[self textureOf:MTLPixelFormatRGBA16Float width:coarse ? w4 : w2 height:coarse ? h4 : h2];
        if (!t) return NO;
        [made addObject:t];
    }
    _msTex=made;
    return YES;
}
- (void)follow:(id<MTLTexture>)light into:(id<MTLTexture>)out film:(PPFollowed)film on:(id<MTLComputeCommandEncoder>)encoder {
    Soft soft=softFor(film.step,film.grown);
    if (!_standard && !film.grown && [self ensureMSFor:film.colour]) {
        if (!_drawn) keepsGrainOut(soft);
        soft.most=120;
        soft.comp=(float)std::min(1.,std::max(0.,(_sharper-1.)/.30));
        soft.bg=1.3f;
        const NSUInteger w2=_msTex[0].width, h2=_msTex[0].height, w4=_msTex[2].width, h4=_msTex[2].height;
        const NSUInteger films[]={film.light.width,film.light.height}, screens[]={out.width,out.height}, blocks[]={w2,h2};
        for (int way=0;way<2;way++) {
            const double first=films[way]/2.-.5-(screens[way]/2.-.5)*film.step[way], tint=first/2-film.place[way];
            soft.start[way]=(float)(((tint-.5)/2.+.5)/blocks[way]); soft.by[way]=(float)(film.step[way]/4./blocks[way]);
            float *share=way ? soft.down : soft.across;
            const bool amid=film.place[way]>.1;
            share[0]=amid ? 0 : .25f; share[1]=.5f; share[2]=amid ? .5f : .25f;
            soft.scale[way]=film.scale[way];
        }
        auto run=[&](int step,NSUInteger width,NSUInteger height) {
            [encoder setComputePipelineState:_ms[step]];
            [encoder dispatchThreadgroups:MTLSizeMake((width+7)/8,(height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
        };
        auto set=[&](id<MTLTexture> t,NSUInteger at) { [encoder setTexture:t atIndex:at]; };
        [encoder setBytes:&soft length:sizeof(soft) atIndex:0];
        // 1. 2x2 moments + fused 4x4 pooled moments
        set(film.light,0); set(film.colour,1); set(_msTex[0],2); set(_msTex[1],3);
        set(_msTex[2],7); set(_msTex[3],8); set(_msTex[4],9);
        run(0,w4,h4);
        // 2. Solve coarse 4x4
        set(_msTex[2],0); set(_msTex[3],1); set(_msTex[4],2); set(_msTex[5],3); set(_msTex[6],4); set(_msTex[7],5);
        run(1,w4,h4);
        // 3. Solve fine 2x2 + confidence-blend with coarse 4x4
        set(_msTex[0],0); set(_msTex[1],1); set(_msTex[5],2); set(_msTex[6],3); set(_msTex[7],4); set(_msTex[8],5); set(_msTex[9],6);
        run(2,w2,h2);
        // 4. Guided-filter 3x3 tent post-smooth (reuses one2/two2 as coeffB/coeffR)
        set(_msTex[8],0); set(_msTex[9],1); set(_msTex[0],2); set(_msTex[1],3);
        run(3,w2,h2);
        // 5. Fast shared-memory single-filter application (16x16 threads = 32x32 output pixels)
        set(light,0); set(_before,1); set(_msTex[0],2); set(_msTex[1],3); set(out,4);
        [encoder setComputePipelineState:_ms[4]];
        [encoder dispatchThreadgroups:MTLSizeMake((out.width+31)/32,(out.height+31)/32,1) threadsPerThreadgroup:MTLSizeMake(16,16,1)];
        return;
    }
    if (_standard) {
        const bool fine=film.step[0]>1 && film.step[1]>1;
        soft.more=1; soft.sharp=fine ? 1 : 2; soft.instead=fine ? .25f : .5f; soft.least=10; soft.trust=4;
        if (_drawn) { soft.sharp*=(float)_sharper; soft.instead*=(float)std::min(2.,std::max(1.,_sharper)); }
        else keepsGrainOut(soft);
    } else {
        if (!_drawn) keepsGrainOut(soft);
        soft.sharp*=(float)_sharper;
    }
    [self run:soft film:film dots:out on:encoder last:^{
        [encoder setTexture:light atIndex:0]; [encoder setTexture:self->_before atIndex:1]; [encoder setTexture:out atIndex:4];
    }];
}
- (void)followInto:(id<MTLTexture>)shown mix:(const float *)mix film:(PPFollowed)film on:(id<MTLComputeCommandEncoder>)encoder {
    Soft soft=softFor(film.step,film.grown);
    // Ordinary films keep more of their colour, and less of it is wrong. Smaller blocks and a smaller share do most for them, and in 4K half of that.
    const bool fine=film.step[0]>1 && film.step[1]>1;
    soft.more=1; soft.sharp=fine ? 1 : 2; soft.instead=fine ? .25f : .5f; soft.least=10; soft.trust=4;
    // With more of light's, more of its own goes as well. For HDR that is all of it from the start.
    if (_drawn) { soft.sharp*=(float)_sharper; soft.instead*=(float)std::min(2.,std::max(1.,_sharper)); }
    else keepsGrainOut(soft);
    // From how colour goes into the three to how much of each is light.
    const float green=1/(1+mix[2]/mix[0]+mix[1]/mix[3]);
    const Mix how={{green*mix[2]/mix[0],green,green*mix[1]/mix[3],0},{mix[0],mix[1],mix[2],mix[3]}};
    [self run:soft film:film dots:shown on:encoder last:^{
        [encoder setBytes:&how length:sizeof(how) atIndex:1];
        [encoder setTexture:self->_before atIndex:5]; [encoder setTexture:shown atIndex:6];
    }];
}
- (void)findChanges:(PPFollowed)film on:(id<MTLComputeCommandEncoder>)encoder {
    // As for other drawn films, only that light counts in one, and not its finest detail by itself. With twice as much of `more` colour goes too far beyond
    // what is around it (31 December).
    Soft soft={};
    soft.more=.5f; soft.least=10; soft.trust=4;
    [self run:soft film:film dots:nil on:encoder last:nil];
}
// `last` gives the last step what it reads besides the blocks, and where it writes. The numbers of the textures are those in the kernels. Without it that
// step is someone else's.
- (void)run:(Soft)soft film:(PPFollowed)film dots:(id<MTLTexture>)out on:(id<MTLComputeCommandEncoder>)encoder last:(void (NS_NOESCAPE ^)(void))last {
    id<MTLTexture> one=_all[0], two=_all[1], three=_all[2], changes=_all[3], keeps=_all[4];
    const NSUInteger films[]={film.light.width,film.light.height}, screens[]={out.width,out.height}, blocks[]={one.width,one.height};
    for (int way=0;way<2;way++) {
        // Both pictures have the same middle. A block's own is one and a half dots of colour after its first, or half a one, and is half of a block.
        const double first=films[way]/2.-.5-(screens[way]/2.-.5)*film.step[way], tint=first/2-film.place[way];
        soft.start[way]=(float)(((tint-(_block-1)/2.)/_block+.5)/blocks[way]); soft.by[way]=(float)(film.step[way]/2/_block/blocks[way]);
        // Colour that lies on a dot of light was made from those on both sides as well, and colour between two of them from these.
        float *share=way ? soft.down : soft.across;
        const bool amid=film.place[way]>.1;
        share[0]=amid ? 0 : .25f; share[1]=.5f; share[2]=amid ? .5f : .25f;
        soft.scale[way]=film.scale[way];
    }
    auto run=[&](int step,NSUInteger width,NSUInteger height) {
        [encoder setComputePipelineState:_steps[step]];
        [encoder dispatchThreadgroups:MTLSizeMake((width+7)/8,(height+7)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    };
    auto set=[&](id<MTLTexture> texture,NSUInteger at) { [encoder setTexture:texture atIndex:at]; };
    [encoder setBytes:&soft length:sizeof(soft) atIndex:0];
    set(film.light,_met ? 5 : 0); set(film.colour,_met ? 6 : 1); set(one,2); set(two,3); if (!_met) set(three,4);
    run(0,(one.width*_block+3)/4,(one.height*_block+3)/4);
    set(one,0); set(two,1); set(changes,3); set(keeps,4); if (!_met) set(three,2);
    run(1,one.width,one.height);
    if (!last) return;
    set(changes,2); set(keeps,3);
    last();
    run(2,(out.width+3)/4,(out.height+3)/4);
}
@end
