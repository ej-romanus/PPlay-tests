// Translated from ../shaders/Anime4K_Clamp_Highlights.glsl (see original for license)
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
float get_luma(thread const float4& rgba)
{
    return dot(float4(0.2989999949932098388671875, 0.58700001239776611328125, 0.114000000059604644775390625, 0.0), rgba);
}

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image)
{
    float gmax = 0.0;
    for (int i = 0; i < 5; i++)
    {
        float4 param = smpv_tex0.sample(smpv_tex0Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(float(i - 2), 0.0) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))), level(0.0));
        float g = get_luma(param);
        gmax = fast::max(g, gmax);
    }
    return float4(gmax, 0.0, 0.0, 0.0);
}

kernel void smpv_Anime4K_Clamp_Highlights_0(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]], constant uint2& start [[buffer(4)]])
{
    gl_GlobalInvocationID.xy += start;
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, gl_GlobalInvocationID, out_image), uint2(p));
    }
}
