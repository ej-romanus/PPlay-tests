// Translated from ../shaders/SSimSuperRes.glsl (see original for license)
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
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, constant Dimensions& _50, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float3 meanL = smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * (((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _50.input_size) + float2(0.0)) + float2(0.0))), level(0.0)).xyz;
    float3 meanH = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).xyz;
    for (int X = -1; X <= 1; X += 2)
    {
        meanL += ((smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * (((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _50.input_size) + float2(0.0)) + float2(float(X), 0.0))), level(0.0)).xyz * 1.0) / float3(4.0));
        meanH += ((smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(float(X), 0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).xyz * 1.0) / float3(4.0));
    }
    for (int Y = -1; Y <= 1; Y += 2)
    {
        meanL += ((smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * (((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _50.input_size) + float2(0.0)) + float2(0.0, float(Y)))), level(0.0)).xyz * 1.0) / float3(4.0));
        meanH += ((smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0, float(Y)) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).xyz * 1.0) / float3(4.0));
    }
    meanL /= float3(2.0);
    meanH /= float3(2.0);
    float2 var = float2(dot((smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * (((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _50.input_size) + float2(0.0)) + float2(0.0))), level(0.0)).xyz - meanL) * (smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * (((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _50.input_size) + float2(0.0)) + float2(0.0))), level(0.0)).xyz - meanL), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875)), dot((smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).xyz - meanH) * (smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).xyz - meanH), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875)));
    for (int X_1 = -1; X_1 <= 1; X_1 += 2)
    {
        float2 _452 = float2(dot((smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * (((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _50.input_size) + float2(0.0)) + float2(float(X_1), 0.0))), level(0.0)).xyz - meanL) * (smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * (((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _50.input_size) + float2(0.0)) + float2(float(X_1), 0.0))), level(0.0)).xyz - meanL), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875)), dot((smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(float(X_1), 0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).xyz - meanH) * (smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(float(X_1), 0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).xyz - meanH), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875))) * 1.0;
        var += (_452 / float2(4.0));
    }
    for (int Y_1 = -1; Y_1 <= 1; Y_1 += 2)
    {
        float2 _576 = float2(dot((smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * (((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _50.input_size) + float2(0.0)) + float2(0.0, float(Y_1)))), level(0.0)).xyz - meanL) * (smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * (((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * _50.input_size) + float2(0.0)) + float2(0.0, float(Y_1)))), level(0.0)).xyz - meanL), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875)), dot((smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0, float(Y_1)) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).xyz - meanH) * (smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0, float(Y_1)) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).xyz - meanH), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875))) * 1.0;
        var += (_576 / float2(4.0));
    }
    return float4(fast::max(var / float2(2.0), float2(9.9999999747524270787835121154785e-07)), 0.0, 0.0);
}

kernel void smpv_SSimSuperRes_2(constant Dimensions& _50 [[buffer(0)]], texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, gl_GlobalInvocationID, out_image, _50, smpv_tex1, smpv_tex1Smplr), uint2(p));
    }
}
