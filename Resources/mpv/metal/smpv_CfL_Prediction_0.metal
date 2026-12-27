// Translated from ../shaders/CfL_Prediction.glsl (see original for license)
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
float comp_wd(thread const float2& v)
{
    float x = fast::min(length(v), 1.0);
    return smoothstep(0.0, 1.0, 1.0 - x);
}

static inline __attribute__((always_inline))
float4 hook(thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float2 luma_pos = (float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()));
    luma_pos.x += (0.0 / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())).x);
    float start = ceil(((luma_pos.x - (1.0 / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height())).x)) * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())).x) - 0.5);
    float end = floor(((luma_pos.x + (1.0 / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height())).x)) * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())).x) - 0.5);
    float wt = 0.0;
    float luma_sum = 0.0;
    float2 pos = luma_pos;
    for (float dx = start; dx <= end; dx += 1.0)
    {
        pos.x = (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))).x * (dx + 0.5);
        float2 dist = (pos - luma_pos) * float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()));
        float2 param = dist;
        float wd = comp_wd(param);
        float luma_pix = smpv_tex0.sample(smpv_tex0Smplr, pos, level(0.0)).x;
        luma_sum += (wd * luma_pix);
        wt += wd;
    }
    float _160 = luma_sum;
    float _161 = _160 / wt;
    luma_sum = _161;
    float4 output_pix = float4(_161, 0.0, 0.0, 1.0);
    return fast::clamp(output_pix, float4(0.0), float4(1.0));
}

kernel void smpv_CfL_Prediction_0(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr), uint2(p));
    }
}
