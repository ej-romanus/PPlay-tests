// Translated from ../shaders/SSimDownscaler.glsl (see original for license)
#pragma clang diagnostic ignored "-Wmissing-prototypes"

#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

struct Dimensions
{
    float2 input_size;
    float2 target_size;
};

constant uint3 gl_WorkGroupSize [[maybe_unused]] = uint3(8u, 8u, 1u);

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, constant Dimensions& _48, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float2 base = (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * ((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _48.input_size) + float2(0.0));
    float low = ceil(((((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) - ((float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))) * 2.0)) * _48.input_size) - float2(0.0)) + float2(0.0)) - float2(0.5)).y;
    float high = floor(((((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + ((float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))) * 2.0)) * _48.input_size) - float2(0.0)) + float2(0.0)) - float2(0.5)).y;
    float W = 0.0;
    float4 avg = float4(0.0);
    float2 pos = base;
    float _157;
    for (float k = low; k <= high; k += 1.0)
    {
        pos.y = (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))).y * ((k - 0.0) + 0.5);
        float rel = (pos.y - base.y) * float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height())).y;
        if (abs(rel) < 1.0)
        {
            _157 = ((((1.5 * abs(rel)) + (-2.5)) * abs(rel)) * abs(rel)) + 1.0;
        }
        else
        {
            _157 = ((((((-0.5) * abs(rel)) + 2.5) * abs(rel)) + (-4.0)) * abs(rel)) + 2.0;
        }
        float w = _157;
        float4 tex = smpv_tex0.sample(smpv_tex0Smplr, pos, level(0.0)) * 1.0;
        avg += ((tex * w) * tex);
        W += w;
    }
    avg /= float4(W);
    return avg;
}

kernel void smpv_SSimDownscaler_0(constant Dimensions& _48 [[buffer(0)]], texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, gl_GlobalInvocationID, out_image, _48, smpv_tex1, smpv_tex1Smplr), uint2(p));
    }
}
