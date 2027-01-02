// How much of a scene is bright, for a film whose lights go above white (SMPVLift.mm). Steady for as long as a scene lasts, so that nothing in it gets brighter or darker because
// something else comes into the picture. A cut counts at once. Only what gets bright is followed quickly, or a flash would dazzle.
cbuffer Scene : register(b1) { float4 film_part, tint_part; float2 pace, scene_none; };     // where the film is in its texture: begin and size, from 0 to 1
Texture2DArray<float> film_light : register(t0);
Texture2DArray<float2> film_tint : register(t1);
Texture2D<float2> now : register(t2);
Texture2D<float2> before : register(t3);
Texture2D<float2> last : register(t4);
float2 measure(float4 pos : SV_Position) : SV_Target {
    float2 sum = 0;
    [unroll] for (int j = 0; j < 4; j++) [unroll] for (int i = 0; i < 4; i++) {
        const float2 at = (pos.xy + (float2(i, j) - 1.5) * .25) / float2(64, 32);
        float3 c = float3(film_light.SampleLevel(smooth_edge, float3(film_part.xy + at * film_part.zw, 0), 0), film_tint.SampleLevel(smooth_edge, float3(tint_part.xy + at * tint_part.zw, 0), 0));
        c = joined(float3(c.x * code.x + code.y, c.yz * code.z + code.w));
        if (has(COLOURS)) c = adjusted(c);
        c = saturate(c);
        sum += float2(brightest(c), dot(c, float3(.2126, .7152, .0722)));
    }
    return sum / 16;
}
float2 settle(float4 pos : SV_Position) : SV_Target {
    float2 whole = now.Load(int3(0, 0, 6));
    [branch] if (pace.x < 1) {
        float apart = 0;
        [unroll] for (int j = 0; j < 4; j++) [unroll] for (int i = 0; i < 8; i++) apart += abs(now.Load(int3(i, j, 3)).y - before.Load(int3(i, j, 3)).y);
        if (apart / 32 <= .07) {
            const float2 was = last.Load(int3(0, 0, 0));
            whole = was + (whole - was) * float2(whole.x > was.x ? pace.y : pace.x, pace.x);
        }
    }
    return whole;
}
