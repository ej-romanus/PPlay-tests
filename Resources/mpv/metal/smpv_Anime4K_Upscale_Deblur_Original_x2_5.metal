// Translated from ../shaders/Anime4K_Upscale_Deblur_Original_x2.glsl (see original for license)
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
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr)
{
    float2 d = float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()));
    float dval = smpv_tex1.sample(smpv_tex1Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).y;
    if (dval < 0.100000001490116119384765625)
    {
        return smpv_tex0.sample(smpv_tex0Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0));
    }
    float4 dc = smpv_tex2.sample(smpv_tex2Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0));
    if (abs(dc.x + dc.y) <= 9.9999997473787516355514526367188e-05)
    {
        return smpv_tex0.sample(smpv_tex0Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0));
    }
    float xpos = -sign(dc.x);
    float ypos = -sign(dc.y);
    float4 xval = smpv_tex0.sample(smpv_tex0Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + float2(d.x * xpos, 0.0)), level(0.0));
    float4 yval = smpv_tex0.sample(smpv_tex0Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + float2(0.0, d.y * ypos)), level(0.0));
    float xyratio = abs(dc.x) / (abs(dc.x) + abs(dc.y));
    float4 avg = (xval * xyratio) + (yval * (1.0 - xyratio));
    return (avg * dval) + (smpv_tex0.sample(smpv_tex0Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)) * (1.0 - dval));
}

kernel void smpv_Anime4K_Upscale_Deblur_Original_x2_5(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float> smpv_tex2 [[texture(2)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], sampler smpv_tex2Smplr [[sampler(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr, gl_GlobalInvocationID, out_image, smpv_tex2, smpv_tex2Smplr), uint2(p));
    }
}
