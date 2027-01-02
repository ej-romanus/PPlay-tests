// From the film's planes to the screen. Each pass covers what of the film can be seen, and nothing else is worked on.
cbuffer Place : register(b1) {
    float4 lie; float2 shift, seen;         // from a dot of the screen to one of the sized film
    float4 tint_way;                        // from there to a dot of colour: times the first two plus the others
    float4 tint_within, tint_one;           // the colours that belong to the picture, from the middle of the first to that of the last. One dot of the texture
    int2 from, tint_from;                   // the first dot of light and of colour
    float2 held, tint_held;                 // how much of what goes beyond the dots around is taken back: at all, and below
    uint taps, tint_taps, how, picture;
    float fade, step_, grain, detail;       // how bright, how fine the screen's numbers are, and what is added
    float2 own_code, scale;                 // what the numbers of a sized plane are: times the first plus the second. For a screen whose numbers are light: what 10,000 nits are
};
#define SIZED 1         // light was sized across already, and is sized down here
#define TINT_SIZED 2
#define TINT_SAME 4     // colour has as many dots as the screen
#define LIT 8           // what was sized is light
#define TO_LIGHT 16     // the screen's numbers are light and not PQ
#define LIT_HDR 32
#define LIT_HLG 64
#define LED 128         // colour goes along with the crisp light of a network
#define SIG 256         // sigmoidized light for SDR enlargements (>= 1.25x): sharper edges and text without halos
bool does(uint what) { return (how & what) != 0; }

Texture2DArray<float> film_light : register(t0);
Texture2DArray<float2> film_tint : register(t1);
Texture3D<float4> table : register(t2);
Texture3D<float4> tints : register(t3);
Buffer<float> numbers : register(t4);       // for each dot: where the ones begin that go into it, between which it stays, and how much each counts
Buffer<float> tint_numbers : register(t5);
Texture2D<float4> made : register(t6);
Texture2D<float> scene : register(t7);      // how much of it is bright
Texture1D<float> lights : register(t10);    // the light that each number stands for
Texture2D<float> stored_light : register(t11);      // light as few and as soft as colour is stored
Texture2D<float4> changes : register(t12);          // how much blue and red go with it, for every two by two dots of colour

// Between the passes a dot has sixteen bits, from half a white below black to half a one above white.
static const float Room = .5, Below = .25;

float4 corner(uint i : SV_VertexID) : SV_Position { return float4((i == 1 ? 3 : -1), (i == 2 ? -3 : 1), 0, 1); }

// Catmull-Rom.
float4 curve(float t) { return float4(((-.5 * t + 1) * t - .5) * t, (1.5 * t - 2.5) * t * t + 1, ((-1.5 * t + 2) * t + .5) * t, (.5 * t - .5) * t * t); }
// The same curve in two directions. The sampler mixes two dots at once, so nine looks do for sixteen dots.
#define CURVED(name, Type, look) \
Type name(float2 at) { \
    const float2 base = floor(at); \
    const float4 across = curve(at.x - base.x), down = curve(at.y - base.y); \
    const float3 x = float3(-.5, across.z / (across.y + across.z) + .5, 2.5) + base.x, y = float3(-.5, down.z / (down.y + down.z) + .5, 2.5) + base.y; \
    const float3 a = float3(across.x, across.y + across.z, across.w), d = float3(down.x, down.y + down.z, down.w); \
    Type sum = 0; \
    [unroll] for (int j = 0; j < 3; j++) [unroll] for (int i = 0; i < 3; i++) { const float2 place = clamp(float2(x[i], y[j]), tint_within.xy, tint_within.zw) * tint_one.xy; sum += look * (a[i] * d[j]); } \
    return sum; \
}
CURVED(curved, float2, film_tint.SampleLevel(smooth_edge, float3(place, 0), 0))
CURVED(curved_light, float, stored_light.SampleLevel(smooth_edge, place, 0))
// A film's colour is as soft as it is stored, and beside lines that a network made crisp it would lie like a veil. So it gets what the crisp light loses when it is stored as few and as
// soft as colour is, and enlarged as colour is. At most 100 steps of ten bits, and not past grey: light on a thin black line in something green falls so far that the line would turn purple.
float2 led(float y, float2 own, float2 at) {
    const float2 by = changes.SampleLevel(smooth_edge, (at * .5 + .25) * tint_one.zw, 0).rg, more = clamp(by * ((y - curved_light(at)) * 876), -100, 100) / 896;
    // Little by little within four steps of 255 from grey, or grain in colour would turn that on and off.
    return own * (own + more) < 0 ? lerp(more, -own, saturate(abs(own) * 64)) : more;
}

