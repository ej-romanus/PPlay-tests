// What a drawn film gets besides a network that makes its lines crisp. Everything here is light from 0 to 1 and colour around a half, in textures as large as the picture.
cbuffer Drawn : register(b1) {
    int2 size, tint_size;       // of the film
    float2 place;               // where the first dot of colour lies, in dots of colour: 0 on the first dot of light, a quarter between two of them
    float noise, step_;         // how strong the film's grain is, and how far apart it is looked at
    float4 bell[2], wide[2];    // what makes ours as soft as the film, and as soft as the film may be in places
    float gain, least, narrow, most, soft, deep;
    float2 red;                 // how far red and blue lie from green, in dots of the film, to the right and down
    float2 blue;
    float2 more_red, more_blue; // how colour goes into red and green, and into green and blue
    float4 over, down;          // how much of light goes to a dot of colour: one dot before it, its own, and one after it
    float alike, much; int2 from;
};
SamplerState smooth_edge : register(s0);
Texture2D<float4> a : register(t0);
Texture2D<float4> b : register(t1);
Texture2D<float4> c : register(t2);
Texture2D<float4> d : register(t3);
RWTexture2D<float4> to : register(u0);
RWBuffer<uint> told : register(u0);
int2 sized() { int2 all; to.GetDimensions(all.x, all.y); return all; }
int2 sized_a() { int2 all; a.GetDimensions(all.x, all.y); return all; }
float wave(float4 of[2], int i) { return of[i >> 2][i & 3]; }

// Finishes a picture that a network for drawings made twice as large. First its lines: along them they are made even, and across them an edge gets as narrow as an evenly drawn one.
// One that is soft on purpose stays so, and grain isn't touched. Then it is kept true to the film. Made small again and as blurred as the film is, it is compared with the film, and
// what is missing is given back: a soft shade beside a line stays a shade, whatever the network took it for. Nothing gets brighter or darker than what lies close by already, so the
// bright rims of a film that was sharpened don't come back with it. The network learned with that step behind it.

