// The layers of the Anime4K, ArtCNN, CuNNy, FSRCNNX and NNEDI3 networks. Their shapes are here, their weights in metal/networks.bin.
// scripts/metal/networks.py writes the weights and says which kernel each layer needs.
//
// A 3x3 layer is worked out for 2x2 pixels at a time after Winograd: both the picture and the weights are
// transformed so that 16 multiplications do the work of 36. A network sees each value split into its positive
// and negative part, p=max(v,0) and n=max(-v,0). As n=p-v, the weights for p and v are stored: P+N and -N.
#include <metal_stdlib>
using namespace metal;

constexpr sampler nearest(coord::pixel,address::clamp_to_edge,filter::nearest);
constexpr sampler bounded(coord::pixel,address::clamp_to_zero,filter::nearest);
constexpr sampler smooth(coord::normalized,address::clamp_to_edge,filter::linear);

static inline void put(texture2d<half,access::write> out,half4 value,uint2 at) {
    if (at.x<out.get_width() && at.y<out.get_height()) out.write(value,at);
}

// Each transformed row is one row of the picture plus or minus another.
constant int2 rows[4]={int2(-1,1),int2(0,1),int2(1,0),int2(2,0)};
constant half signs[4]={-1,1,-1,-1};
// What it adds to the upper and the lower pixel.
constant half2 shares[4]={half2(1,0),half2(1,1),half2(1,-1),half2(0,1)};

struct Four { half4 a,b,c,d; };
static inline Four across(half4 a,half4 b,half4 c,half4 d) { return {a-c,b+c,c-b,d-b}; }

// What one texture adds to the four pixels of each result. Anime4K repeats the edge of the picture, and
// ArtCNN sees nothing beyond it. With PAIR two textures are added together first.
template<int OUTPUTS,bool SPLIT,bool BOUNDED=false,bool PAIR=false>
static inline void gather(texture2d<half> image,constant half4x4 *weights,float2 corner,thread half4 (&sum)[OUTPUTS][4],texture2d<half> other={}) {
    constexpr int each=SPLIT ? 2 : 1;
    #pragma clang loop unroll(disable)
    for (int f=0;f<4;f++) {
        const float2 one=corner+float2(-1,rows[f].x), two=corner+float2(-1,rows[f].y);
        const half sign=signs[f];
        const half2 share=shares[f];
        constant half4x4 *w=weights+f*4*OUTPUTS*each;
        half4 v[4],p[4];
        #pragma clang loop unroll(full)
        for (int x=0;x<4;x++) {
            half4 a=image.sample(BOUNDED ? bounded : nearest,one+float2(x,0)), b=image.sample(BOUNDED ? bounded : nearest,two+float2(x,0));
            if (PAIR) { a+=other.sample(BOUNDED ? bounded : nearest,one+float2(x,0)); b+=other.sample(BOUNDED ? bounded : nearest,two+float2(x,0)); }
            v[x]=a+sign*b;
            if (SPLIT) p[x]=max(a,0)+sign*max(b,0);
        }
        const Four V=across(v[0],v[1],v[2],v[3]);
        Four P;
        if (SPLIT) P=across(p[0],p[1],p[2],p[3]);
        half4 left[OUTPUTS],right[OUTPUTS];
        #pragma clang loop unroll(full)
        for (int o=0;o<OUTPUTS;o++) { constant half4x4 *m=w+o*each; left[o]=SPLIT ? m[0]*P.a+m[1]*V.a : m[0]*V.a; }
        #pragma clang loop unroll(full)
        for (int o=0;o<OUTPUTS;o++) { constant half4x4 *m=w+(OUTPUTS+o)*each; const half4 e=SPLIT ? m[0]*P.b+m[1]*V.b : m[0]*V.b; left[o]+=e; right[o]=e; }
        #pragma clang loop unroll(full)
        for (int o=0;o<OUTPUTS;o++) { constant half4x4 *m=w+(2*OUTPUTS+o)*each; const half4 e=SPLIT ? m[0]*P.c+m[1]*V.c : m[0]*V.c; left[o]+=e; right[o]-=e; }
        #pragma clang loop unroll(full)
        for (int o=0;o<OUTPUTS;o++) {
            constant half4x4 *m=w+(3*OUTPUTS+o)*each;
            right[o]+=SPLIT ? m[0]*P.d+m[1]*V.d : m[0]*V.d;
            sum[o][0]+=share.x*left[o]; sum[o][1]+=share.x*right[o];
            sum[o][2]+=share.y*left[o]; sum[o][3]+=share.y*right[o];
        }
    }
}

