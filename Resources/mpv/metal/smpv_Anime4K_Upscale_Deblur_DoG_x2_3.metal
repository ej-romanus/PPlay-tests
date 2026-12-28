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
float4 hook(texture2d<float> smpv_tex1, sampler smpv_tex1Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr)
{
    float c = (smpv_tex1.sample(smpv_tex1Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).x - smpv_tex2.sample(smpv_tex2Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).x) * 0.60000002384185791015625;
    float t_range = 0.098999999463558197021484375;
    float c_t = abs(c);
    if ((c_t > 0.001000000047497451305389404296875) && (c_t < 0.100000001490116119384765625))
    {
        c_t = (c_t - 0.001000000047497451305389404296875) / t_range;
        c_t = powr(c_t, 0.60000002384185791015625);
        c_t = (c_t * t_range) + 0.001000000047497451305389404296875;
        c_t *= sign(c);
    }
    else
    {
        c_t = c;
    }
    float cc = fast::clamp(c_t + smpv_tex1.sample(smpv_tex1Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).x, smpv_tex2.sample(smpv_tex2Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).y, smpv_tex2.sample(smpv_tex2Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).z) - smpv_tex1.sample(smpv_tex1Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).x;
    return smpv_tex0.sample(smpv_tex0Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)) + float4(cc);
}

kernel void smpv_Anime4K_Upscale_Deblur_DoG_x2_3(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float> smpv_tex2 [[texture(2)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], sampler smpv_tex2Smplr [[sampler(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex1, smpv_tex1Smplr, gl_GlobalInvocationID, out_image, smpv_tex2, smpv_tex2Smplr, smpv_tex0, smpv_tex0Smplr), uint2(p));
    }
}