// The film's own number as what is added up: itself, sigmoidized light for SDR enlargements (>= 1.25x), or linear light (SDR gamma 2.2 / HDR PQ/HLG).
static const float SigBend = 6.5, SigMid = .75, SigLow = .0075772347, SigSpan = .82790631;
float as_light(float v) {
    if (!does(LIT | SIG)) return v;
    v = v * code.x + code.y;
    if (does(SIG)) {
        const float l = saturate(v);
        return (v < 0 || v > 1) ? v : SigMid - log(1 / (l * l * SigSpan + SigLow) - 1) / SigBend;
    }
    if (does(LIT_HDR)) return lights.SampleLevel(smooth_edge, v * (1023. / 1024) + .5 / 1024, 0);
    const float a = abs(v);
    return a > 0 ? sign(v) * pow(max(a, 1e-7), 2.2) : 0;
}
float from_light(float v) {
    if (does(SIG)) {
        const float s = saturate(v);
        return (v < 0 || v > 1) ? v : sqrt(max((1 / (1 + exp(SigBend * (SigMid - s))) - SigLow) / SigSpan, 0));
    }
    if (!does(LIT_HDR)) { const float a = abs(v); return a > 0 ? sign(v) * pow(max(a, 1e-7), 1 / 2.2) : 0; }
    if (does(LIT_HLG)) { v = pow(max(v, 0), 1 / 1.2); return v <= 1 / 12. ? sqrt(3 * v) : .17883277 * log(12 * v - .28466892) + .55991073; }
    return stored(v.xxx).x;
}
#define SIZING(name, Type, count, line, keep, read) \
Type name(int at, int other) { \
    const int row = at * (count + 3), first = (int)line[row]; \
    const float2 inner = float2(line[row + 1], line[row + 2]); \
    Type sum = 0, least = 1e6, most = -1e6; \
    [loop] for (int i = 0; i < count; i++) { \
        const Type v = read; \
        sum += v * line[row + 3 + i]; \
        if (i >= inner.x && i <= inner.y) { least = min(least, v); most = max(most, v); } \
    } \
    return keep.x == 0 ? sum : lerp(sum, clamp(sum, least, most), sum < least ? keep.y : keep.x); \
}
SIZING(light_across, float, (int)taps, numbers, held, as_light(film_light.Load(int4(from.x + first + i, from.y + other, 0, 0))))
SIZING(light_down, float, (int)taps, numbers, held, film_light.Load(int4(other, first + i, 0, 0)))
SIZING(tint_across, float2, (int)tint_taps, tint_numbers, tint_held, film_tint.Load(int4(tint_from.x + first + i, tint_from.y + other, 0, 0)))
SIZING(tint_down, float2, (int)tint_taps, tint_numbers, tint_held, film_tint.Load(int4(other, first + i, 0, 0)))

float across_light(float4 pos : SV_Position) : SV_Target { const float v = light_across((int)pos.x, (int)pos.y); return does(LIT | SIG) ? v : v * Room + Below; }
float2 across_tint(float4 pos : SV_Position) : SV_Target { return tint_across((int)pos.x, (int)pos.y) * Room + Below; }

// Light and colour for a dot of the sized film, as the film has them.
float3 gathered(int2 at) {
    float y; float2 c;
    [branch] if (does(SIZED)) {
        y = light_down(at.y, at.x);
        y = does(LIT | SIG) ? from_light(y) : (y * own_code.x + own_code.y) * code.x + code.y;
    } else y = film_light.Load(int4(from + at, 0, 0)) * code.x + code.y;
    [branch] if (does(TINT_SIZED)) c = (tint_down(at.y, at.x) - Below) / Room;
    else if (does(TINT_SAME)) c = film_tint.Load(int4(tint_from + at, 0, 0));
    else c = curved(at * tint_way.xy + tint_way.zw);
    c = c * code.z + code.w;
    [branch] if (does(LED)) c += led(y, c, at * tint_way.xy + tint_way.zw);
    return float3(y, c);
}
float3 unbent(float3 ycc) { [branch] if (has(CURVES)) ycc = bent(ycc); return ycc; }

// Grain like a film's, hardly larger than a dot, a little coloured and another in every picture. Compression takes the film's own off. Black and white have none.
float3 chance(int2 at) {
    uint v = (uint)at.x * 0x9e3779b1u ^ (uint)at.y * 0x85ebca77u ^ picture * 0xc2b2ae3du;
    v = (v ^ (v >> 15)) * 0x2c1b3c6du; v = (v ^ (v >> 12)) * 0x297a2d39u; v ^= v >> 15;
    return float3(uint3(v, v >> 10, v >> 20) & uint3(1023, 1023, 4095)) / float3(1023, 1023, 4095) - .5;
}
float3 grained(float3 ycc, int2 at) {
    float3 sum = 0;
    [unroll] for (int j = -1; j <= 1; j++) [unroll] for (int i = -1; i <= 1; i++) sum += chance(at + int2(i, j)) * ((i ? .25 : 1) * (j ? .25 : 1));
    // The first number makes the sum of nine as large as one that is 1 from the middle. Red and blue go their own way by half as much.
    const float y = saturate(ycc.x), much = 3.08 * grain * (.6 + 1.6 * y * (1 - y)) * smoothstep(0, .04, y) * (1 - smoothstep(.92, 1, y));
    const float red = .5 * sum.y, blue = .5 * sum.z, own = .2126 * red + .0722 * blue;
    return ycc + float3(sum.x + own, (blue - own) / 1.8556, (red - own) / 1.5748) * much;
}
// The last of all: the step to the screen's numbers is hidden by a fine pattern.
float4 ready(float3 c, float2 pos) {
    [branch] if (does(TO_LIGHT)) {
        // To the colours of BT.709. `scale` says how many times 1 there is in 10,000 nits.
        const float3 v = nits(c) * (scale.x * fade * fade);
        c = float3(dot(v, float3(1.6604910, -.5876411, -.0728499)), dot(v, float3(-.1245505, 1.1328999, -.0083494)), dot(v, float3(-.0181508, -.1005789, 1.1187297)));
    } else c = c * fade + (frac(52.9829189 * frac(dot(floor(pos), float2(.06711056, .00583715)))) - .5) * step_;
    return float4(c, 1);
}

