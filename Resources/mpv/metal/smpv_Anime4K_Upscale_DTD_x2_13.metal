// Translated from ../shaders/Anime4K_Upscale_DTD_x2.glsl (see original for license)
#pragma clang diagnostic ignored "-Wmissing-prototypes"

#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

constant uint3 gl_WorkGroupSize [[maybe_unused]] = uint3(8u, 8u, 1u);

struct Dimensions
{
    float2 input_size;
    float2 target_size;
};

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr)
{
    float2 d = float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()));
    float relstr = (float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())).y / 1080.0) * 0.4000000059604644775390625;
    float2 pos = (float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()));
    for (int i = 0; i < 1; i++)
    {
        float2 dn = smpv_tex2.sample(smpv_tex2Smplr, pos, level(0.0)).xy;
        float2 dd = ((dn / float2(length(dn) + 0.00999999977648258209228515625)) * d) * relstr;
        pos -= dd;
    }
    return smpv_tex0.sample(smpv_tex0Smplr, pos, level(0.0));
}

kernel void smpv_Anime4K_Upscale_DTD_x2_13(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex2 [[texture(2)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex2Smplr [[sampler(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, gl_GlobalInvocationID, out_image, smpv_tex2, smpv_tex2Smplr), uint2(p));
    }
}
