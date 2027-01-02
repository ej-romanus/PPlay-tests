// Light and colour in one picture, and apart again, for what wants to see the film so.
cbuffer Join : register(b1) {
    float4 code, rows[3], back[3];
    int2 from, tint_from;
    float4 tint_way, tint_within; float2 tint_one; float half_, stored_half;
};
SamplerState smooth_edge : register(s0);
Texture2DArray<float> film_light : register(t0);
Texture2DArray<float2> film_tint : register(t1);
Texture2D<float4> picture : register(t2);
float4 curve(float t) { return float4(((-.5 * t + 1) * t - .5) * t, (1.5 * t - 2.5) * t * t + 1, ((-1.5 * t + 2) * t + .5) * t, (.5 * t - .5) * t * t); }
float2 curved(float2 at) {
    const float2 base = floor(at);
    const float4 across = curve(at.x - base.x), down = curve(at.y - base.y);
    const float3 x = float3(-.5, across.z / (across.y + across.z) + .5, 2.5) + base.x, y = float3(-.5, down.z / (down.y + down.z) + .5, 2.5) + base.y;
    const float3 a = float3(across.x, across.y + across.z, across.w), d = float3(down.x, down.y + down.z, down.w);
    float2 sum = 0;
    [unroll] for (int j = 0; j < 3; j++) [unroll] for (int i = 0; i < 3; i++)
        sum += film_tint.SampleLevel(smooth_edge, float3(clamp(float2(x[i], y[j]), tint_within.xy, tint_within.zw) * tint_one, 0), 0) * (a[i] * d[j]);
    return sum;
}
float4 joined(float4 pos : SV_Position) : SV_Target {
    const int2 at = (int2)pos.xy;
    const float3 ycc = float3(film_light.Load(int4(from + at, 0, 0)) * code.x + code.y, curved(at * tint_way.xy + tint_way.zw) * code.z + code.w);
    return float4(float3(dot(rows[0].xyz, ycc), dot(rows[1].xyz, ycc), dot(rows[2].xyz, ycc)) + float3(0, half_, half_), 1);
}
float parted_light(float4 pos : SV_Position) : SV_Target { return dot(back[0].xyz, picture.Load(int3(pos.xy, 0)).rgb); }
float2 parted_tint(float4 pos : SV_Position) : SV_Target { const float3 c = picture.Load(int3(pos.xy, 0)).rgb; return float2(dot(back[1].xyz, c), dot(back[2].xyz, c)) + stored_half; }
