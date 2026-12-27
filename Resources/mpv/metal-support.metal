#include <metal_stdlib>
using namespace metal;
constexpr sampler bilinear(coord::normalized, address::clamp_to_edge, filter::linear);
#define KERNEL(name) kernel void name(texture2d<float> a [[texture(0)]], texture2d<float> b [[texture(1)]], texture2d<float,access::write> dst [[texture(16)]], uint2 gid [[thread_position_in_grid]])
#define BEGIN if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return; float2 uv=(float2(gid)+0.5f)/float2(dst.get_width(),dst.get_height());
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
KERNEL(combinePlanes) {
    BEGIN
    float y=a.sample(bilinear,uv).r;
    const float2 at=uv*float2(b.get_width(),b.get_height())-.5, base=floor(at);
    const float4 across=curve(at.x-base.x), down=curve(at.y-base.y);
    const int2 last=int2(b.get_width(),b.get_height())-1;
    float2 c=-.5;
    for (int j=0;j<4;j++) for (int i=0;i<4;i++)
        c+=b.read(uint2(clamp(int2(base)+int2(i-1,j-1),int2(0),last))).rg*across[i]*down[j];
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
kernel void fromVideo(texture2d<float> luma [[texture(0)]], texture2d<float> chroma [[texture(1)]],
                      texture2d<float,access::write> dst [[texture(16)]], constant Video &v [[buffer(2)]], uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    const float2 at=float2(gid)*.5-v.place, base=floor(at);
    const float4 across=curve(at.x-base.x), down=curve(at.y-base.y);
    const int2 last=int2(chroma.get_width(),chroma.get_height())-1;
    float2 c=0;
    for (int j=0;j<4;j++) for (int i=0;i<4;i++)
        c+=chroma.read(uint2(clamp(int2(base)+int2(i-1,j-1),int2(0),last))).rg*across[i]*down[j];
    c=c*v.c.x+v.c.y;
    const float y=luma.read(gid).r*v.y.x+v.y.y;
    dst.write(float4(y+c.y*v.mix.x,y-c.x*v.mix.y-c.y*v.mix.z,y+c.x*v.mix.w,1),gid);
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
    const float2 at=(own*.5-v.place+.5)*grown-.5, base=floor(at);
    const float4 across=curve(at.x-base.x), down=curve(at.y-base.y);
    const int2 last=int2(chroma.get_width(),chroma.get_height())-1;
    float2 c=-.5;
    for (int j=0;j<4;j++) for (int i=0;i<4;i++)
        c+=chroma.read(uint2(clamp(int2(base)+int2(i-1,j-1),int2(0),last))).rg*across[i]*down[j];
    const float y=luma.read(gid).r;
    dst.write(float4(y+c.y*v.mix.x,y-c.x*v.mix.y-c.y*v.mix.z,y+c.x*v.mix.w,1),gid);
}

// A picture whose red, green and blue are one below the other, without what is around it.
kernel void joinColours(texture2d<float> planes [[texture(0)]], texture2d<float,access::write> dst [[texture(16)]], constant uint2 &place [[buffer(2)]],
                        uint2 gid [[thread_position_in_grid]]) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    const uint2 at=gid+place.x;
    dst.write(float4(planes.read(at).r,planes.read(at+uint2(0,place.y)).r,planes.read(at+uint2(0,place.y*2)).r,1),gid);
}

// Sizing for the screen, one direction at a time: Lanczos to enlarge, held back where it would leave
// halos, and Mitchell to reduce, wide enough to take in every pixel. What a network made twice as large has no finer
// detail than the film, so Mitchell would only soften it. Catmull-Rom comes closer there.
static float weight(float x,bool enlarging,bool crisp) {
    x=abs(x);
    if (enlarging) {
        if (x<1e-4) return 1;
        if (x>=3) return 0;
        x*=M_PI_F;
        return 3*sin(x)*sin(x/3)/(x*x);
    }
    if (crisp) return x<1 ? (1.5*x-2.5)*x*x+1 : x<2 ? ((-.5*x+2.5)*x-4)*x+2 : 0;
    if (x<1) return ((7*x-12)*x*x+16./3)/6;
    return x<2 ? (((-7./3*x+12)*x-20)*x+32./3)/6 : 0;
}
static float4 sized(texture2d<float> src,float at,float size,uint2 gid,bool across,bool crisp=false) {
    const float length=across ? src.get_width() : src.get_height();
    const float ratio=size/length;
    const bool enlarging=ratio>1;
    const float stretch=enlarging ? 1 : 1/ratio, reach=min(enlarging ? 3. : 2*stretch,12.);
    const float centre=(at+.5)/ratio-.5;
    const int from=int(ceil(centre-reach)), to=int(floor(centre+reach));
    float4 sum=0, low=INFINITY, high=-INFINITY;
    float total=0;
    for (int i=from;i<=to;i++) {
        const uint place=uint(clamp(i,0,int(length)-1));
        const float4 value=src.read(across ? uint2(place,gid.y) : uint2(gid.x,place));
        const float w=weight((float(i)-centre)/stretch,enlarging,crisp);
        sum+=value*w; total+=w;
        if (abs(float(i)-centre)<1) { low=min(low,value); high=max(high,value); }
    }
    sum/=total;
    return enlarging ? mix(sum,clamp(sum,low,high),.8) : sum;
}
KERNEL(sizeAcross) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    dst.write(sized(a,gid.x,dst.get_width(),gid,true),gid);
}
KERNEL(sizeDown) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    dst.write(float4(sized(a,gid.y,dst.get_height(),gid,false).rgb,1),gid);
}
KERNEL(sizeAcrossCrisp) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    dst.write(sized(a,gid.x,dst.get_width(),gid,true,true),gid);
}
KERNEL(sizeDownCrisp) {
    if (gid.x>=dst.get_width() || gid.y>=dst.get_height()) return;
    dst.write(float4(sized(a,gid.y,dst.get_height(),gid,false,true).rgb,1),gid);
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
