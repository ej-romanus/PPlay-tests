#include <metal_stdlib>
using namespace metal;
constexpr sampler bilinear(coord::normalized, address::clamp_to_edge, filter::linear);
// Where only a part of the picture is drawn, that begins at "start".
#define KERNEL(name) kernel void name(texture2d<float> a [[texture(0)]], texture2d<float> b [[texture(1)]], texture2d<float,access::write> dst [[texture(16)]], uint2 gid [[thread_position_in_grid]], constant uint2 &start [[buffer(4)]])
#define BEGIN gid+=start; if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return; float2 uv=(float2(gid)+0.5f)/float2(dst.get_width(),dst.get_height());
KERNEL(resample) {
    BEGIN
    dst.write(float4(a.sample(bilinear,uv).rgb,1),gid);
}
constant float3 lumaWeights = float3(0.2126,0.7152,0.0722);
KERNEL(luminance) {
    BEGIN
    dst.write(float4(dot(a.sample(bilinear,uv).rgb,lumaWeights),0,0,1),gid);
}
KERNEL(chrominance) {
    BEGIN
    float3 rgb=a.sample(bilinear,uv).rgb;
    float y=dot(rgb,lumaWeights);
    dst.write(float4((rgb.b-y)/1.8556+0.5,(rgb.r-y)/1.5748+0.5,0,1),gid);
}
// Catmull-Rom.
static float4 curve(float t) {
    return float4(((-.5*t+1)*t-.5)*t,(1.5*t-2.5)*t*t+1,((-1.5*t+2)*t+.5)*t,(.5*t-.5)*t*t);
}
// The same curve in two directions. The sampler mixes two dots at once, so nine looks do for sixteen dots.
static float2 curved(texture2d<float> src,float2 at) {
    constexpr sampler s(coord::pixel,address::clamp_to_edge,filter::linear);
    const float2 base=floor(at);
    const float4 across=curve(at.x-base.x), down=curve(at.y-base.y);
    const float3 x=float3(-.5,across[2]/(across[1]+across[2])+.5,2.5)+base.x, y=float3(-.5,down[2]/(down[1]+down[2])+.5,2.5)+base.y;
    const float3 a=float3(across[0],across[1]+across[2],across[3]), d=float3(down[0],down[1]+down[2],down[3]);
    float2 sum=0;
    for (int j=0;j<3;j++) for (int i=0;i<3;i++) sum+=src.sample(s,float2(x[i],y[j])).rg*a[i]*d[j];
    return sum;
}
KERNEL(combinePlanes) {
    BEGIN
    float y=a.sample(bilinear,uv).r;
    const float2 c=curved(b,uv*float2(b.get_width(),b.get_height())-.5)-.5;
    float r=y+c.y*1.5748, blue=y+c.x*1.8556;
    dst.write(float4(r,(y-r*0.2126-blue*0.0722)/0.7152,blue,1),gid);
}

// Work in a bounded perceptual proxy for shaders trained on normalised RGB.
// 1.0 linear is diffuse white. Reserve range through 10,000 nits.
float3 proxy(float3 linear) {
    return log2(1.0 + 16.0*clamp(linear,0.0,100.0))/log2(1601.0);
}
KERNEL(packEDR) {
    BEGIN
    dst.write(float4(proxy(a.read(gid).rgb),1),gid);
}
KERNEL(debandEDR) {
    BEGIN
    float3 c=proxy(a.read(gid).rgb), sum=c;
    float weight=1;
    for (int k=0;k<8;k++) {
        float angle=float(k)*2.399963;
        float2 offset=float2(cos(angle),sin(angle))*(2+k)/float2(a.get_width(),a.get_height());
        float3 v=proxy(a.sample(bilinear,uv+offset).rgb);
        float w=1-smoothstep(.002,.008,length(c-v));
        weight+=w; sum+=v*w;
    }
    dst.write(float4(sum/weight,1),gid);
}
KERNEL(restoreEDR) {
    BEGIN
    float3 original=a.sample(bilinear,uv).rgb;
    float3 result=b.sample(bilinear,uv).rgb;
    // Keep the original linear signal (including negative P3 components).
    // Apply only bounded detail changes so model overshoot cannot create bright flashes.
    float3 delta=clamp(result-float3(half3(proxy(original))),-.055,.055);
    // One half-float ULP of rounding can differ between texture stores and ALU conversion.
    delta=select(delta,float3(0),abs(delta)<=0.00049);
    float3 corrected=original+(max(original,0.0)+.0625)*(exp2(delta*log2(1601.0))-1.0);
    dst.write(float4(all(isfinite(result)) ? corrected : original,1),gid);
}

