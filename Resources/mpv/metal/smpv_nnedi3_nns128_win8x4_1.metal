// Translated from ../shaders/nnedi3-nns128-win8x4.glsl (see original for license)
#pragma clang diagnostic ignored "-Wmissing-prototypes"
#pragma clang diagnostic ignored "-Wmissing-braces"

#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

template<typename T, uint Num>
struct spvUnsafeArray
{
    T elements[Num ? Num : 1];

    thread T& operator [] (size_t pos) thread
    {
        return elements[pos];
    }
    constexpr const thread T& operator [] (size_t pos) const thread
    {
        return elements[pos];
    }

    device T& operator [] (size_t pos) device
    {
        return elements[pos];
    }
    constexpr const device T& operator [] (size_t pos) const device
    {
        return elements[pos];
    }

    constexpr const constant T& operator [] (size_t pos) const constant
    {
        return elements[pos];
    }

    threadgroup T& operator [] (size_t pos) threadgroup
    {
        return elements[pos];
    }
    constexpr const threadgroup T& operator [] (size_t pos) const threadgroup
    {
        return elements[pos];
    }
};

constant uint3 gl_WorkGroupSize [[maybe_unused]] = uint3(8u, 8u, 1u);

struct Dimensions
{
    float2 input_size;
    float2 target_size;
};

constant spvUnsafeArray<float, 4> _173 = spvUnsafeArray<float, 4>({ 0.618877410888671875, -0.166011393070220947265625, 0.0597640983760356903076171875, -0.01263020001351833343505859375 });

static inline __attribute__((always_inline))
float4 hook(thread float2& smpv_at, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    float2 dir = fract((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) + smpv_at) / float2(int2(out_image.get_width(), out_image.get_height()))) * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) - float2(0.5);
    if (dir.y < 0.0)
    {
        return smpv_tex0.sample(smpv_tex0Smplr, ((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) + smpv_at) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(-dir) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))), level(0.0));
    }
    else
    {
        return smpv_tex1.sample(smpv_tex1Smplr, ((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) + smpv_at) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(-dir) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0));
    }
}

static inline __attribute__((always_inline))
float4 one(thread const int& k, thread float2& smpv_at, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr)
{
    smpv_at = float2(0.0, 1.0) * float(k);
    return hook(smpv_at, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr);
}

kernel void smpv_nnedi3_nns128_win8x4_1(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    float2 smpv_at = float2(0.0);
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (any(p >= int2(out_image.get_width(), out_image.get_height())))
    {
        return;
    }
    int param = -1;
    float4 _148 = one(param, smpv_at, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr);
    float4 a = _148;
    int param_1 = 0;
    float4 _151 = one(param_1, smpv_at, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr);
    float4 b = _151;
    float4 sum = (a + b) * 0.618877410888671875;
    for (int k = 1; k < 4; k++)
    {
        int param_2 = (-1) - k;
        float4 _182 = one(param_2, smpv_at, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr);
        int param_3 = k;
        float4 _185 = one(param_3, smpv_at, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr);
        sum += ((_182 + _185) * _173[k]);
    }
    out_image.write(mix(sum, fast::clamp(sum, fast::min(a, b), fast::max(a, b)), float4(0.800000011920928955078125)), uint2(p));
}
