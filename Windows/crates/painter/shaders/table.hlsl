// What becomes of every colour, for some thousand of them. What lies between is mixed by the card when it draws.
RWTexture3D<unorm float4> all_colours : register(u0);
Texture3D<float4> tints : register(t3);
[numthreads(8, 8, 4)]
void fill(uint3 at : SV_DispatchThreadID) {
    uint3 size; all_colours.GetDimensions(size.x, size.y, size.z);
    if (any(at >= size)) return;
    const float3 v = at / float3(size - 1);
    // Colours lie closer to each other near grey, where most of them are.
    const float2 c = (v.xy - .5) * abs(v.xy - .5) * 2;
    const float3 ycc = float3(v.z, has(BENT) ? c + .5 : c);
    all_colours[at] = float4(shown(ycc, ycc, 0, tints), 1);
}