// Which way the picture goes at each dot of the film, looked at over 5x5 of them: how much it changes across, both at once, and up and down.
[numthreads(8, 8, 1)]
void line_ways(uint3 id : SV_DispatchThreadID) {
    const int2 all = sized();
    if (any((int2)id.xy >= all)) return;
    float m[5][5];
    int i, j;
    [unroll] for (j = 0; j < 5; j++) [unroll] for (i = 0; i < 5; i++) m[j][i] = a.SampleLevel(smooth_edge, clamp((float2)id.xy + float2(i - 2, j - 2) + .5, .5, (float2)all - .5) / all, 0).r;
    const float near[2] = { .58098, .20951 };       // .7 dots wide
    float3 sum = 0;
    [unroll] for (j = 1; j < 4; j++) [unroll] for (i = 1; i < 4; i++) {
        const float x = m[j - 1][i + 1] + 2 * m[j][i + 1] + m[j + 1][i + 1] - m[j - 1][i - 1] - 2 * m[j][i - 1] - m[j + 1][i - 1];
        const float y = m[j + 1][i - 1] + 2 * m[j + 1][i] + m[j + 1][i + 1] - m[j - 1][i - 1] - 2 * m[j - 1][i] - m[j - 1][i + 1];
        sum += near[abs(i - 2)] * near[abs(j - 2)] * float3(x * x, x * y, y * y);
    }
    to[id.xy] = float4(sum, 0);
}
// The direction across a line there, and how sure that is a line or an edge (0 to 1) and not the film's grain.
float3 across(float3 way) {
    const float apart = way.x - way.z, strong = sqrt(apart * apart + 4 * way.y * way.y), rest = 8 * (.004 + 2 * noise);
    const float turn = strong > 0 ? apart / strong : 1, x = sqrt(max(0, .5 + .5 * turn)), y = sqrt(max(0, .5 - .5 * turn));
    return float3(x, way.y < 0 ? -y : y, strong > 0 ? saturate(1.5 * strong / (way.x + way.z + rest * rest) - .25) : 0);
}
// Along a line it is made even: what is left of steps and wobbles goes.
[numthreads(8, 8, 1)]
void line_even(uint3 id : SV_DispatchThreadID) {
    const float2 all = sized();
    if (any((float2)id.xy >= all)) return;
    const float2 at = (id.xy + .5) / all;
    const float3 line_ = across(b.SampleLevel(smooth_edge, at, 0).rgb);
    float own = a.Load(int3(id.xy, 0)).r;
    [branch] if (line_.z > 0) {
        const float2 on = float2(-line_.y, line_.x) / all;
        const float near = a.SampleLevel(smooth_edge, at + on, 0).r + a.SampleLevel(smooth_edge, at - on, 0).r, next = a.SampleLevel(smooth_edge, at + 2 * on, 0).r + a.SampleLevel(smooth_edge, at - 2 * on, 0).r;
        own += line_.z * (.2 * near + .1 * next - .6 * own);
    }
    to[id.xy] = own;
}
// Across it the way from the one side to the other is made as short as an evenly drawn edge has it, around the same middle. An edge that is soft on purpose is much wider and stays as
// it is, and so does what is no stronger than the grain.
[numthreads(8, 8, 1)]
void line_narrow(uint3 id : SV_DispatchThreadID) {
    const float2 all = sized();
    if (any((float2)id.xy >= all)) return;
    const float2 at = (id.xy + .5) / all;
    const float3 line_ = across(b.SampleLevel(smooth_edge, at, 0).rgb);
    float own = a.Load(int3(id.xy, 0)).r;
    [branch] if (line_.z > 0) {
        float v[9];
        int i;
        // Uphill is where the next half dot is brighter.
        float up = a.SampleLevel(smooth_edge, at + .5 * line_.xy / all, 0).r >= a.SampleLevel(smooth_edge, at - .5 * line_.xy / all, 0).r ? 1 : -1;
        [unroll] for (i = 0; i < 9; i++) v[i] = i == 4 ? own : a.SampleLevel(smooth_edge, at + (.5 * i - 2) * up * line_.xy / all, 0).r;
        float low = own, high = own, steep = 0;
        [unroll] for (i = 1; i <= 4; i++) { high = max(high, v[4 + i]); low = min(low, v[4 - i]); }
        [unroll] for (i = 2; i <= 6; i++) steep = max(steep, v[i + 1] - v[i - 1]);
        const float far = high - low, wide_ = far / max(steep, 1e-4), sure = line_.z * saturate(far / (3 * (.002 + noise)) - 1) * saturate(soft - wide_);
        if (sure > 0) own += sure * (low + far * saturate(.5 + clamp(wide_ / narrow, 1, most) * ((own - low) / far - .5)) - own);
    }
    to[id.xy] = own;
}
// Four dots of ours are one of the film's: between them lies their mean. As soft as the film to the left and right, the brightest and darkest close by, and as soft as the film may be
// in places.
[numthreads(8, 8, 1)]
void kept_across(uint3 id : SV_DispatchThreadID) {
    const float2 all = sized();
    if (any((float2)id.xy >= all)) return;
    const float2 at = (id.xy + .5) / all;
    const float first = .5 / all.x, last = 1 - first;       // beyond its edge the picture goes on as it ends
    const float own = a.SampleLevel(smooth_edge, at, 0).r;
    float sum = bell[0].x * own, softer = wide[0].x * own, low = own, high = own;
    [unroll] for (int i = 1; i <= 6; i++) {
        const float l = a.SampleLevel(smooth_edge, float2(max(first, at.x - i / all.x), at.y), 0).r, r = a.SampleLevel(smooth_edge, float2(min(last, at.x + i / all.x), at.y), 0).r;
        sum += wave(bell, i) * (l + r); softer += wave(wide, i) * (l + r);
        if (i <= 2) { low = min(low, min(l, r)); high = max(high, max(l, r)); }
    }
    to[id.xy] = float4(sum, low, high, softer);
}
// The same up and down, and then what the film has more than that. Where it is darker, only what it would be as well if it were softer there: lines are dark, and the rest is their
// haze. A line that came out too dark gets paler as before.
[numthreads(8, 8, 1)]
void kept_down(uint3 id : SV_DispatchThreadID) {
    const int2 all = sized();
    if (any((int2)id.xy >= all)) return;
    float4 own = a.Load(int3(id.xy, 0));
    float sum = bell[0].x * own.r, softer = wide[0].x * own.a;
    [unroll] for (int i = 1; i <= 6; i++) {
        const float4 u = a.Load(int3(id.x, max(0, (int)id.y - i), 0)), l = a.Load(int3(id.x, min(all.y - 1, (int)id.y + i), 0));
        sum += wave(bell, i) * (u.r + l.r); softer += wave(wide, i) * (u.a + l.a);
        if (i <= 2) own.gb = float2(min(own.g, min(u.g, l.g)), max(own.b, max(u.b, l.b)));
    }
    const float shown = b.Load(int3(id.xy, 0)).r;
    to[id.xy] = float4(max(0, shown - sum) + min(0, max(shown - sum, shown - softer)), own.gb, 0);
}
// A little softer, and without what is only noise. And how bright it would be without lines: among the brightest close by the darkest, which is what lies beside a line on both sides,
// while the step from a dark place to a bright one stays where it is.
[numthreads(8, 8, 1)]
void kept_missing(uint3 id : SV_DispatchThreadID) {
    const int2 all = sized();
    if (any((int2)id.xy >= all)) return;
    const float near[3] = { .53242, .21889, .01522 };       // .75 dots wide
    float sum = 0, bare = 1e9;
    [unroll] for (int j = -2; j <= 2; j++) [unroll] for (int i = -2; i <= 2; i++) {
        const float4 one = a.Load(int3(clamp((int2)id.xy + int2(i, j), 0, all - 1), 0));
        sum += near[abs(i)] * near[abs(j)] * one.r;
        bare = min(bare, one.b);
    }
    sum /= (near[0] + 2 * near[1] + 2 * near[2]) * (near[0] + 2 * near[1] + 2 * near[2]);
    to[id.xy] = float4(gain * sign(sum) * max(0, abs(sum) - least), a.Load(int3(id.xy, 0)).gb, bare);
}
[numthreads(8, 8, 1)]
void kept_back(uint3 id : SV_DispatchThreadID) {
    const float2 all = sized();
    if (any((float2)id.xy >= all)) return;
    const float own = b.Load(int3(id.xy, 0)).r;
    const float4 more = a.SampleLevel(smooth_edge, (id.xy + .5) / all, 0);
    const float kept = clamp(own + more.r, min(own, more.g - .002), max(own, more.b + .002));
    // Lines as deep as the viewer wants them.
    to[id.xy] = kept - deep * max(0, more.a - kept - .01);
}

