// Translated from ../shaders/SSimDownscaler.glsl (see original for license)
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
float3x3 ScaleH(thread float2& pos, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float low = -1.0;
    float high = 1.0;
    float W = 0.0;
    float3x3 avg = float3x3(float3(0.0), float3(0.0), float3(0.0));
    for (float k = low; k <= high; k += 1.0)
    {
        pos.x = ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))).x + ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))).x * k);
        float rel = k + 0.0;
        float w = powr(0.5, abs(rel));
        float4 MR = smpv_tex1.sample(smpv_tex1Smplr, pos, level(0.0));
        float3x3 _116 = float3x3(float3(MR.xyz * MR.w), float3(MR.xyz), float3(MR.www)) * w;
        avg = float3x3(avg[0] + _116[0], avg[1] + _116[1], avg[2] + _116[2]);
        W += w;
    }
    avg = avg * (1.0 / W);
    return avg;
}

static inline __attribute__((always_inline))
float4 hook(thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float2 pos = (float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()));
    float low = -1.0;
    float high = 1.0;
    float W = 0.0;
    float3x3 avg = float3x3(float3(0.0), float3(0.0), float3(0.0));
    for (float k = low; k <= high; k += 1.0)
    {
        pos.y = ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))).y + ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))).y * k);
        float rel = k + 0.0;
        float w = powr(0.5, abs(rel));
        float2 param = pos;
        float3x3 _195 = ScaleH(param, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr);
        float3x3 _196 = _195 * w;
        avg = float3x3(avg[0] + _196[0], avg[1] + _196[1], avg[2] + _196[2]);
        W += w;
    }
    avg = avg * (1.0 / W);
    float4 L = smpv_tex0.sample(smpv_tex0Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))), level(0.0));
    return float4((avg[1] + (avg[2] * L.xyz)) - avg[0], L.w);
}

kernel void smpv_SSimDownscaler_3(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr), uint2(p));
    }
}