template<int INPUTS,int OUTPUTS,bool SPLIT,bool ADD>
[[kernel]] void layer(array<texture2d<half>,INPUTS+ADD> in [[texture(0)]],array<texture2d<half,access::write>,OUTPUTS> out [[texture(16)]],
                      constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]) {
    const float2 corner=float2(at*2)+.5;
    constexpr int each=16*OUTPUTS*(SPLIT ? 2 : 1);
    constant half4 *bias=(constant half4 *)(weights+INPUTS*each);
    half4 sum[OUTPUTS][4];
    #pragma clang loop unroll(full)
    for (int o=0;o<OUTPUTS;o++) for (int i=0;i<4;i++) sum[o][i]=bias[o];
    // Written out in full, the widest layers need more registers than there are and slow down badly.
    if (OUTPUTS==3) {
        #pragma clang loop unroll(disable)
        for (int t=0;t<INPUTS;t++) gather<OUTPUTS,SPLIT>(in[t],weights+t*each,corner,sum);
    } else {
        #pragma clang loop unroll(full)
        for (int t=0;t<INPUTS;t++) gather<OUTPUTS,SPLIT>(in[t],weights+t*each,corner,sum);
    }
    #pragma clang loop unroll(full)
    for (int i=0;i<4;i++) {
        const uint2 pixel=at*2+uint2(i&1,i>>1);
        #pragma clang loop unroll(full)
        for (int o=0;o<OUTPUTS;o++) put(out[o],ADD ? sum[o][i]+in[INPUTS].sample(nearest,float2(pixel)+.5) : sum[o][i],pixel);
    }
}

template<int OUTPUTS>
static inline void blend(texture2d<half> image,constant half4x4 *weights,float2 corner,thread half4 (&sum)[OUTPUTS][4]) {
    half4 v[4];
    #pragma clang loop unroll(full)
    for (int i=0;i<4;i++) v[i]=image.sample(nearest,corner+float2(i&1,i>>1));
    #pragma clang loop unroll(full)
    for (int o=0;o<OUTPUTS;o++) {
        const half4x4 p=weights[o*2], n=weights[o*2+1];
        #pragma clang loop unroll(full)
        for (int i=0;i<4;i++) sum[o][i]+=p*max(v[i],0)+n*v[i];
    }
}

// The last step: every pixel by itself, from all the layers before. With ENLARGE each result holds the four
// pixels that take its place in a picture of twice the size.
template<int INPUTS,int OUTPUTS,bool ENLARGE>
[[kernel]] void last(array<texture2d<half>,INPUTS+1> in [[texture(0)]],texture2d<half,access::write> out [[texture(16)]],
                     constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]) {
    const float2 corner=float2(at*2)+.5;
    constant half4 *bias=(constant half4 *)(weights+INPUTS*2*OUTPUTS);
    half4 sum[OUTPUTS][4];
    #pragma clang loop unroll(full)
    for (int o=0;o<OUTPUTS;o++) for (int i=0;i<4;i++) sum[o][i]=bias[o];
    if (INPUTS>8) {
        #pragma clang loop unroll(disable)
        for (int t=0;t<INPUTS;t++) blend<OUTPUTS>(in[t],weights+t*OUTPUTS*2,corner,sum);
    } else {
        #pragma clang loop unroll(full)
        for (int t=0;t<INPUTS;t++) blend<OUTPUTS>(in[t],weights+t*OUTPUTS*2,corner,sum);
    }
    #pragma clang loop unroll(full)
    for (int i=0;i<4;i++) {
        const uint2 pixel=at*2+uint2(i&1,i>>1);
        if (!ENLARGE) { put(out,sum[0][i]+in[INPUTS].sample(nearest,float2(pixel)+.5),pixel); continue; }
        #pragma clang loop unroll(full)
        for (int k=0;k<4;k++) {
            const uint2 place=pixel*2+uint2(k&1,k>>1);
            const half4 detail=OUTPUTS==1 ? half4(sum[0][i][k]) : half4(sum[0][i][k],sum[1%OUTPUTS][i][k],sum[2%OUTPUTS][i][k],sum[2%OUTPUTS][i][k]);
            put(out,detail+in[INPUTS].sample(smooth,(float2(place)+.5)/float2(out.get_width(),out.get_height())),place);
        }
    }
}