// Takes away the haze beside the lines. A film stores its colour at half its size, often a little off its place and sharpened until it rings. Beside lines as blurred as the film's that
// hardly shows. Beside lines that a network made crisp it lies open, as a green stripe on one side and a pink one on the other.
//
// So close to a strong edge a dot of colour comes from those a little further away where light, crisp as it is now, is the same: skin from the skin beyond the stripe, and nothing from
// across the line. The further their colour is from what the film has here, the less they count. So a small place with a colour of its own keeps it, and so does a line that is no
// brighter than what it is drawn on. Where there is no edge, the film's colour stays exactly as it is. Only what doesn't go along with light is looked at that way. What does is a line's
// own colour: thin red lines on skin would get pale without it.
//
// Chosen with drawings whose colour is known (1 January 2027): beside lines it is a sixth closer to that, and a fifth where the film rings.
float light_at(float2 at) { return c.SampleLevel(smooth_edge, at / (2. * size), 0).r; }
// For every dot of colour: its blue and red, the light that went into it, and how far it can be trusted, which is little beside a strong edge.
[numthreads(8, 8, 1)]
void haze(uint3 id : SV_DispatchThreadID) {
    if (any((int2)id.xy >= tint_size)) return;
    // Every look is the mean of two by two dots of light: six across and seven down, two apart.
    const float2 middle = 4 * (id.xy + place) + 1;
    float mean = 0, square = 0, whole = 0, kept = 0;
    int i, j;
    [unroll] for (j = -3; j <= 3; j++) [unroll] for (i = -3; i < 3; i++) {
        const float2 off = float2(2 * i + 1, 2 * j);
        const float v = light_at(middle + off), share = exp(-dot(off, off) / 24.5);         // 3.5 dots wide
        mean += share * v; square += share * v * v; whole += share;
    }
    mean /= whole;
    // Light as the film stores colour: three of its dots across and two down.
    [unroll] for (i = -1; i <= 1; i++) kept += (i ? .125 : .25) * (light_at(middle + float2(2 * i, -1)) + light_at(middle + float2(2 * i, 1)));
    const float edge = max(0, sqrt(max(0, square / whole - mean * mean)) - .9 * noise) / .045;
    to[id.xy] = float4(a.Load(int3(id.xy, 0)).rg - .5, kept, exp(-edge * edge));
}
[numthreads(8, 8, 1)]
void cleaned(uint3 id : SV_DispatchThreadID) {
    if (any((int2)id.xy >= tint_size)) return;
    const int2 here = id.xy, last = tint_size - 1;
    const float4 own = a.Load(int3(here, 0));
    int i, j, k;
    // The stripes reach further than the edge does.
    const float near[3] = { .375, .25, .0625 };
    float doubt = 0;
    [unroll] for (j = -2; j <= 2; j++) [unroll] for (i = -2; i <= 2; i++) doubt += near[abs(i)] * near[abs(j)] * (1 - a.Load(int3(clamp(here + int2(i, j), 0, last), 0)).w);
    const float by = much * max(1 - own.w, saturate(2.5 * doubt));
    const float2 film = b.Load(int3(here, 0)).rg;
    float2 clean = 0;
    [branch] if (by >= .004) {
        // A dot of colour was made from three by two of light's. Each of these looks for its own, as both sides of an edge can lie in one dot of colour.
        const float2 middle = 4 * (id.xy + place) + 1;
        float3 above, below;
        [unroll] for (i = 0; i < 3; i++) { above[i] = light_at(middle + float2(2 * i - 2, -1)); below[i] = light_at(middle + float2(2 * i - 2, 1)); }
        // What goes along with light is left out of what others differ by: a red line on skin has the colour it should have, and is no haze.
        float2 blocks; d.GetDimensions(blocks.x, blocks.y);
        const float2 along = d.SampleLevel(smooth_edge, (id.xy * .5 + .25) / blocks, 0).rg * (876 / 896.);
        float3 blue_a = 0, red_a = 0, all_a = .5, blue_b = 0, red_b = 0, all_b = .5;
        float far = 0, more = 0;
        float2 next[16];
        [unroll] for (j = -3; j <= 3; j++) [unroll] for (i = -3; i <= 3; i++) {
            const float4 other = a.Load(int3(clamp(here + 2 * int2(i, j), 0, last), 0));
            const float2 off = other.xy - own.xy - along * (other.z - own.z);
            far = max(far, dot(off, off));
            if (max(abs(i), abs(j)) == 1) next[i < 0 ? j + 1 : i > 0 ? j + 4 : j < 0 ? 6 : 7] = off;
            const float counts = max(other.w, .02) * exp(-(64 / (2 * 14. * 14)) * float(i * i + j * j) - (.5 / (.05 * .05)) * dot(off, off));
            const float3 u = above - other.z, l = below - other.z, wa = counts * exp(-alike * u * u), wb = counts * exp(-alike * l * l);
            all_a += wa; blue_a += wa * off.x; red_a += wa * off.y; all_b += wb; blue_b += wb * off.x; red_b += wb * off.y;
        }
        const float3 share = float3(.125, .25, .125);
        clean = float2(dot(share, blue_a / all_a) + dot(share, blue_b / all_b), dot(share, red_a / all_a) + dot(share, red_b / all_b));
        // Haze lies between two colours. A dot whose colour is further from what it would get than any close by is a thin thing of a colour of its own, a golden cord on a blue coat, and
        // keeps it, if the two differ by more than a film's ringing. That is some 4 to 8 of 255, also where all around is grey and it is the only colour.
        const float long_ = sqrt(dot(clean, clean));
        if (long_ > 0) {
            [unroll] for (k = 0; k < 8; k++) {
                const int2 beside = k < 3 ? int2(-1, k - 1) : k < 6 ? int2(1, k - 4) : int2(0, k < 7 ? -1 : 1);
                const float4 other = a.Load(int3(clamp(here + beside, 0, last), 0));
                next[8 + k] = other.xy - own.xy - along * (other.z - own.z);
            }
            [unroll] for (k = 0; k < 16; k++) more = max(more, -dot(next[k], clean) / long_);
            const float thin = saturate(5 * long_ / max(sqrt(far), 1e-5) - 1) * saturate((long_ - .025) * 100);
            clean *= 1 - thin * (1 - saturate(2 * more / long_));
        }
    }
    to[id.xy] = float4(film + by * clean, 0, 0);
}
// The crisp light as few and as soft as colour is stored. What it loses by that is what colour lost as well (`led` in film.hlsl).
[numthreads(8, 8, 1)]
void as_stored(uint3 id : SV_DispatchThreadID) {
    if (any((int2)id.xy >= tint_size)) return;
    float sum = 0;
    // From the middles of the film's dots, and so from four of light that is twice as large.
    [unroll] for (int j = 0; j < 3; j++) [unroll] for (int i = 0; i < 3; i++) sum += over[i] * down[j] * a.SampleLevel(smooth_edge, clamp((float2)(id.xy * 2) + float2(i, j) - .5, .5, (float2)size - .5) / size, 0).r;
    to[id.xy] = sum;
}

