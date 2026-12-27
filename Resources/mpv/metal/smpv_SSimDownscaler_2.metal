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
        float3 L = smpv_tex0.sample(smpv_tex0Smplr, pos, level(0.0)).xyz;
        float3x3 _115 = float3x3(float3(L), float3(L * L), float3(smpv_tex1.sample(smpv_tex1Smplr, pos, level(0.0)).xyz)) * w;
        avg = float3x3(avg[0] + _115[0], avg[1] + _115[1], avg[2] + _115[2]);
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
        float3x3 _194 = ScaleH(param, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr);
        float3x3 _195 = _194 * w;
        avg = float3x3(avg[0] + _195[0], avg[1] + _195[1], avg[2] + _195[2]);
        W += w;
    }
    avg = avg * (1.0 / W);
    float Sl = dot(fast::max(avg[1] - (avg[0] * avg[0]), float3(0.0)), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875));
    float Sh = dot(fast::max(avg[2] - (avg[0] * avg[0]), float3(0.0)), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875));
    return float4(avg[0], mix(sqrt((Sh + 0.00015378701209556311368942260742188) / (Sl + 0.00015378701209556311368942260742188)) * 1.0, fast::clamp(Sh / Sl, 0.0, 1.0), float(Sl > Sh)));
}

kernel void smpv_SSimDownscaler_2(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr), uint2(p));
    }
}