// The same for networks whose last layer looks at the pixels around it.
template<int INPUTS>
[[kernel]] void join(array<texture2d<half>,INPUTS+1> in [[texture(0)]],texture2d<half,access::write> out [[texture(16)]],
                     uint2 at [[thread_position_in_grid]]) {
    if (at.x>=out.get_width() || at.y>=out.get_height()) return;
    half4 detail=0;
    for (int o=0;o<INPUTS;o++) detail[o]=in[o].read(at/2)[(at.y&1)*2+(at.x&1)];
    for (int o=INPUTS;o<4;o++) detail[o]=detail[INPUTS-1];
    out.write(detail+in[INPUTS].sample(smooth,(float2(at)+.5)/float2(out.get_width(),out.get_height())),at);
}

// ArtCNN, CuNNy and FSRCNNX: what falls below zero is scaled down, or to nothing. CuNNy also stops at one.
template<int OUTPUTS>
static inline half4 bent(half4 v,constant half4 *bias,int o) { return max(v,0)+bias[OUTPUTS+o]*min(v,0); }

template<int INPUTS,int OUTPUTS,bool BOUNDED,bool CAPPED>
[[kernel]] void dense(array<texture2d<half>,INPUTS> in [[texture(0)]],array<texture2d<half,access::write>,OUTPUTS> out [[texture(16)]],
                      constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]) {
    const float2 corner=float2(at*2)+.5;
    constant half4 *bias=(constant half4 *)(weights+INPUTS*16*OUTPUTS);
    half4 sum[OUTPUTS][4];
    #pragma clang loop unroll(full)
    for (int o=0;o<OUTPUTS;o++) for (int i=0;i<4;i++) sum[o][i]=bias[o];
    #pragma clang loop unroll(disable)
    for (int t=0;t<INPUTS;t++) gather<OUTPUTS,false,BOUNDED>(in[t],weights+t*16*OUTPUTS,corner,sum);
    #pragma clang loop unroll(full)
    for (int i=0;i<4;i++) {
        const uint2 pixel=at*2+uint2(i&1,i>>1);
        #pragma clang loop unroll(full)
        for (int o=0;o<OUTPUTS;o++) put(out[o],CAPPED ? saturate(sum[o][i]) : bent<OUTPUTS>(sum[o][i],bias,o),pixel);
    }
}
// The last layer: four values become four pixels. ArtCNN's looks at its first layer and the one before together,
// and CuNNy's comes on top of the enlarged picture.
template<int INPUTS,bool PAIR,bool ABOVE>
[[kernel]] void finish(array<texture2d<half>,INPUTS*(PAIR ? 2 : 1)+ABOVE> in [[texture(0)]],texture2d<half,access::write> out [[texture(16)]],
                       constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]) {
    const float2 corner=float2(at*2)+.5;
    constant half4 *bias=(constant half4 *)(weights+INPUTS*16);
    half4 sum[1][4];
    #pragma clang loop unroll(full)
    for (int i=0;i<4;i++) sum[0][i]=bias[0];
    #pragma clang loop unroll(disable)
    for (int t=0;t<INPUTS;t++) gather<1,false,PAIR,PAIR>(in[t],weights+t*16,corner,sum,in[PAIR ? t+INPUTS : t]);
    #pragma clang loop unroll(full)
    for (int i=0;i<4;i++) for (int k=0;k<4;k++) {
        const uint2 place=(at*2+uint2(i&1,i>>1))*2+uint2(k&1,k>>1);
        const half v=sum[0][i][k];
        put(out,half4(ABOVE ? v+in[INPUTS].sample(smooth,(float2(place)+.5)/float2(out.get_width(),out.get_height())).r : saturate(v),0,0,1),place);
    }
}
// ArtCNN for colour ends with the two values of every pixel.
[[kernel]] void colour_8(array<texture2d<half>,16> in [[texture(0)]],texture2d<half,access::write> out [[texture(16)]],
                         constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]) {
    const float2 corner=float2(at*2)+.5;
    constant half4 *bias=(constant half4 *)(weights+8*16);
    half4 sum[1][4];
    #pragma clang loop unroll(full)
    for (int i=0;i<4;i++) sum[0][i]=bias[0];
    #pragma clang loop unroll(disable)
    for (int t=0;t<8;t++) gather<1,false,false,true>(in[t],weights+t*16,corner,sum,in[t+8]);
    #pragma clang loop unroll(full)
    for (int i=0;i<4;i++) put(out,saturate(sum[0][i]),at*2+uint2(i&1,i>>1));
}
// FSRCNNX begins with the 5x5 pixels around each one.
[[kernel]] void begin_4(texture2d<half> in [[texture(0)]],array<texture2d<half,access::write>,4> out [[texture(16)]],
                        constant half4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]) {
    if (at.x>=out[0].get_width() || at.y>=out[0].get_height()) return;
    half4 sum[4];
    for (int o=0;o<4;o++) sum[o]=weights[100+o];
    for (int k=0;k<25;k++) {
        const half v=in.sample(nearest,float2(at)+float2(k%5,k/5)-1.5).r;
        for (int o=0;o<4;o++) sum[o]+=weights[k*4+o]*v;
    }
    for (int o=0;o<4;o++) out[o].write(sum[o],at);
}
// Each pixel by itself, on top of what the first layer found.
[[kernel]] void mix_4(array<texture2d<half>,8> in [[texture(0)]],array<texture2d<half,access::write>,4> out [[texture(16)]],
                      constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]) {
    if (at.x>=out[0].get_width() || at.y>=out[0].get_height()) return;
    constant half4 *bias=(constant half4 *)(weights+16);
    half4 v[4];
    for (int t=0;t<4;t++) v[t]=in[t].read(at);
    for (int o=0;o<4;o++) {
        half4 sum=bias[o]+in[4+o].read(at);
        for (int t=0;t<4;t++) sum+=weights[t*4+o]*v[t];
        out[o].write(bent<4>(sum,bias,o),at);
    }
}

