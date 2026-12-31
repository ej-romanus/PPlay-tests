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
float comp_w(thread const float2& spatial_distance, thread const float& intensity_distance)
{
    return fast::max(100.0 * exp(((-2.0) * powr(length(spatial_distance), 2.0)) - (128.0 * powr(intensity_distance, 2.0))), 1.0000000237422279903610827365882e-32);
}

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex1, sampler smpv_tex1Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr)
{
    float4 output_pix = float4(0.0, 0.0, 0.0, 1.0);
    float luma_zero = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).x;
    float wt = 0.0;
    float2 ct = float2(0.0);
    for (int i = -1; i < 2; i++)
    {
        for (int j = -1; j < 2; j++)
        {
            float2 chroma_pixels = smpv_tex0.sample(smpv_tex0Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(float(i), float(j)) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))), level(0.0)).xy;
            float luma_pixels = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(float(i), float(j)) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).x;
            float2 param = float2(float(i), float(j));
            float param_1 = luma_zero - luma_pixels;
            float w = comp_w(param, param_1);
            wt += w;
            ct += (chroma_pixels * w);
        }
    }
    float2 _185 = fast::clamp(ct / float2(wt), float2(0.0), float2(1.0));
    output_pix.x = _185.x;
    output_pix.y = _185.y;
    return output_pix;
}

kernel void smpv_CfL_Prediction_3(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex1, smpv_tex1Smplr, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr), uint2(p));
    }
}
