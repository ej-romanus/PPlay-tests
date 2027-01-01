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
float4 hook(thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, constant Dimensions& _37, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr)
{
    float low = ceil((((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) - (float2(2.0) / _37.input_size)) * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) - float2(0.0)) - float2(0.5)).x;
    float high = floor((((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(2.0) / _37.input_size)) * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) - float2(0.0)) - float2(0.5)).x;
    float W = 0.0;
    float4 avg = float4(0.0);
    float2 pos = (float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()));
    float _148;
    float4 tex;
    for (float k = low; k <= high; k += 1.0)
    {
        pos.x = (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))).x * ((k - 0.0) + 0.5);
        float rel = (pos.x - ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))).x) * _37.input_size.x;
        if (abs(rel) < 1.0)
        {
            _148 = ((((1.16600000858306884765625 * abs(rel)) + (-1.99899995326995849609375)) * abs(rel)) * abs(rel)) + 0.888666689395904541015625;
        }
        else
        {
            _148 = ((((((-0.3886666595935821533203125) * abs(rel)) + 1.99899995326995849609375) * abs(rel)) + (-3.3320000171661376953125)) * abs(rel)) + 1.77733337879180908203125;
        }
        float w = _148;
        float3 _189 = smpv_tex0.sample(smpv_tex0Smplr, pos, level(0.0)).xyz * 1.0;
        tex.x = _189.x;
        tex.y = _189.y;
        tex.z = _189.z;
        tex.w = dot(tex.xyz * tex.xyz, float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875));
        avg += (tex * w);
        W += w;
    }
    avg /= float4(W);
    return float4(avg.xyz, fast::max(abs(avg.w - dot(avg.xyz * avg.xyz, float3(0.2125999927520751953125, 0.715200006961822509765625, 0.072200000286102294921875))), 4.9999999873762135393917560577393e-07) + smpv_tex0.sample(smpv_tex0Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))), level(0.0)).w);
}

kernel void smpv_SSimSuperRes_1(constant Dimensions& _37 [[buffer(0)]], texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(gl_GlobalInvocationID, out_image, _37, smpv_tex0, smpv_tex0Smplr), uint2(p));
    }
}
