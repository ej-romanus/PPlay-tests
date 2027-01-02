// What is done to the film's planes as they are, in the numbers that they are stored in.
cbuffer Planes : register(b1) {
    int2 from, size, tint_from, tint_size;  // the picture in its textures
    float4 smooth_by;                       // how often it looks, what is alike, how far it looks, and which picture it is
    float4 by;                              // the film's numbers in 65535ths to whole ones: for the first and the second layer. Which rows are of the first moment
    int2 second_from, second_tint_from;
};
SamplerState smooth_edge : register(s0);
Texture2DArray<float> light_in : register(t0);
Texture2DArray<float2> tint_in : register(t1);
Texture2DArray<float> blue_in : register(t0);
Texture2DArray<float> red_in : register(t1);

// Both colours in one, where a decoder on the processor keeps them apart.
float2 paired(float4 pos : SV_Position) : SV_Target { const int4 at = int4((int2)pos.xy, 0, 0); return float2(blue_in.Load(at), red_in.Load(at)); }

// Steps are smoothed as libplacebo does: a dot that is almost the average of four around it, further out each time, becomes that average.
float chance(inout float state) { state = frac(state * (34 * state + 1) / 289) * 289; return frac(state / 41); }
#define SMOOTHED(name, Type, texture_, first, whole, much) \
Type name(float4 pos : SV_Position) : SV_Target { \
    const float2 at = pos.xy; \
    float2 all; float layers; texture_.GetDimensions(all.x, all.y, layers); \
    Type value = texture_.Load(int4(first + (int2)at, 0, 0)); \
    float state = frac((at.x * .0671 + at.y * .00584 + smooth_by.w * .618) * 52.98) * 289; \
    const float2 least = first + .5, most = first + whole - .5; \
    [loop] for (int i = 1; i <= (int)smooth_by.x; i++) { \
        const float reach = chance(state) * i * smooth_by.z, angle = chance(state) * 6.28318531; \
        const float2 o = reach * float2(cos(angle), sin(angle)), middle = first + at; \
        const Type around = (texture_.SampleLevel(smooth_edge, float3(clamp(middle + o, least, most) / all, 0), 0) + texture_.SampleLevel(smooth_edge, float3(clamp(middle - o, least, most) / all, 0), 0) \
            + texture_.SampleLevel(smooth_edge, float3(clamp(middle + float2(-o.y, o.x), least, most) / all, 0), 0) + texture_.SampleLevel(smooth_edge, float3(clamp(middle + float2(o.y, -o.x), least, most) / all, 0), 0)) * .25; \
        value = abs(value - around) * much < smooth_by.y / i ? around : value; \
    } \
    return value; \
}
SMOOTHED(smooth_light, float, light_in, from, size, by.x)
SMOOTHED(smooth_tint, float2, tint_in, tint_from, tint_size, by.y)

// Light from 0 to 1 and colour around a half, for whoever wants them so.
float plain_light(float4 pos : SV_Position) : SV_Target { return light_in.Load(int4(from + (int2)pos.xy, 0, 0)) * smooth_by.x + smooth_by.y; }
float2 plain_tint(float4 pos : SV_Position) : SV_Target { return tint_in.Load(int4(tint_from + (int2)pos.xy, 0, 0)) * smooth_by.z + smooth_by.w; }

