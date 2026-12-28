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
float gaussian(thread const float& x, thread const float& s, thread const float& m)
{
    return (1.0 / (s * 2.5066273212432861328125)) * exp((-0.5) * powr(abs(x - m) / s, 2.0));
}

static inline __attribute__((always_inline))
float lumGaussian(thread const float2& pos, thread const float2& d, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr)
{
    float s = (1.0 * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())).y) / 1080.0;
    float kernel_size = (s * 2.0) + 1.0;
    float param = 0.0;
    float param_1 = s;
    float param_2 = 0.0;
    float g = smpv_tex2.sample(smpv_tex2Smplr, pos, level(0.0)).x * gaussian(param, param_1, param_2);
    float param_3 = 0.0;
    float param_4 = s;
    float param_5 = 0.0;
    float gn = gaussian(param_3, param_4, param_5);
    float param_6 = 1.0;
    float param_7 = s;
    float param_8 = 0.0;
    g += ((smpv_tex2.sample(smpv_tex2Smplr, (pos - d), level(0.0)).x + smpv_tex2.sample(smpv_tex2Smplr, (pos + d), level(0.0)).x) * gaussian(param_6, param_7, param_8));
    float param_9 = 1.0;
    float param_10 = s;
    float param_11 = 0.0;
    gn += (gaussian(param_9, param_10, param_11) * 2.0);
    for (int i = 2; float(i) < kernel_size; i++)
    {
        float param_12 = float(i);
        float param_13 = s;
        float param_14 = 0.0;
        g += ((smpv_tex2.sample(smpv_tex2Smplr, (pos - (d * float(i))), level(0.0)).x + smpv_tex2.sample(smpv_tex2Smplr, (pos + (d * float(i))), level(0.0)).x) * gaussian(param_12, param_13, param_14));
        float param_15 = float(i);
        float param_16 = s;
        float param_17 = 0.0;
        gn += (gaussian(param_15, param_16, param_17) * 2.0);
    }
    return g / gn;
}

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image)
{
    float2 param = (float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()));
    float2 param_1 = float2(0.0, (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))).y);
    return float4(fast::min(smpv_tex1.sample(smpv_tex1Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).x - lumGaussian(param, param_1, smpv_tex0, smpv_tex0Smplr, smpv_tex2, smpv_tex2Smplr), 0.0));
}

kernel void smpv_Anime4K_Upscale_DTD_x2_2(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float> smpv_tex2 [[texture(2)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], sampler smpv_tex2Smplr [[sampler(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, smpv_tex2, smpv_tex2Smplr, smpv_tex1, smpv_tex1Smplr, gl_GlobalInvocationID, out_image), uint2(p));
    }
}
