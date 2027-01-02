// What happens to the numbers of one dot, from those of the film to those of the screen. The twin of src/work.rs: both do the same sums in the same order. What each row of
// `Work` holds is said there.
cbuffer Work : register(b0) {
    float4 code, rows[3], light[3], to_screen[3], colours, turn, low, high, wish, more, recipe, lift;
    uint flags; uint3 work_none;
};
#define PQ 1
#define HLG 2
#define TO_PQ 4
#define STRAIGHT 8
#define COLOURS 16
#define TONE 32
#define NARROW 64
#define CONSTANT 128
#define RECIPE 256
#define TINTS 512
#define LIGHTS 1024
#define NEAR 2048
#define EYE 4096
#define BENT 8192
#define CURVES 16384
bool has(uint flag) { return (flags & flag) != 0; }

SamplerState smooth_edge : register(s0);    // between dots, and the last ones go on

float3 all_of(float4 m[3], float3 v) { return float3(dot(m[0].xyz, v) + m[0].w, dot(m[1].xyz, v) + m[1].w, dot(m[2].xyz, v) + m[2].w); }
// PQ, where 1 is 10,000 nits.
float3 nits(float3 code) { const float3 p = pow(saturate(code), 1 / 78.84375); return pow(max(p - .8359375, 0) / (18.8515625 - 18.6875 * p), 1 / .15930176); }
float3 stored(float3 light) { const float3 p = pow(saturate(light), .15930176); return pow((.8359375 + 18.8515625 * p) / (1 + 18.6875 * p), 78.84375); }

// The same sums as mpv's, on the numbers that the film is stored in.
float3 adjusted(float3 c) {
    const float y = dot(c, float3(.2126, .7152, .0722));
    const float2 d = float2((c.b - y) / 1.8556, (c.r - y) / 1.5748) * colours.z;
    const float2 t = float2(d.x * turn.x - d.y * turn.y, d.x * turn.y + d.y * turn.x);
    const float red = y + t.y * 1.5748, blue = y + t.x * 1.8556;
    c = float3(red, (y - red * .2126 - blue * .0722) / .7152, blue) * colours.y + colours.x;
    return pow(max(c, 0), colours.w);
}
float lit_2020(float v) { return v < .08145 ? v / 4.5 : pow(max((v + .0993) / 1.0993, 0), 1 / .45); }
// Red, green and blue from light and colour as the film has them, still bent.
float3 constant_joined(float3 ycc) {
    // Blue and red are differences from light itself here, and green is what is left of that.
    const float blue = ycc.x + ycc.y * (ycc.y <= 0 ? 1.9404 : 1.5816), red = ycc.x + ycc.z * (ycc.z <= 0 ? 1.7184 : .9936);
    const float green = (lit_2020(ycc.x) - .2627 * lit_2020(red) - .0593 * lit_2020(blue)) / .6780;
    return float3(red, green < .018054 ? green * 4.5 : 1.0993 * pow(max(green, 0), .45) - .0993, blue);
}
float3 joined(float3 ycc) { float3 c = all_of(rows, ycc); [branch] if (has(CONSTANT)) c = constant_joined(ycc); return c; }

// How much brighter an ordinary film gets. Above 0 for what shall be brighter and 1 for the brightest. White and pale tones count by how bright they look. Fire, lamps and magic
// are drawn in strong colours, which look darker than they are meant, so those also count by their strongest part.
float strong(float3 c) {
    const float most = max(c.r, max(c.g, c.b)), least = min(c.r, min(c.g, c.b));
    return lift.w * smoothstep(has(NEAR) ? .6 : .45, .9, (most - least) / max(most, .001));
}
float level(float3 c, float much) { const float y = dot(c, float3(.2126, .7152, .0722)); return y + (max(c.r, max(c.g, c.b)) - y) * much * strong(c); }
float brightest(float3 c) { return saturate((level(c, .8) - lift.z) / (1 - lift.z)); }
float lifted(float3 tone, float3 near, float bright) {
    float times;
    [branch] if (has(RECIPE)) {
        // What else is in the picture doesn't matter, and colours stay the film's own.
        const float own = level(tone, .4), v = has(NEAR) ? clamp(level(near, .4), own - .04, own + .04) : own;
        times = recipe.x + recipe.y / (v + recipe.z) + recipe.w * pow(saturate(v), lift.x);
    } else {
        // By what is around a dot, so that grain is as fine as it was. Sparks and edges still go by themselves.
        const float own = brightest(tone), much = has(NEAR) ? clamp(brightest(near), max(0, own - .15), min(1, own + .15)) : own;
        times = 1 + (lift.y - 1) * (1 - .65 * smoothstep(.1, .7, bright)) * much * much * much;
    }
    return times;
}

