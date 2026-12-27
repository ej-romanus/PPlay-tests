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
float power_function(thread const float& x)
{
    float x2 = x * x;
    float x3 = x2 * x;
    float x4 = x2 * x2;
    float x5 = x2 * x3;
    return (((((11.68129634857177734375 * x5) + ((-42.469058990478515625) * x4)) + (60.282863616943359375 * x3)) + ((-41.844512939453125) * x2)) + (14.0551738739013671875 * x)) + (-1.0815219879150390625);
}

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image)
{
    float2 d = float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()));
    float tx = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + float2(0.0, -d.y)), level(0.0)).x;
    float cx = smpv_tex1.sample(smpv_tex1Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).x;
    float bx = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + float2(0.0, d.y)), level(0.0)).x;
    float ty = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + float2(0.0, -d.y)), level(0.0)).y;
    float by = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + float2(0.0, d.y)), level(0.0)).y;
    float xgrad = ((tx + cx) + cx) + bx;
    float ygrad = (-ty) + by;
    float sobel_norm = fast::clamp(sqrt((xgrad * xgrad) + (ygrad * ygrad)), 0.0, 1.0);
    float param = fast::clamp(sobel_norm, 0.0, 1.0);
    float dval = fast::clamp((power_function(param) * 1.0) + 0.0, 0.0, 1.0);
    return float4(sobel_norm, dval, 0.0, 0.0);
}

kernel void smpv_Anime4K_Upscale_Deblur_Original_x2_2(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr, gl_GlobalInvocationID, out_image), uint2(p));
    }
}