#define DENSE(name,inputs,outputs,edge,cap) template [[host_name(name)]] [[kernel]] void dense<inputs,outputs,edge,cap>(array<texture2d<half>,inputs> in [[texture(0)]], \
    array<texture2d<half,access::write>,outputs> out [[texture(16)]],constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]);
DENSE("dense_1_4",1,4,true,false)
DENSE("dense_4_4",4,4,true,false)
DENSE("dense_8_4",8,4,true,false)
DENSE("map_4_4",4,4,false,false)
DENSE("edge_1_4",1,4,false,false)
DENSE("edge_8_4",8,4,false,false)
DENSE("near_1_4",1,4,false,true)
DENSE("near_4_4",4,4,false,true)
DENSE("near_8_4",8,4,false,true)
#define FINISH(name,inputs,pair,above) template [[host_name(name)]] [[kernel]] void finish<inputs,pair,above>(array<texture2d<half>,inputs*(pair ? 2 : 1)+above> in [[texture(0)]], \
    texture2d<half,access::write> out [[texture(16)]],constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]);
FINISH("finish_4",4,true,false)
FINISH("finish_8",8,true,false)
FINISH("subpixel_4",4,false,false)
FINISH("above_4",4,false,true)
FINISH("above_8",8,false,true)

#define LAYER(name,...) template [[host_name(name)]] [[kernel]] void layer<__VA_ARGS__>(array<texture2d<half>,FIRST(__VA_ARGS__)+LAST(__VA_ARGS__)> in [[texture(0)]], \
    array<texture2d<half,access::write>,SECOND(__VA_ARGS__)> out [[texture(16)]],constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]);
#define FIRST(a,b,c,d) a
#define SECOND(a,b,c,d) b
#define LAST(a,b,c,d) d
#define FINAL(name,inputs,outputs,enlarge) template [[host_name(name)]] [[kernel]] void last<inputs,outputs,enlarge>(array<texture2d<half>,inputs+1> in [[texture(0)]], \
    texture2d<half,access::write> out [[texture(16)]],constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]);