// The film's own values, straight from the decoder, as RGB. Colour has a quarter of the pixels
// and is enlarged with a Catmull-Rom curve, from where the film says its samples sit.
struct Video { float2 y, c; float4 mix; float2 place; };
// Four pixels at a time, because they share most of the colour around them.
kernel void fromVideo(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]],
                      texture2d<float,access::write> dst [[texture(16)]], constant Video &v [[buffer(2)]], constant uint2 &start [[buffer(4)]], uint2 at [[thread_position_in_grid]]) {
    at+=start;
    const uint2 corner=at*2, size=uint2(dst.get_width(),dst.get_height());
    if (corner.x>=size.x || corner.y>=size.y) return;
    const float2 one=float2(at)-v.place, two=one+.5, first=floor(one), second=floor(two);
    const float4 across[2]={curve(one.x-first.x),curve(two.x-second.x)}, down[2]={curve(one.y-first.y),curve(two.y-second.y)};
    const int2 more=int2(second-first), last=int2(chroma.get_width(),chroma.get_height())-1;
    float2 sum[4]={0,0,0,0};
    for (int j=0;j<4+more.y;j++) {
        float2 left=0, right=0;
        for (int i=0;i<4+more.x;i++) {
            const float2 c=chroma.read(uint2(clamp(int2(first)+int2(i-1,j-1),int2(0),last))).rg;
            if (i<4) left+=c*across[0][i];
            if (i>=more.x) right+=c*across[1][i-more.x];
        }
        if (j<4) { sum[0]+=left*down[0][j]; sum[1]+=right*down[0][j]; }
        if (j>=more.y) { sum[2]+=left*down[1][j-more.y]; sum[3]+=right*down[1][j-more.y]; }
    }
    for (uint i=0;i<4;i++) {
        const uint2 pixel=corner+uint2(i&1,i>>1);
        if (pixel.x>=size.x || pixel.y>=size.y) continue;
        const float2 c=sum[i]*v.c.x+v.c.y;
        const float y=luma.read(pixel).r*v.y.x+v.y.y;
        dst.write(float4(y+c.y*v.mix.x,y-c.x*v.mix.y-c.y*v.mix.z,y+c.x*v.mix.w,1),pixel);
    }
}

