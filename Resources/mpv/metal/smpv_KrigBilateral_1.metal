// Translated from ../shaders/KrigBilateral.glsl (see original for license)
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
float4 hook(thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float low = ceil((((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) - ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * 0.5)) * float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))) - ((float2(-0.0) * float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))) - float2(0.5)).x;
    float high = floor((((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * 0.5)) * float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))) - ((float2(-0.0) * float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))) - float2(0.5)).x;
    float W = 0.0;
    float4 avg = float4(0.0);
    float2 pos = (float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()));
    for (float k = low; k <= high; k += 1.0)
    {
        pos.x = (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))).x * ((k - ((float2(-0.0) * float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())))).x) + 0.5);
        float rel = (pos.x - ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))).x) * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())).x;
        float w = 1.0 - abs(rel);
        float4 y = smpv_tex1.sample(smpv_tex1Smplr, pos, level(0.0)).xxxx * 1.0;
        y.y *= y.y;
        avg += (y * w);
        W += w;
    }
    avg /= float4(W);
    avg.y = abs(avg.y - powr(avg.x, 2.0)) + smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).y;
    return avg;
}

kernel void smpv_KrigBilateral_1(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr), uint2(p));
    }
}