LAYER("first_1",1,1,false,false)
LAYER("first_2",1,2,false,false)
LAYER("first_3",1,3,false,false)
LAYER("layer_1_1",1,1,true,false)
LAYER("layer_2_2",2,2,true,false)
LAYER("layer_2_3",2,3,true,false)
LAYER("layer_3_3",3,3,true,false)
LAYER("layer_1_1_add",1,1,true,true)
LAYER("layer_2_1_add",2,1,true,true)
FINAL("last_7_1",7,1,false)
FINAL("last_14_1",14,1,false)
FINAL("last_15_1",15,1,false)
FINAL("enlarge_7_1",7,1,true)
FINAL("enlarge_14_3",14,3,true)
FINAL("enlarge_15_3",15,3,true)
#define JOIN(name,inputs) template [[host_name(name)]] [[kernel]] void join<inputs>(array<texture2d<half>,inputs+1> in [[texture(0)]], \
    texture2d<half,access::write> out [[texture(16)]],uint2 at [[thread_position_in_grid]]);
JOIN("join_1",1)
JOIN("join_3",3)

// NNEDI3 guesses the pixel between two rows, or two columns, from the 8x4 around it. Each neuron has a guess and
// says how much it counts here. Its weights add up to nothing, so it can see the pixels without their average.
template<int NEURONS,bool ACROSS>
[[kernel]] void guess(texture2d<half> in [[texture(0)]],texture2d<half,access::write> out [[texture(16)]],
                      constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]) {
    if (at.x>=out.get_width() || at.y>=out.get_height()) return;
    const float2 centre=float2(at)+.5;
    float4 v[8];
    float sum=0, squares=0;
    #pragma clang loop unroll(full)
    for (int i=0;i<8;i++) {
        #pragma clang loop unroll(full)
        for (int k=0;k<4;k++) v[i][k]=in.sample(nearest,centre+(ACROSS ? float2(i/2-1,(i&1)*4+k-3) : float2(i-3,k-1))).r;
        sum+=dot(v[i],1);
    }
    const float mean=sum/32;
    #pragma clang loop unroll(full)
    for (int i=0;i<8;i++) { v[i]-=mean; squares+=dot(v[i],v[i]); }
    const float spread=sqrt(squares/32);
    // Nothing to guess where all is the same.
    if (spread<3.5e-4) { out.write(half4(mean,0,0,1),at); return; }
    half4 s[8];
    #pragma clang loop unroll(full)
    for (int i=0;i<8;i++) s[i]=half4(v[i]/spread);
    constant half4 *bias=(constant half4 *)(weights+NEURONS*4);
    float guessed=0, all=0;
    #pragma clang loop unroll(disable)
    for (int n=0;n<NEURONS/4;n++) {
        constant half4x4 *w=weights+n*16;
        half4 counts=bias[n*2], guesses=bias[n*2+1];
        #pragma clang loop unroll(full)
        for (int i=0;i<8;i++) { counts+=w[i*2]*s[i]; guesses+=w[i*2+1]*s[i]; }
        const float4 c=exp(float4(counts));
        all+=dot(c,1);
        guessed+=dot(c,float4(guesses/(1+abs(guesses))));
    }
    out.write(half4(saturate(mean+5*guessed/all*spread),0,0,1),at);
}
#define GUESS(name,neurons,across) template [[host_name(name)]] [[kernel]] void guess<neurons,across>(texture2d<half> in [[texture(0)]],texture2d<half,access::write> out [[texture(16)]],constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]]);
GUESS("row_64",64,false)
GUESS("column_64",64,true)
GUESS("row_128",128,false)
GUESS("column_128",128,true)

