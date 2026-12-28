// Translated from ../shaders/SSimSuperRes.glsl (see original for license)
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
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr, texture2d<float> smpv_tex3, sampler smpv_tex3Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float4 c0 = smpv_tex0.sample(smpv_tex0Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))), level(0.0));
    float2 pos = (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * float2(int2(smpv_tex2.get_width(), smpv_tex2.get_height()))) - float2(0.5);
    float2 _75;
    if (false)
    {
        _75 = floor(pos);
    }
    else
    {
        _75 = round(pos);
    }
    float2 offset = pos - _75;
    pos -= offset;
    float2 mVar = float2(0.0);
    for (int X = -1; X <= 1; X++)
    {
        for (int Y = -1; Y <= 1; Y++)
        {
            float2 w = fast::clamp(float2(1.5) - abs(float2(float(X), float(Y))), float2(0.0), float2(1.0));
            mVar += (float2(smpv_tex2.sample(smpv_tex2Smplr, ((float2(1.0) / float2(int2(smpv_tex2.get_width(), smpv_tex2.get_height()))) * ((pos + float2(float(X), float(Y))) + float2(0.5))), level(0.0)).w, 1.0) * (w.x * w.y));
        }
    }
    mVar.x /= mVar.y;
    float weightSum = 0.0;
    float3 diff = float3(0.0);
    for (int X_1 = -1; X_1 <= 1; X_1++)
    {
        for (int Y_1 = -1; Y_1 <= 1; Y_1++)
        {
            float R = (-1.5) * sqrt(smpv_tex3.sample(smpv_tex3Smplr, ((float2(1.0) / float2(int2(smpv_tex3.get_width(), smpv_tex3.get_height()))) * ((pos + float2(float(X_1), float(Y_1))) + float2(0.5))), level(0.0)).x / (smpv_tex3.sample(smpv_tex3Smplr, ((float2(1.0) / float2(int2(smpv_tex3.get_width(), smpv_tex3.get_height()))) * ((pos + float2(float(X_1), float(Y_1))) + float2(0.5))), level(0.0)).y + mVar.x));
            float2 krnl = cos(((float2(float(X_1), float(Y_1)) - offset) * 3.1415927410125732421875) / float2(3.0));
            float weight = (krnl.x * krnl.y) / (dot((c0.xyz - smpv_tex2.sample(smpv_tex2Smplr, ((float2(1.0) / float2(int2(smpv_tex2.get_width(), smpv_tex2.get_height()))) * ((pos + float2(float(X_1), float(Y_1))) + float2(0.5))), level(0.0)).xyz) * (c0.xyz - smpv_tex2.sample(smpv_tex2Smplr, ((float2(1.0) / float2(int2(smpv_tex2.get_width(), smpv_tex2.get_height()))) * ((pos + float2(float(X_1), float(Y_1))) + float2(0.5))), level(0.0)).xyz), float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875)) + smpv_tex2.sample(smpv_tex2Smplr, ((float2(1.0) / float2(int2(smpv_tex2.get_width(), smpv_tex2.get_height()))) * ((pos + float2(float(X_1), float(Y_1))) + float2(0.5))), level(0.0)).w);
            diff += (((smpv_tex1.sample(smpv_tex1Smplr, ((float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))) * (((pos + float2(0.0)) + float2(float(X_1), float(Y_1))) + float2(0.5))), level(0.0)).xyz + (smpv_tex2.sample(smpv_tex2Smplr, ((float2(1.0) / float2(int2(smpv_tex2.get_width(), smpv_tex2.get_height()))) * ((pos + float2(float(X_1), float(Y_1))) + float2(0.5))), level(0.0)).xyz * R)) + (c0.xyz * ((-1.0) - R))) * weight);
            weightSum += weight;
        }
    }
    diff /= float3(weightSum);
    float4 _379 = c0;
    float3 _382 = _379.xyz + diff;
    c0.x = _382.x;
    c0.y = _382.y;
    c0.z = _382.z;
    return c0;
}

kernel void smpv_SSimSuperRes_3(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float> smpv_tex2 [[texture(2)]], texture2d<float> smpv_tex3 [[texture(3)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], sampler smpv_tex2Smplr [[sampler(2)]], sampler smpv_tex3Smplr [[sampler(3)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, gl_GlobalInvocationID, out_image, smpv_tex2, smpv_tex2Smplr, smpv_tex3, smpv_tex3Smplr, smpv_tex1, smpv_tex1Smplr), uint2(p));
    }
}