// One plane of the film as the shaders expect it: brightness from 0 to 1, colour around a half. Bands are
// smoothed on the way, as libplacebo does: a pixel that is almost the average of four around it, further out
// each time, becomes that average.
struct Smooth { float rounds, limit, reach, frame; };
static float random(thread float &state) {
    state=fract(state*(34*state+1)/289)*289;
    return fract(state/41);
}
static float4 plane(texture2d<float> src,uint2 gid,float2 scale,constant Smooth &smooth) {
    constexpr sampler s(coord::pixel,address::clamp_to_edge,filter::linear);
    const float2 at=float2(gid)+.5;
    float2 value=src.read(gid).rg*scale.x+scale.y;
    float state=fract((at.x*.0671+at.y*.00584+smooth.frame*.618)*52.98)*289;
    for (int i=1;i<=int(smooth.rounds);i++) {
        const float reach=random(state)*i*smooth.reach, angle=random(state)*2*M_PI_F;
        const float2 o=reach*float2(cos(angle),sin(angle));
        const float2 around=(src.sample(s,at+o).rg+src.sample(s,at-o).rg+src.sample(s,at+o.yx*float2(-1,1)).rg+src.sample(s,at+o.yx*float2(1,-1)).rg)*.25*scale.x+scale.y;
        value=select(value,around,abs(value-around)<smooth.limit/i);
    }
    return float4(value,0,1);
}
kernel void lumaPlane(texture2d<float> src [[texture(0)]], texture2d<float,access::write> dst [[texture(16)]], constant Video &v [[buffer(2)]],
                      constant Smooth &smooth [[buffer(3)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    dst.write(float4(plane(src,gid,v.y,smooth).r,0,0,1),gid);
}
kernel void chromaPlane(texture2d<float> src [[texture(0)]], texture2d<float,access::write> dst [[texture(16)]], constant Video &v [[buffer(2)]],
                        constant Smooth &smooth [[buffer(3)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    dst.write(plane(src,gid,v.c+float2(0,.5),smooth),gid);
}
// Brightness and colour in one, as large as the film, for a network that improves the colour.
kernel void bothPlanes(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]],
                       texture2d<float,access::write> dst [[texture(16)]], constant Video &v [[buffer(2)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    const float2 at=(float2(gid)*.5-v.place+.5)/float2(chroma.get_width(),chroma.get_height());
    dst.write(float4(luma.read(gid).r,chroma.sample(bilinear,at).rg,1),gid);
}
// Both planes together again, whatever size the shaders made them.
kernel void joinPlanes(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]], texture2d<float> film [[texture(2)]],
                       texture2d<float,access::write> dst [[texture(16)]], constant Video &v [[buffer(2)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    // In pixels of the film first, then of its colour, which begins where the film says.
    const float2 own=(float2(gid)+.5)*float2(film.get_width(),film.get_height())/float2(dst.get_width(),dst.get_height())-.5;
    const float2 grown=float2(chroma.get_width(),chroma.get_height())/float2((film.get_width()+1)/2,(film.get_height()+1)/2);
    const float2 c=curved(chroma,(own*.5-v.place+.5)*grown-.5)-.5;
    const float y=luma.read(gid).r;
    dst.write(float4(y+c.y*v.mix.x,y-c.x*v.mix.y-c.y*v.mix.z,y+c.x*v.mix.w,1),gid);
}

// A picture whose red, green and blue are one below the other, without what is around it: how much is beside it, how far apart its
// colours are, the first row of the film that is in it, and what is above that. The rows before stay as they are.
kernel void joinColours(texture2d<float> planes [[texture(0)]], texture2d<float,access::write> dst [[texture(16)]], constant uint4 &place [[buffer(2)]],
                        constant uint2 &start [[buffer(4)]], uint2 gid [[thread_position_in_grid]]) {
    gid+=start;
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height() || gid.y<place.z) return;
    const uint2 at=uint2(gid.x+place.x,gid.y-place.z+place.w);
    dst.write(float4(planes.read(at).r,planes.read(at+uint2(0,place.y)).r,planes.read(at+uint2(0,place.y*2)).r,1),gid);
}

// Colour from the neural engine, blue above red, as shaders have it: both in one, around a half. It stays near the film's own, or else white words and
// grey patterns get coloured edges: between the nine dots of the film's colour around it, half of what lies between those beyond them, and a step of
// eight bits. `film` makes the film's numbers into what the engine gives.
struct Tint { uint rows, none; float2 film; };
static void tintBounds(texture2d<float> film,int2 place,int2 dots,float2 scale,thread float2 &low,thread float2 &high) {
    float2 lo=INFINITY, hi=-INFINITY;
    for (int y=-1;y<=1;y++) for (int x=-1;x<=1;x++) {
        const float2 near=film.read(uint2(clamp(place+int2(x,y),int2(0),dots-1))).rg;
        lo=min(lo,near); hi=max(hi,near);
    }
    low=lo*scale.x+scale.y; high=hi*scale.x+scale.y;
}
kernel void joinTint(texture2d<float> planes [[texture(0)]], texture2d<float> film [[texture(1)]], texture2d<float,access::write> dst [[texture(16)]],
                     constant Tint &tint [[buffer(2)]], constant uint2 &start [[buffer(4)]], uint2 gid [[thread_position_in_grid]]) {
    gid+=start;
    const uint2 size=uint2(dst.get_width(),dst.get_height()), dots=uint2(film.get_width(),film.get_height()), base=gid*2;
    if (base.x>=size.x || base.y>=size.y) return;
    const bool shared=dots.x*2==size.x && dots.y*2==size.y;
    float2 low=0, high=0;
    if (shared) tintBounds(film,int2(gid),int2(dots),tint.film,low,high);
    for (uint j=0;j<2;j++) for (uint i=0;i<2;i++) {
        const uint2 p=base+uint2(i,j);
        if (p.x>=size.x || p.y>=size.y) continue;
        if (!shared) tintBounds(film,int2(p*dots/size),int2(dots),tint.film,low,high);
        const float2 room=.5*(high-low)+1/224.f, own=float2(planes.read(p).r,planes.read(p+uint2(0,tint.rows)).r);
        dst.write(float4(clamp(own,low-room,high+room)+.5,0,1),p);
    }
}

// Sizing for the screen, one direction at a time. Which dots go into one of the picture, and how much each of them counts, was
// worked out for every column and row before (lineFrom in SMPVMetalGraph.mm): where they begin, the ones it stays between, and the shares.
// `under` holds back dark-side ringing beside bright edges. `lit` bit 0 reads in linear light (gamma 2.2), bit 1 writes back from linear light.
struct Line { int taps; float held; float2 scale; float under; int lit; float2 spare; };
template <typename T> static T only(float4 value);
template <> float4 only<float4>(float4 value) { return value; }
template <> float only<float>(float4 value) { return value.r; }
template <> float2 only<float2>(float4 value) { return value.rg; }
template <typename T> static T toLit(T v) { return sign(v)*select(pow(max(abs(v),T(1e-7f)),T(2.2f)),T(0.f),v==T(0.f)); }
template <typename T> static T fromLit(T v) { return sign(v)*select(pow(max(abs(v),T(1e-7f)),T(1/2.2f)),T(0.f),v==T(0.f)); }
// All of a dot, or its brightness alone, which is much less to work out.
template <typename T,typename How> static T sized(texture2d<float> src,How line,constant float *numbers,uint place,uint other,bool across,float2 scale=float2(1,0)) {
    constant float *own=numbers+place*uint(line.taps+3);
    constant int *places=(constant int *)own;
    const int from=places[0], left=places[1], right=places[2];
    T sum=0, low=INFINITY, high=-INFINITY;
    for (int i=0;i<line.taps;i++) {
        const uint at=uint(from+i);
        T value=only<T>(src.read(across ? uint2(at,other) : uint2(other,at)));
        if (line.lit&1) value=toLit(value*scale.x+scale.y);
        sum+=value*own[3+i];
        if (from+i>=left && from+i<=right) { low=min(low,value); high=max(high,value); }
    }
    // Held back where it would leave halos, and dark edges never dip below their darkest neighbour.
    const T kept=clamp(sum,low,high), share=select(T(line.held),T(max(line.held,line.under)),sum<low);
    T out=line.held>0 || line.under>0 ? mix(sum,kept,share) : sum;
    if (line.lit&2) out=fromLit(out);
    else if (!(line.lit&1)) out=out*scale.x+scale.y;
    return out;
}
#define SIZED(name) kernel void name(texture2d<float> a [[texture(0)]], texture2d<float,access::write> dst [[texture(16)]], \
    constant float *numbers [[buffer(1)]], constant Line &line [[buffer(2)]], constant uint2 &start [[buffer(4)]], uint2 gid [[thread_position_in_grid]])
SIZED(sizeAcross) {
    gid+=start;
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    dst.write(float4(sized<float4>(a,line,numbers,gid.x,gid.y,true).rgb,1),gid);
}
SIZED(sizeDown) {
    gid+=start;
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    dst.write(float4(sized<float4>(a,line,numbers,gid.y,gid.x,false).rgb,1),gid);
}
// Brightness by itself, and then the other way, where its colour joins it. That goes straight to the size of the screen.
SIZED(lumaAcross) {
    gid+=start;
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    dst.write(float4(sized<float>(a,line,numbers,gid.x,gid.y,true,line.scale),0,0,1),gid);
}
struct Join { Line line; float4 mix; float2 tint, step, begin; };
// `more` is what colour gets besides its own.
static float3 joined(float y,float2 tint,constant Join &join,float2 more=float2(0)) {
    const float2 c=tint*join.tint.x+join.tint.y+more;
    return float3(y+c.y*join.mix.x,y-c.x*join.mix.y-c.y*join.mix.z,y+c.x*join.mix.w);
}
// Where a network drew lines far crisper than the film has them, the film's colour beside them would be a soft glow. So that gets what light loses when it is
// stored as few and as soft as colour is, and enlarged as colour is: `stored` is that light, and `changes` says for every two by two dots of colour how
// much blue and red go with it (PPFollower.mm). At most 100 steps of ten bits, and not past grey: light on a thin black line in something green falls so far
// that the line would turn purple.
struct Stored { float4 across, down; float2 film, by, scale, none; };
kernel void asStored(texture2d<float> light [[texture(0)]], texture2d<float,access::write> dst [[texture(16)]], constant Stored &how [[buffer(2)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    float sum=0;
    // From the middles of the film's dots, and so from four of light that is twice as large. Beyond the picture its edge goes on, not what else the texture has.
    for (int j=0;j<3;j++) for (int i=0;i<3;i++)
        sum+=how.across[i]*how.down[j]*light.sample(bilinear,clamp(float2(gid*2)+float2(i,j)-.5f,float2(.5f),how.film-.5f)*how.by).r;
    dst.write(float4((sum*how.scale.x+how.scale.y)*Room+Below,0,0,1),gid);
}
static float2 led(float y,float2 tint,float2 at,texture2d<float> stored,texture2d<float> changes,constant Join &join) {
    const float2 by=changes.sample(bilinear,(at*.5f+.25f)/float2(changes.get_width(),changes.get_height())).rg;
    const float2 own=tint*join.tint.x+join.tint.y, more=clamp(by*((y-(curved(stored,at).r-Below)/Room)*876),float2(-100),float2(100))/896;
    // Little by little within four steps of 255 from grey, or grain in colour would turn that on and off.
    return select(more,mix(more,-own,saturate(abs(own)*64)),own*(own+more)<0.f);
}
// Each of the two ways to end has a kernel with that and one without. Without it `Led` is false, and nothing asks for the last two textures.
template <bool Led> static void endLuma(texture2d<float> luma,texture2d<float> chroma,texture2d<float> stored,texture2d<float> changes,texture2d<float,access::write> dst,
                                        constant float *numbers,constant Join &join,uint2 gid) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    const float y=sized<float>(luma,join.line,numbers,gid.y,gid.x,false,join.line.scale);
    const float2 at=float2(gid)*join.step+join.begin, tint=curved(chroma,at);
    dst.write(float4(joined(y,tint,join,Led ? led(y,tint,at,stored,changes,join) : float2(0)),1),gid);
}
kernel void lumaDown(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]], texture2d<float,access::write> dst [[texture(16)]],
                     constant float *numbers [[buffer(1)]], constant Join &join [[buffer(2)]], uint2 gid [[thread_position_in_grid]]) {
    endLuma<false>(luma,chroma,luma,luma,dst,numbers,join,gid);
}
kernel void lumaDownLed(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]], texture2d<float> stored [[texture(2)]], texture2d<float> changes [[texture(3)]],
                        texture2d<float,access::write> dst [[texture(16)]], constant float *numbers [[buffer(1)]], constant Join &join [[buffer(2)]], uint2 gid [[thread_position_in_grid]]) {
    endLuma<true>(luma,chroma,stored,changes,dst,numbers,join,gid);
}
// The same for a picture that gets smaller both ways, which is quicker (PPStrips.h). Colour that isn't between its dots yet comes from beside
// it, or else its numbers begin at `place`.
ACROSS(lightSmaller,tintSmaller,float)
// For a film's own brightness, which is made into light first (PPSizing.h), matching SDR gamma 2.2 (dim room default).
struct Lit { float2 scale; float4 operator()(float4 value) const { return toLit(value*scale.x+scale.y); } };
// Sigmoidized light (bend 6.5, middle 0.75) for enlarging: keeps high-contrast edges and text crisp without halos, continuous outside 0..1.
constant float SigBend=6.5, SigMid=.75, SigLow=.0075772347, SigSpan=.82790631;
struct Sig {
    float2 scale;
    float4 operator()(float4 value) const {
        const float4 v=value*scale.x+scale.y, l=clamp(v,0.f,1.f);
        const float4 s=SigMid-log(1/(l*l*SigSpan+SigLow)-1)/SigBend;
        return select(s,v,v<0.f || v>1.f);
    }
};
static float4 fromSig(float4 s) {
    const float4 l=(1/(1+exp(SigBend*(SigMid-clamp(s,0.f,1.f))))-SigLow)/SigSpan;
    return select(sqrt(max(l,0.f)),s,s<0.f || s>1.f);
}
struct LitStrip { Strip line; float2 scale; };
kernel void litSmaller(texture2d<float> film [[texture(0)]], texture2d<float,access::write> out [[texture(16)]], constant short4 *numbers [[buffer(1)]],
                       constant LitStrip &lit [[buffer(2)]], constant uint2 &start [[buffer(4)]], uint2 at [[thread_position_in_grid]]) {
    at+=start;
    if (at.x*4>=out.get_width() || at.y*2>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,lit.line,numbers,at.x,at.y,true,sums,Lit{lit.scale});
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) out.write(float4(sums[s][k]),uint2(at.x*4+k,at.y*2+s));
}
kernel void sigSmaller(texture2d<float> film [[texture(0)]], texture2d<float,access::write> out [[texture(16)]], constant short4 *numbers [[buffer(1)]],
                       constant LitStrip &lit [[buffer(2)]], constant uint2 &start [[buffer(4)]], uint2 at [[thread_position_in_grid]]) {
    at+=start;
    if (at.x*4>=out.get_width() || at.y*2>=out.get_height()) return;
    float4 sums[2];
    strip<1>(film,lit.line,numbers,at.x,at.y,true,sums,Sig{lit.scale});
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) out.write(float4(sums[s][k]),uint2(at.x*4+k,at.y*2+s));
}
struct Meeting { Join join; Strip light, tint; int place, lit; };
template <bool Led> static void endSmaller(texture2d<float> luma,texture2d<float> chroma,texture2d<float> stored,texture2d<float> changes,texture2d<float,access::write> dst,
                                           constant short4 *numbers,constant Meeting &meeting,uint2 at) {
    const uint2 first=at*uint2(2,4);
    if (first.x>=dst.get_width() || first.y>=dst.get_height()) return;
    float4 y[2], c[4];
    strip<1>(luma,meeting.light,numbers,at.y,at.x,false,y);
    if (meeting.lit==1) for (uint s=0;s<2;s++) y[s]=fromLit(y[s]);
    else if (meeting.lit==2) for (uint s=0;s<2;s++) y[s]=fromSig(y[s]);
    if (meeting.place) strip<2>(chroma,meeting.tint,numbers+meeting.place,at.y,at.x,false,c);
    for (uint s=0;s<2;s++) for (uint k=0;k<4;k++) {
        const uint2 gid=first+uint2(s,k);
        const float2 from=float2(gid)*meeting.join.step+meeting.join.begin;
        const float2 tint=meeting.place ? float2(c[s][k],c[2+s][k]) : curved(chroma,from);
        dst.write(float4(joined(y[s][k],tint,meeting.join,Led ? led(y[s][k],tint,from,stored,changes,meeting.join) : float2(0)),1),gid);
    }
}
kernel void smallerDown(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]], texture2d<float,access::write> dst [[texture(16)]],
                        constant short4 *numbers [[buffer(1)]], constant Meeting &meeting [[buffer(2)]], constant uint2 &start [[buffer(4)]],
                        uint2 at [[thread_position_in_grid]]) {
    endSmaller<false>(luma,chroma,luma,luma,dst,numbers,meeting,at+start);
}
kernel void smallerDownLed(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]], texture2d<float> stored [[texture(2)]], texture2d<float> changes [[texture(3)]],
                           texture2d<float,access::write> dst [[texture(16)]], constant short4 *numbers [[buffer(1)]], constant Meeting &meeting [[buffer(2)]],
                           constant uint2 &start [[buffer(4)]], uint2 at [[thread_position_in_grid]]) {
    endSmaller<true>(luma,chroma,stored,changes,dst,numbers,meeting,at+start);
}

