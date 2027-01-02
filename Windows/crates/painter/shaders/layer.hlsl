// Both layers of Dolby Vision's profile 7 put together with whole numbers, as `dolby::layers` in `reel` does it, whose sums follow ETSI GS CCM 001. What comes out has 12 bits, in the
// upper ones of 16.
cbuffer Planes : register(b1) {
    int2 from, size, tint_from, tint_size; float4 smooth_by; float4 by; int2 second_from, second_tint_from;
};
Texture2DArray<float> light_in : register(t0);
Texture2DArray<float2> tint_in : register(t1);
Texture2DArray<float> second_light : register(t2);
Texture2DArray<float2> second_tint : register(t3);
Buffer<int> sums : register(t4);            // for each part what the first layer becomes, then what the second adds, and then for both colours which curve needs all three parts
// Both in whole numbers of ten bits.
int first(int2 at) { return (int)(light_in.Load(int4(from + at, 0, 0)) * by.x + .5); }
int2 first_tint(int2 at) { return (int2)(tint_in.Load(int4(tint_from + at, 0, 0)) * by.x + .5); }
int second(int2 at) { return (int)(second_light.Load(int4(second_from + at, 0, 0)) * by.y + .5); }
int2 second_of(int2 at) { return (int2)(second_tint.Load(int4(second_tint_from + at, 0, 0)) * by.y + .5); }

float add_light(float4 pos : SV_Position) : SV_Target {
    const int2 at = (int2)pos.xy, near = at >> 1, last = (size >> 1) - 1;
    const int2 far = clamp(near + ((at & 1) ? 1 : -1), 0, last);
    // Between four dots of the second layer, whose own are in the middle of four of the first.
    const int added = (9 * second(near) + 3 * second(int2(far.x, near.y)) + 3 * second(int2(near.x, far.y)) + second(far) + 8) >> 4;
    const int v = clamp(sums[clamp(first(at), 0, 1023)] + sums[3072 + clamp(added, 0, 1023)], 0, 4095);
    return v * 16 / 65535.;
}
int2 down_at(int x, int y) {
    x = clamp(x, 0, (size.x >> 2) - 1);
    const int near = y >> 1;
    return (192 * second_of(int2(x, near)) + 64 * second_of(int2(x, clamp(near + ((y & 1) ? 1 : -1), 0, (size.y >> 2) - 1))) + 128) >> 8;
}
int added_to(int part, int own, int3 codes, int more) {
    const int which = sums[6144 + (part - 1) * 1024 + clamp(own, 0, 1023)];
    int v = sums[part * 1024 + clamp(own, 0, 1023)];
    [branch] if (which > 0) {
        const float3 dots = clamp(codes / 1024., bend_low.xyz, bend_high.xyz);
        v = (int)clamp(mixed(part, dots[part], dots) * 4096 + .5, 0, 4095);
    }
    return clamp(v + sums[(3 + part) * 1024 + clamp(more, 0, 1023)], 0, 4095);
}
float2 add_tint(float4 pos : SV_Position) : SV_Target {
    const int2 at = (int2)pos.xy;
    // The colours of both lie on the same corner, so every second one is there already. First down, then across.
    int2 added;
    [branch] if ((at.x & 1) == 0) added = down_at(at.x >> 1, at.y);
    else {
        int2 c[8];
        [unroll] for (int i = 0; i < 8; i++) c[i] = down_at((at.x >> 1) + i - 3, at.y);
        added = clamp((22 * (c[0] + c[7]) + 94 * (c[1] + c[6]) - 524 * (c[2] + c[5]) + 2456 * (c[3] + c[4]) + 2048) >> 12, 0, 1023);
    }
    // How bright the first layer is where a colour lies: three dots of each of two lines.
    const int left = at.x > 0 ? 2 * at.x - 1 : 0;
    const int a = first(int2(left, 2 * at.y)) + 2 * first(2 * at) + first(2 * at + int2(1, 0)), b = first(int2(left, 2 * at.y + 1)) + 2 * first(2 * at + int2(0, 1)) + first(2 * at + 1);
    const int y = (((a + 2) >> 2) + ((b + 2) >> 2) + 1) >> 1;
    const int2 uv = first_tint(at);
    return float2(added_to(1, uv.x, int3(y, uv), added.x), added_to(2, uv.y, int3(y, uv), added.y)) * 16 / 65535.;
}