// A picture of Dolby Vision as any other in HDR: red, green and blue of BT.2020, in PQ.
float4 undone(float4 pos : SV_Position) : SV_Target {
    // One after the other: with both in one line, Microsoft's compiler takes the same rows for both.
    const float3 eye = joined(unbent(gathered((int2)pos.xy)));
    return float4(stored(all_of(light, nits(eye))), 1);
}

// Of a table with all colours.
float3 looked_up(float3 ycc) {
    float3 size; table.GetDimensions(size.x, size.y, size.z);
    const float2 c = has(BENT) ? ycc.yz - .5 : ycc.yz;
    const float3 at = saturate(float3(sign(c) * sqrt(abs(c) * .5) + .5, ycc.x));
    return table.SampleLevel(smooth_edge, at * ((size - 1) / size) + .5 / size, 0).rgb;
}
int2 place_of(float4 pos) { const float2 q = floor(pos.xy) - seen; return (int2)round(float2(dot(lie.xy, q), dot(lie.zw, q)) + shift); }

#if WAY == 1
#define SHOWN(ycc) looked_up(ycc)
#elif WAY == 2
#define SHOWN(ycc) shown(ycc, ycc, 0, tints)
#else
#define SHOWN(ycc) straight(ycc)
#endif

// Everything at once.
float4 whole(float4 pos : SV_Position) : SV_Target {
    float3 ycc = unbent(gathered(place_of(pos)));
    [branch] if (grain > 0) ycc = grained(ycc, (int2)pos.xy);
    return ready(SHOWN(ycc), pos.xy);
}
// Only as far as light and colour in the film's own numbers, for what has to see more than one dot.
float4 packed(float4 pos : SV_Position) : SV_Target { const float3 ycc = gathered((int2)pos.xy); return float4((has(BENT) ? ycc : ycc + float3(0, .5, .5)) * Room + Below, 1); }
float3 unpacked(int2 at) {
    uint2 size; made.GetDimensions(size.x, size.y);
    const float3 v = (made.Load(int3(clamp(at, 0, (int2)size - 1), 0)).xyz - Below) / Room;
    return has(BENT) ? v : v - float3(0, .5, .5);
}
// And from there on. What is around a dot counts for the finest detail, and for how bright it gets.
float4 finished(float4 pos : SV_Position) : SV_Target {
    const int2 at = place_of(pos);
    float3 ycc = unpacked(at);
    float3 near = ycc;
    [branch] if (detail != 0) {
        const float a = unpacked(at + int2(-1, 0)).x, b = unpacked(at + int2(1, 0)).x, d = unpacked(at + int2(0, -1)).x, e = unpacked(at + int2(0, 1)).x;
        const float least = min(ycc.x, min(min(a, b), min(d, e))), most = max(ycc.x, max(max(a, b), max(d, e)));
        const float y = max(ycc.x, 0), contrast = (most - least) / (.04 + y);
        const float gain = detail < 0 ? detail * (1 - smoothstep(.04, .36, contrast)) : detail / (1 + contrast);
        ycc.x = clamp(ycc.x * (1 + clamp(gain * (ycc.x - (a + b + d + e) * .25) / (.01 + y), -.16, .16)), least, most);
    }
    // Dolby Vision's curves come after everything that goes by the film's own numbers.
    ycc = unbent(ycc);
    [branch] if (grain > 0) ycc = grained(ycc, (int2)pos.xy);
#if WAY == 2
    [branch] if (has(NEAR)) {
        near = 0;
        [unroll] for (int j = -1; j <= 1; j++) [unroll] for (int i = -1; i <= 1; i++) if (i || j) near += (unpacked(at + int2(i, j)) + unpacked(at + int2(i * 2, j * 2))) / 16;
    }
    return ready(shown(ycc, near, scene.Load(int3(0, 0, 0)), tints), pos.xy);
#else
    return ready(SHOWN(ycc), pos.xy);
#endif
}