// Every value of the picture is read once, and the weights can be in memory of the group.
template<int INPUTS,int OUTPUTS,int K,bool OWN>
[[kernel]] void once(array<texture2d<half>,INPUTS> in [[texture(0)]],array<texture2d<half,access::write>,OUTPUTS> out [[texture(16)]],
                      constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]],uint index [[thread_index_in_threadgroup]],uint2 size [[threads_per_threadgroup]]) {
    constexpr int each=32*OUTPUTS, all=INPUTS*each;
    threadgroup half4x4 near[OWN ? all : 1];
    if (OWN) {
        for (uint i=index;i<uint(all);i+=size.x*size.y) near[i]=weights[i];
        threadgroup_barrier(mem_flags::mem_threadgroup);
    }
    const uint2 place=at*uint2(2*K,2);
    const float2 corner=float2(place)-.5;
    constant half4 *bias=(constant half4 *)(weights+all);
    half4 sum[OUTPUTS][2][2*K];
    #pragma clang loop unroll(full)
    for (int o=0;o<OUTPUTS;o++) for (int i=0;i<2*K;i++) sum[o][0][i]=sum[o][1][i]=bias[o];
    #pragma clang loop unroll(disable)
    for (int t=0;t<INPUTS;t++) {
        half4 a[4][2*K+2];
        #pragma clang loop unroll(full)
        for (int y=0;y<4;y++) for (int x=0;x<2*K+2;x++) a[y][x]=in[t].sample(nearest,corner+float2(x,y));
        #pragma clang loop unroll(disable)
        for (int f=0;f<4;f++) {
            const int one=f==0 ? 0 : f==1 ? 1 : f==2 ? 2 : 3, two=f==0 ? 2 : f==1 ? 2 : 1;
            const half sign=f==1 ? 1 : -1;
            half4 v[2*K+2],p[2*K+2],part[OUTPUTS][2*K];
            #pragma clang loop unroll(full)
            for (int x=0;x<2*K+2;x++) { v[x]=a[one][x]+sign*a[two][x]; p[x]=max(a[one][x],0)+sign*max(a[two][x],0); }
            #pragma clang loop unroll(full)
            for (int o=0;o<OUTPUTS;o++) for (int i=0;i<2*K;i++) part[o][i]=0;
            #pragma clang loop unroll(full)
            for (int c=0;c<4;c++) for (int o=0;o<OUTPUTS;o++) {
                const int number=t*each+f*8*OUTPUTS+(c*OUTPUTS+o)*2;
                const half4x4 m=OWN ? near[number] : weights[number], n=OWN ? near[number+1] : weights[number+1];
                #pragma clang loop unroll(full)
                for (int k=0;k<K;k++) {
                    const int s=2*k;
                    const half4 V=c==0 ? v[s]-v[s+2] : c==1 ? v[s+1]+v[s+2] : c==2 ? v[s+2]-v[s+1] : v[s+3]-v[s+1];
                    const half4 P=c==0 ? p[s]-p[s+2] : c==1 ? p[s+1]+p[s+2] : c==2 ? p[s+2]-p[s+1] : p[s+3]-p[s+1];
                    const half4 e=m*P+n*V;
                    if (c<3) part[o][s]+=e;
                    if (c==1 || c==3) part[o][s+1]+=e;
                    if (c==2) part[o][s+1]-=e;
                }
            }
            #pragma clang loop unroll(full)
            for (int o=0;o<OUTPUTS;o++) for (int i=0;i<2*K;i++) {
                if (f<3) sum[o][0][i]+=part[o][i];
                if (f==1 || f==3) sum[o][1][i]+=part[o][i];
                if (f==2) sum[o][1][i]-=part[o][i];
            }
        }
    }
    #pragma clang loop unroll(full)
    for (int y=0;y<2;y++) for (int i=0;i<2*K;i++) for (int o=0;o<OUTPUTS;o++) put(out[o],sum[o][y][i],place+uint2(i,y));
}
#define ONCE(name,inputs,outputs,k,own) template [[host_name(name)]] [[kernel]] void once<inputs,outputs,k,own>(array<texture2d<half>,inputs> in [[texture(0)]], \
    array<texture2d<half,access::write>,outputs> out [[texture(16)]],constant half4x4 *weights [[buffer(1)]],uint2 at [[thread_position_in_grid]],uint index [[thread_index_in_threadgroup]],uint2 size [[threads_per_threadgroup]]);
ONCE("once_3_3_1_0",3,3,1,false)
ONCE("once_3_3_1_1",3,3,1,true)
ONCE("once_3_3_2_0",3,3,2,false)
ONCE("once_3_3_2_1",3,3,2,true)
ONCE("once_2_2_1_0",2,2,1,false)
ONCE("once_2_2_1_1",2,2,1,true)
ONCE("once_2_2_2_0",2,2,2,false)
ONCE("once_2_2_2_1",2,2,2,true)