// For the viewer's own shaders that want to work with light, or with light bent so that edges keep their shape.
constant float bend=6.5, middle=.75, low=.003637, span=.989114;
KERNEL(toLight) {
    BEGIN
    dst.write(float4(pow(max(a.read(gid).rgb,0.f),2.4f),1),gid);
}
KERNEL(fromLight) {
    BEGIN
    dst.write(float4(pow(max(a.read(gid).rgb,0.f),1/2.4f),1),gid);
}
KERNEL(toSigmoid) {
    BEGIN
    const float3 light=pow(saturate(a.read(gid).rgb),2.4f);
    dst.write(float4(middle-log(1/(light*span+low)-1)/bend,1),gid);
}
KERNEL(fromSigmoid) {
    BEGIN
    const float3 light=(1/(1+exp(bend*(middle-a.read(gid).rgb)))-low)/span;
    dst.write(float4(pow(max(light,0.f),1/2.4f),1),gid);
}
// Moves a picture by less than a dot.
kernel void shift(texture2d<float> a [[texture(0)]], texture2d<float,access::write> dst [[texture(16)]], constant float2 &by [[buffer(2)]],
                  uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    const float2 at=float2(gid)+by, base=floor(at);
    const float4 across=curve(at.x-base.x), down=curve(at.y-base.y);
    const int2 last=int2(a.get_width(),a.get_height())-1;
    float4 sum=0;
    for (int j=0;j<4;j++) for (int i=0;i<4;i++) sum+=a.read(uint2(clamp(int2(base)+int2(i-1,j-1),int2(0),last)))*across[i]*down[j];
    dst.write(sum,gid);
}