float3 warmed(float3 c) {
    if (turn.z == 1) return c;
    const float3 made = c * float3(turn.z, 1, turn.w), much = float3(.2627, .6780, .0593);
    return made * (max(dot(c, much), 1e-7) / max(dot(made, much), 1e-7));
}
// Bends how bright a dot is, and leaves its colour.
float3 toned(float3 c) {
    const float3 eye = stored(float3(dot(c, float3(1688, 2146, 262)), dot(c, float3(683, 2951, 462)), dot(c, float3(99, 309, 3688))) / 4096);
    const float i = (eye.x + eye.y) * .5;
    float2 t = float2(dot(eye, float3(6610, -13613, 7003)), dot(eye, float3(17933, -17390, -543))) / 4096;
    const float x = min(i, high.w) - low.x;
    float bent = low.y + (x > 0 ? ((high.x * x + high.y) * x + high.z) * x : (low.z * x + low.w) * x);
    bent = min(pow(saturate(max(bent, 0) * wish.y + wish.z), wish.w), wish.x);
    // Colours get weaker with it where the eye would see them stronger, on both sides of where nothing changes.
    const float hull = ((bent - 6) * bent + 9) * bent, was = ((i - 6) * i + 9) * i;
    t *= max(min(i / max(bent, 1e-4), hull / max(was, 1e-4)), 0) * more.x * (1 + more.y * max(i - bent, 0));
    const float3 back = nits(bent + float3(dot(t, float2(.00860904, .11102963)), -dot(t, float2(.00860904, .11102963)), dot(t, float2(.56003134, -.32062717))));
    return float3(dot(back, float3(3.4366066, -2.5064522, .0698454)), dot(back, float3(-.7913296, 1.9836005, -.1922709)), dot(back, float3(-.0259499, -.0989137, 1.1248636)));
}
// Colours that an ordinary screen doesn't have move towards grey of the same brightness, the more the further out they are.
float3 narrowed(float3 c) {
    const float y = saturate(dot(c, float3(.2126, .7152, .0722)));
    const float3 d = c - y, out_by = d > 0 ? d / max(1 - y, 1e-4) : -d / max(y, 1e-4);
    const float far = max(out_by.r, max(out_by.g, out_by.b));
    return far <= .8 ? c : y + d * ((.8 + .2 * (1 - exp(-(far - .8) / .2))) / far);
}
float3 ended(float3 c) { return has(TO_PQ) ? stored(c) : pow(saturate(c), more.w); }

// What the screen gets for a dot of the film, from 0 to 1. `near` is what is around it, and `bright` how much of the scene is.
float3 ordinary_shown(float3 c, float3 near, float bright, Texture3D<float4> tints) {
    [branch] if (has(COLOURS)) c = adjusted(c);
    c = max(c, 0);
    float3 made = pow(c, more.z);
    [branch] if (has(RECIPE | LIGHTS)) {
        float3 around = joined(near);
        [branch] if (has(COLOURS)) around = adjusted(around);
        made *= lifted(min(c, 1), saturate(around), bright);
    }
    made = all_of(light, made);
    // The middles of the first and the last step are black and full.
    [branch] if (has(TINTS)) made *= exp(tints.SampleLevel(smooth_edge, saturate(c) * (12. / 13) + .5 / 13, 0).rgb);
    return ended(all_of(to_screen, warmed(made)));
}
float3 hdr_shown(float3 c) {
    [branch] if (has(HLG)) {
        const float3 v = max(c, 0);
        const float3 scene = all_of(light, v <= .5 ? v * v / 3 : (exp((v - .55991073) / .17883277) + .28466892) / 12);
        // The curve of a screen with 1000 nits.
        c = scene * .1 * pow(max(dot(scene, float3(.2627, .6780, .0593)), 1e-6), .2);
    } else c = all_of(light, nits(c));
    c = warmed(c);
    [branch] if (has(TONE)) c = toned(c);
    [branch] if (has(COLOURS)) c = nits(adjusted(stored(c)));
    c = all_of(to_screen, c);
    [branch] if (has(NARROW)) c = narrowed(c);
    return ended(c);
}
float3 straight(float3 ycc) { float3 c = all_of(rows, ycc); [branch] if (has(COLOURS)) c = adjusted(c); return saturate(c); }
float3 shown(float3 ycc, float3 near, float bright, Texture3D<float4> tints) {
    float3 c;
    [branch] if (has(STRAIGHT)) c = straight(ycc);
    else [branch] if (has(PQ | HLG)) c = hdr_shown(joined(ycc));
    else c = ordinary_shown(joined(ycc), near, bright, tints);
    return c;
}

// Dolby Vision's curves, for three numbers from 0 to 1. Where a curve depends on its own number only, a table has it, a row for each. The others are worked out from all
// three: `pieces` has 8 rows for each part with where a piece begins (and how high its sums go, or 0 for one that the table has), and then its factors, 6 rows for each.
Texture2D<float> bends : register(t8);
Buffer<float4> pieces : register(t9);
cbuffer Bend : register(b2) { float4 bend_low, bend_high; uint4 bend_count; };
float mixed(uint part, float own, float3 dot_) {
    const uint first = part * 8;
    uint at = 0;
    [loop] for (uint i = 1; i < bend_count[part]; i++) if (own >= pieces[first + i].x) at = i;
    const uint order = (uint)pieces[first + at].y;
    if (order == 0) return -1;
    const uint from = 24 + (first + at) * 6;
    const float4 a = float4(dot_, dot_.x * dot_.y);
    const float3 b = float3(dot_.x * dot_.z, dot_.y * dot_.z, a.w * dot_.z);
    float4 pa = a; float3 pb = b;
    float sum = pieces[first + at].z;
    [loop] for (uint k = 0; k < order; k++) {
        sum += dot(pieces[from + k * 2], pa) + dot(pieces[from + k * 2 + 1].xyz, pb);
        pa *= a; pb *= b;
    }
    return saturate(sum);
}
float3 bent(float3 dots) {
    const float3 within = clamp(dots, bend_low.xyz, bend_high.xyz);
    float3 made;
    [unroll] for (uint i = 0; i < 3; i++) made[i] = bends.SampleLevel(smooth_edge, float2(within[i] * (1024. / 1025) + .5 / 1025, (i + .5) / 3), 0);
    [branch] if (bend_count.y) { const float v = mixed(1, within.y, within); if (v >= 0) made.y = v; }
    [branch] if (bend_count.z) { const float v = mixed(2, within.z, within); if (v >= 0) made.z = v; }
    return made;
}