// Puts red and blue back where green is, before the film is made larger.
float4 curve(float t) { return float4(((-.5 * t + 1) * t - .5) * t, (1.5 * t - 2.5) * t * t + 1, ((-1.5 * t + 2) * t + .5) * t, (.5 * t - .5) * t * t); }
float between(float2 at) {
    const float2 base = floor(at);
    const float4 x = curve(at.x - base.x), y = curve(at.y - base.y);
    float sum = 0;
    [unroll] for (int j = 0; j < 4; j++) [unroll] for (int i = 0; i < 4; i++) sum += a.Load(int3(clamp((int2)base + int2(i - 1, j - 1), 0, size - 1), 0)).r * x[i] * y[j];
    return sum;
}
float2 tint_at(float2 at) { return b.SampleLevel(smooth_edge, (at * .5 - place + .5) / tint_size, 0).rg; }
// How much red and blue change at each dot when they are taken from where they lie.
[numthreads(8, 8, 1)]
void right_apart(uint3 id : SV_DispatchThreadID) {
    if (any((int2)id.xy >= size)) return;
    const float y = a.Load(int3(id.xy, 0)).r;
    const float2 own = tint_at(id.xy);
    to[id.xy] = float4(between(id.xy + red) - y + (tint_at(id.xy + red).g - own.g) * more_red.x, between(id.xy + blue) - y + (tint_at(id.xy + blue).r - own.r) * more_blue.y, 0, 0);
}
// The weights of red and blue in brightness follow from the matrix.
[numthreads(8, 8, 1)]
void right_light(uint3 id : SV_DispatchThreadID) {
    if (any((int2)id.xy >= size)) return;
    const float2 more = b.Load(int3(id.xy, 0)).rg;
    to[id.xy] = a.Load(int3(id.xy, 0)).r + (1 - more_red.x / 2) * more.r + (1 - more_blue.y / 2) * more.g;
}
[numthreads(8, 8, 1)]
void right_tint(uint3 id : SV_DispatchThreadID) {
    if (any((int2)id.xy >= tint_size)) return;
    // Where this one lies among the dots of brightness, and those around it, the nearer the more.
    const float2 at = 2 * (float2)id.xy + 2 * place, first = floor(at);
    float2 sum = 0; float whole = 0;
    [unroll] for (int j = -1; j <= 2; j++) [unroll] for (int i = -1; i <= 2; i++) {
        const float2 near = first + float2(i, j), far = abs(near - at);
        const float weight = max(0, 1 - far.x / 2) * max(0, 1 - far.y / 2);
        sum += weight * b.Load(int3(clamp((int2)near, 0, size - 1), 0)).rg; whole += weight;
    }
    sum /= whole;
    const float light = (1 - more_red.x / 2) * sum.r + (1 - more_blue.y / 2) * sum.g;
    to[id.xy] = float4(a.Load(int3(id.xy, 0)).rg + (sum.gr - light) / float2(more_blue.y, more_red.x), 0, 0);
}