// Pictures that are stored in two halves, every other row in each (Combs.h). In old television the halves are of two moments, and what moves gets combs. But many films are only
// stored that way: their pictures are whole. In a whole picture a row is about as much like the next one as like the one after that. With a comb it is much more like the second.
RWBuffer<int> found : register(u0);         // squares with a comb, how many pictures in a row had them or not, whether that is how the film is, and whether this one is taken for combed
[numthreads(8, 8, 1)]
void combs_look(uint3 at : SV_DispatchThreadID) {
    if (any((int2)at.xy >= int2(size.x >> 3, (size.y - 2) >> 3))) return;
    const int2 corner = from + (int2)at.xy * 8;
    float next = 0, second = 0;
    [loop] for (int x = 0; x < 8; x++) {
        float a = light_in.Load(int4(corner + int2(x, 0), 0, 0)), b = light_in.Load(int4(corner + int2(x, 1), 0, 0));
        [loop] for (int y = 0; y < 8; y++) {
            const float c = light_in.Load(int4(corner + int2(x, y + 2), 0, 0));
            next += abs(a - b); second += abs(a - c);
            a = b; b = c;
        }
    }
    // 16 steps of eight bits.
    if (next > second * 2 + 16 / by.z) InterlockedAdd(found[0], 1);
}
// Films with a new moment in every half have combs in one picture after the other as long as anything moves. One that was made longer for American television has two in a row
// and then three without. So after twelve in a row the rest counts too, also what is too dark or too slow to tell. That ends after ten seconds of whole pictures.
[numthreads(1, 1, 1)]
void combs_judge() {
    const bool differs = found[0] >= (int)max(2u, (uint)((size.x >> 3) * ((size.y - 2) >> 3)) / 2000u);
    int row = found[1], is_halved = found[2];
    if (differs) { row = max(row, 0) + 1; if (row >= 12) is_halved = 1; } else { row = min(row, 0) - 1; if (row <= -250) is_halved = 0; }
    found[0] = 0; found[1] = row; found[2] = is_halved; found[3] = differs || is_halved;
}
Buffer<int> judged : register(t2);
// The rows of the second moment are made of those around them, along the direction in which both sides are most alike. Where they fit what is there, nothing moved, and the film
// keeps them.
float whole_light(float4 pos : SV_Position) : SV_Target {
    const int2 at = (int2)pos.xy, last = size - 1;
    const float own = light_in.Load(int4(from + at, 0, 0));
    [branch] if (!judged[3] || (at.y & 1) == (int)by.w) return own;
    const int up = at.y > 0 ? at.y - 1 : at.y + 1, down = at.y < last.y ? at.y + 1 : at.y - 1;
    float a[7], b[7];
    [unroll] for (int i = 0; i < 7; i++) { const int x = clamp(at.x + i - 3, 0, last.x); a[i] = light_in.Load(int4(from + int2(x, up), 0, 0)); b[i] = light_in.Load(int4(from + int2(x, down), 0, 0)); }
    float best = abs(a[2] - b[2]) + abs(a[3] - b[3]) + abs(a[4] - b[4]) - 1 / by.z, made = (a[3] + b[3]) / 2;
    [unroll] for (int way = -2; way <= 2; way++) {
        const float apart = abs(a[max(2 + way, 0)] - b[max(2 - way, 0)]) + abs(a[3 + way] - b[3 - way]) + abs(a[min(4 + way, 6)] - b[min(4 - way, 6)]);
        if (apart < best) { best = apart; made = (a[3 + way] + b[3 - way]) / 2; }
    }
    // How far this row may be from the two around it, by how much those that are two away change too.
    const float over = light_in.Load(int4(from + int2(at.x, max(at.y - 2, at.y & 1)), 0, 0)), under = light_in.Load(int4(from + int2(at.x, min(at.y + 2, last.y - ((last.y ^ at.y) & 1))), 0, 0));
    const float like = max(min(abs(own - over), abs(own - under)), 2 / by.z);
    const float least = min(a[3], b[3]) - like * .5, most = max(a[3], b[3]) + like * .5;
    return own >= least && own <= most ? own : made;
}
float2 whole_tint(float4 pos : SV_Position) : SV_Target {
    const int2 at = (int2)pos.xy, last = tint_size - 1;
    const float2 own = tint_in.Load(int4(tint_from + at, 0, 0));
    [branch] if (!judged[3] || (at.y & 1) == (int)by.w) return own;
    const float2 a = tint_in.Load(int4(tint_from + int2(at.x, at.y > 0 ? at.y - 1 : at.y + 1), 0, 0)), b = tint_in.Load(int4(tint_from + int2(at.x, at.y < last.y ? at.y + 1 : at.y - 1), 0, 0));
    const float2 near = 2 / by.z;
    return own >= min(a, b) - near && own <= max(a, b) + near ? own : (a + b) / 2;
}

// The bars of a film: how many of 160 dots of each row, and then of each column, are brighter than black, and how many clearly so, in the upper half of each number.
RWBuffer<uint> lit : register(u0);
[numthreads(32, 8, 1)]
void bars(uint3 at : SV_DispatchThreadID) {
    const int line_ = at.y;
    if (at.x >= 160 || line_ >= size.x + size.y) return;
    const bool is_row = line_ < size.y;
    const int across = is_row ? size.x : size.y, spot = min((int)((at.x + .5) * across / 160), across - 1);
    const float v = light_in.Load(int4(from + (is_row ? int2(spot, line_) : int2(line_ - size.y, spot)), 0, 0)) * by.z;
    if (v > 20.5) InterlockedAdd(lit[line_], v > 28.5 ? 65537 : 1);
}
