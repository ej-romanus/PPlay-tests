// Translated from ../shaders/Anime4K_Darken_VeryFast.glsl (see original for license)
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
    float scaled = (x - m) / s;
    return exp(((-0.5) * scaled) * scaled);
}

static inline __attribute__((always_inline))
float comp_gaussian_y(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image)
{
    float g = 0.0;
    float gn = 0.0;
    for (int i = 0; i < ((max(int(ceil(((0.25 * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())).y) / 1080.0) * 2.0)), 1) * 2) + 1); i++)
    {
        float di = float(i - (((max(int(ceil(((0.25 * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())).y) / 1080.0) * 2.0)), 1) * 2) + 1) / 2));
        float param = di;
        float param_1 = (0.25 * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())).y) / 1080.0;
        float param_2 = 0.0;
        float gf = gaussian(param, param_1, param_2);
        g += (smpv_tex2.sample(smpv_tex2Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0, di) * (float2(1.0) / float2(int2(smpv_tex2.get_width(), smpv_tex2.get_height()))))), level(0.0)).x * gf);
        gn += gf;
    }
    return g / gn;
}

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    return float4(fast::min(smpv_tex1.sample(smpv_tex1Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).x - comp_gaussian_y(smpv_tex0, smpv_tex0Smplr, smpv_tex2, smpv_tex2Smplr, gl_GlobalInvocationID, out_image), 0.0), 0.0, 0.0, 0.0);
}

kernel void smpv_Anime4K_Darken_VeryFast_2(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float> smpv_tex2 [[texture(2)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], sampler smpv_tex2Smplr [[sampler(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, smpv_tex2, smpv_tex2Smplr, gl_GlobalInvocationID, out_image, smpv_tex1, smpv_tex1Smplr), uint2(p));
    }
}