// What the processor has to see. A few dots from all over the picture, by which another scene is told from the same one going on.
[numthreads(32, 18, 1)]
void spots(uint3 id : SV_DispatchThreadID) { told[id.y * 32 + id.x] = asuint(a.Load(int3((2 * id.xy + 1) * (uint2)size / uint2(64, 36), 0)).r); }
// How busy each field of 384 by 216 dots is, and then the busiest of them: what the film has there and what ours became, as small as the film. After that the film's noise, looked at
// all over it.
[numthreads(8, 8, 1)]
void fields(uint3 id : SV_DispatchThreadID) {
    const int2 field = min(int2(384, 216), size), count = max(1, (uint2)size / (uint2)field), which = id.xy / uint2(76, 43);
    const int2 in_ = (int2)(id.xy % uint2(76, 43)) * 5 + 2, at = which * field + in_;
    if (any(which >= count) || any(in_ >= field - 2)) return;
#define F(x, y) a.Load(int3(at + int2(x, y), 0)).r
    InterlockedAdd(told[which.y * count.x + which.x], (uint)(abs(F(-2, 0) + F(2, 0) + F(0, -2) + F(0, 2) - 4 * F(0, 0)) * 4096 + .5));
}
Buffer<uint> busy : register(t4);
[numthreads(8, 8, 1)]
void field(uint3 id : SV_DispatchThreadID) {
    const int2 all = min(int2(384, 216), size);
    const uint2 count = max(1, (uint2)size / (uint2)all);
    uint most_ = 0, best = 0;
    [loop] for (uint i = 0; i < count.x * count.y; i++) if (busy[i] > most_) { most_ = busy[i]; best = i; }
    const int2 first = int2(best % count.x, best / count.x) * all, at = first + (int2)id.xy;
    if (id.x == 0 && id.y == 0) told[0] = most_;
    if ((int)id.x < all.x && (int)id.y < all.y) told[1 + id.y * all.x + id.x] = f32tof16(a.Load(int3(at, 0)).r) | f32tof16(b.SampleLevel(smooth_edge, (at + .5) / size, 0).r) << 16;
}
[numthreads(8, 8, 1)]
void grain(uint3 id : SV_DispatchThreadID) {
    const uint step = (uint)step_;
    const int2 at = id.xy * step + 1, count = (uint2)(size - 3) / step + 1, all = min(int2(384, 216), size);
    if (any((int2)id.xy >= count)) return;
    float sum = 0;
    [unroll] for (int j = -1; j <= 1; j++) [unroll] for (int i = -1; i <= 1; i++) sum += a.Load(int3(at + int2(i, j), 0)).r;
    told[1 + all.x * all.y + id.y * count.x + id.x] = asuint(abs(a.Load(int3(at, 0)).r - sum / 9));
}
// The middle of the picture, for finding red and blue beside green: for each dot of colour the two by two dots of light around it, and colour itself.
[numthreads(8, 8, 1)]
void middle(uint3 id : SV_DispatchThreadID) {
    const int2 half_ = min(int2(480, 270), size >> 1);
    if (any((int2)id.xy >= half_)) return;
    const int2 at = from + (int2)id.xy, dot_ = at * 2;
    const uint to_ = (id.y * half_.x + id.x) * 3;
    const float2 own = b.Load(int3(at, 0)).rg - .5;
    told[to_] = f32tof16(a.Load(int3(dot_, 0)).r) | f32tof16(a.Load(int3(dot_ + int2(1, 0), 0)).r) << 16;
    told[to_ + 1] = f32tof16(a.Load(int3(dot_ + int2(0, 1), 0)).r) | f32tof16(a.Load(int3(dot_ + 1, 0)).r) << 16;
    told[to_ + 2] = f32tof16(own.x) | f32tof16(own.y) << 16;
}
