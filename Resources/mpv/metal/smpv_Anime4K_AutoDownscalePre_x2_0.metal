// Translated from ../shaders/Anime4K_AutoDownscalePre_x2.glsl (see original for license)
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
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image)
{
    return smpv_tex0.sample(smpv_tex0Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0));
}

kernel void smpv_Anime4K_AutoDownscalePre_x2_0(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]], constant uint2& start [[buffer(4)]])
{
    gl_GlobalInvocationID.xy += start;
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, gl_GlobalInvocationID, out_image), uint2(p));
    }
}
