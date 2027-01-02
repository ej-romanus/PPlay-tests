// Subtitles over the film. Their page is a picture in sRGB, multiplied by how much it covers, and dots are mixed as they are in the screen's own numbers.
cbuffer Words : register(b0) { float2 screen, page; float white, way, fade, none; };
Buffer<float4> places : register(t0);       // where a patch is on the page, and on the screen
Texture2D<float4> letters : register(t1);
SamplerState smooth_edge : register(s0);
struct Dot { float4 pos : SV_Position; float2 at : PLACE; };
Dot patch_corner(uint i : SV_VertexID, uint number : SV_InstanceID) {
    const float4 from = places[number * 2], to = places[number * 2 + 1];
    const float2 corner = float2(i & 1, i >> 1);
    Dot d;
    d.pos = float4((to.xy + corner * to.zw) / screen * float2(2, -2) + float2(-1, 1), 0, 1);
    d.at = (from.xy + corner * from.zw) / page;
    return d;
}
float4 patch_dot(Dot d) : SV_Target {
    float4 c = letters.Sample(smooth_edge, d.at);
    [branch] if (way == 0 && white == 1) return c * fade;
    if (c.a <= 0) return 0;
    const float3 own = saturate(c.rgb / c.a), lit = pow(own, 2.2) * white;
    float3 made;
    if (way == 0) made = pow(saturate(lit), 1 / 2.2);
    else if (way == 1) {
        const float3 wide = float3(dot(lit, float3(.6274039, .3292830, .0433131)), dot(lit, float3(.0690973, .9195404, .0113623)), dot(lit, float3(.0163914, .0880133, .8955953)));
        const float3 p = pow(saturate(wide / 10000), .15930176);
        made = pow((.8359375 + 18.8515625 * p) / (1 + 18.6875 * p), 78.84375);
    } else made = lit / 80;
    return float4(made, 1) * (c.a * fade);
}
