// Translated from ../shaders/Anime4K_Upscale_Deblur_DoG_x2.glsl (see original for license)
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
float lumGaussian7(thread const float2& pos, thread const float2& d, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float g = (smpv_tex1.sample(smpv_tex1Smplr, (pos - (d + d)), level(0.0)).x + smpv_tex1.sample(smpv_tex1Smplr, (pos + (d + d)), level(0.0)).x) * 0.06136000156402587890625;
    g += ((smpv_tex1.sample(smpv_tex1Smplr, (pos - d), level(0.0)).x + smpv_tex1.sample(smpv_tex1Smplr, (pos + d), level(0.0)).x) * 0.24477000534534454345703125);
    g += (smpv_tex1.sample(smpv_tex1Smplr, pos, level(0.0)).x * 0.3877399861812591552734375);
    return g;
}

static inline __attribute__((always_inline))
float min3v(thread const float& a, thread const float& b, thread const float& c)
{
    return fast::min(fast::min(a, b), c);
}

static inline __attribute__((always_inline))
float max3v(thread const float& a, thread const float& b, thread const float& c)
{
    return fast::max(fast::max(a, b), c);
}

static inline __attribute__((always_inline))
float2 minmax3(thread const float2& pos, thread const float2& d, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float a = smpv_tex1.sample(smpv_tex1Smplr, (pos - d), level(0.0)).x;
    float b = smpv_tex1.sample(smpv_tex1Smplr, pos, level(0.0)).x;
    float c = smpv_tex1.sample(smpv_tex1Smplr, (pos + d), level(0.0)).x;
    float param = a;
    float param_1 = b;
    float param_2 = c;
    float param_3 = a;
    float param_4 = b;
    float param_5 = c;
    return float2(min3v(param, param_1, param_2), max3v(param_3, param_4, param_5));
}

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex1, sampler smpv_tex1Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr)
{
    float2 param = (float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()));
    float2 param_1 = float2((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))).x, 0.0);
    float2 param_2 = (float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()));
    float2 param_3 = float2((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))).x, 0.0);
    return float4(lumGaussian7(param, param_1, smpv_tex1, smpv_tex1Smplr), minmax3(param_2, param_3, smpv_tex1, smpv_tex1Smplr), 0.0);
}

kernel void smpv_Anime4K_Upscale_Deblur_DoG_x2_1(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex1, smpv_tex1Smplr, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr), uint2(p));
    }
}
