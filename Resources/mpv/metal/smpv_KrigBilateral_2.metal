// Translated from ../shaders/KrigBilateral.glsl (see original for license)
#pragma clang diagnostic ignored "-Wmissing-prototypes"
#pragma clang diagnostic ignored "-Wmissing-braces"

#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

template<typename T, size_t Num>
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

static inline __attribute__((always_inline))
float4 hook(thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex1, sampler smpv_tex1Smplr, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr)
{
    float2 pos = ((((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) - float2(0.0)) - float2(0.5);
    float2 _53;
    if (false)
    {
        _53 = floor(pos);
    }
    else
    {
        _53 = round(pos);
    }
    float2 offset = pos - _53;
    pos -= offset;
    float y = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).x;
    float4 total = float4(0.0);
    spvUnsafeArray<float2, 9> coords;
    coords[0] = float2(-1.0);
    coords[1] = float2(-1.0, 0.0);
    coords[2] = float2(-1.0, 1.0);
    coords[3] = float2(0.0, -1.0);
    coords[4] = float2(0.0, 1.0);
    coords[5] = float2(1.0, -1.0);
    coords[6] = float2(1.0, 0.0);
    coords[7] = float2(1.0);
    coords[8] = float2(0.0);
    spvUnsafeArray<float4, 9> X;
    for (int i = 0; i < 9; i++)
    {
        X[i] = float4(smpv_tex2.sample(smpv_tex2Smplr, ((float2(1.0) / float2(int2(smpv_tex2.get_width(), smpv_tex2.get_height()))) * ((pos + coords[i]) + float2(0.5))), level(0.0)).xy, smpv_tex0.sample(smpv_tex0Smplr, ((float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) * ((pos + coords[i]) + float2(0.5))), level(0.0)).xy);
        float2 w = fast::clamp(float2(1.5) - abs(coords[i] - offset), float2(0.0), float2(1.0));
        total += (float4(X[i].x, powr(X[i].x, 2.0), X[i].y, 1.0) * (w.x * w.y));
    }
    float _212 = total.w;
    float4 _214 = total;
    float3 _217 = _214.xyz / float3(_212);
    total.x = _217.x;
    total.y = _217.y;
    total.z = _217.z;
    float localVar = (0.0024999999441206455230712890625 + abs(total.y - powr(total.x, 2.0))) + total.z;
    float radius = 1.0;
    float4 interp = X[8];
    float _387 = ((rsqrt(1.0 + (X[0].y / localVar)) * exp((-0.5) * ((((X[0].x - y) * (X[0].x - y)) / (localVar + X[0].y)) + dot((coords[0] - offset) / float2(radius), (coords[0] - offset) / float2(radius))))) - (rsqrt(1.0 + (X[8].y / localVar)) * exp((-0.5) * ((((X[8].x - y) * (X[8].x - y)) / (localVar + X[8].y)) + dot((coords[8] - offset) / float2(radius), (coords[8] - offset) / float2(radius)))))) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar));
    spvUnsafeArray<float, 8> b;
    b[0] = _387 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _639 = (((rsqrt(1.0 + ((X[0].y + X[0].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[0].x) * (X[0].x - X[0].x)) / ((localVar + X[0].y) + X[0].y)) + dot((coords[0] - coords[0]) / float2(radius), (coords[0] - coords[0]) / float2(radius))))) + (((X[0].x - y) * (X[0].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar));
    spvUnsafeArray<float, 36> Mx;
    Mx[0] = _639 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _887 = (((rsqrt(1.0 + ((X[0].y + X[1].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[1].x) * (X[0].x - X[1].x)) / ((localVar + X[0].y) + X[1].y)) + dot((coords[0] - coords[1]) / float2(radius), (coords[0] - coords[1]) / float2(radius))))) + (((X[0].x - y) * (X[1].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar));
    Mx[1] = _887 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _1135 = (((rsqrt(1.0 + ((X[0].y + X[2].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[2].x) * (X[0].x - X[2].x)) / ((localVar + X[0].y) + X[2].y)) + dot((coords[0] - coords[2]) / float2(radius), (coords[0] - coords[2]) / float2(radius))))) + (((X[0].x - y) * (X[2].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar));
    Mx[2] = _1135 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _1383 = (((rsqrt(1.0 + ((X[0].y + X[3].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[3].x) * (X[0].x - X[3].x)) / ((localVar + X[0].y) + X[3].y)) + dot((coords[0] - coords[3]) / float2(radius), (coords[0] - coords[3]) / float2(radius))))) + (((X[0].x - y) * (X[3].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar));
    Mx[3] = _1383 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _1631 = (((rsqrt(1.0 + ((X[0].y + X[4].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[4].x) * (X[0].x - X[4].x)) / ((localVar + X[0].y) + X[4].y)) + dot((coords[0] - coords[4]) / float2(radius), (coords[0] - coords[4]) / float2(radius))))) + (((X[0].x - y) * (X[4].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar));
    Mx[4] = _1631 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _1879 = (((rsqrt(1.0 + ((X[0].y + X[5].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[5].x) * (X[0].x - X[5].x)) / ((localVar + X[0].y) + X[5].y)) + dot((coords[0] - coords[5]) / float2(radius), (coords[0] - coords[5]) / float2(radius))))) + (((X[0].x - y) * (X[5].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar));
    Mx[5] = _1879 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _2127 = (((rsqrt(1.0 + ((X[0].y + X[6].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[6].x) * (X[0].x - X[6].x)) / ((localVar + X[0].y) + X[6].y)) + dot((coords[0] - coords[6]) / float2(radius), (coords[0] - coords[6]) / float2(radius))))) + (((X[0].x - y) * (X[6].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar));
    Mx[6] = _2127 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _2375 = (((rsqrt(1.0 + ((X[0].y + X[7].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[7].x) * (X[0].x - X[7].x)) / ((localVar + X[0].y) + X[7].y)) + dot((coords[0] - coords[7]) / float2(radius), (coords[0] - coords[7]) / float2(radius))))) + (((X[0].x - y) * (X[7].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[0].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[0].x - X[8].x) * (X[0].x - X[8].x)) / ((localVar + X[0].y) + X[8].y)) + dot((coords[0] - coords[8]) / float2(radius), (coords[0] - coords[8]) / float2(radius))))) + (((X[0].x - y) * (X[8].x - y)) / localVar));
    Mx[7] = _2375 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _2579 = ((rsqrt(1.0 + (X[1].y / localVar)) * exp((-0.5) * ((((X[1].x - y) * (X[1].x - y)) / (localVar + X[1].y)) + dot((coords[1] - offset) / float2(radius), (coords[1] - offset) / float2(radius))))) - (rsqrt(1.0 + (X[8].y / localVar)) * exp((-0.5) * ((((X[8].x - y) * (X[8].x - y)) / (localVar + X[8].y)) + dot((coords[8] - offset) / float2(radius), (coords[8] - offset) / float2(radius)))))) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar));
    b[1] = _2579 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _2827 = (((rsqrt(1.0 + ((X[1].y + X[1].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[1].x) * (X[1].x - X[1].x)) / ((localVar + X[1].y) + X[1].y)) + dot((coords[1] - coords[1]) / float2(radius), (coords[1] - coords[1]) / float2(radius))))) + (((X[1].x - y) * (X[1].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar));
    Mx[8] = _2827 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _3075 = (((rsqrt(1.0 + ((X[1].y + X[2].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[2].x) * (X[1].x - X[2].x)) / ((localVar + X[1].y) + X[2].y)) + dot((coords[1] - coords[2]) / float2(radius), (coords[1] - coords[2]) / float2(radius))))) + (((X[1].x - y) * (X[2].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar));
    Mx[9] = _3075 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _3324 = (((rsqrt(1.0 + ((X[1].y + X[3].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[3].x) * (X[1].x - X[3].x)) / ((localVar + X[1].y) + X[3].y)) + dot((coords[1] - coords[3]) / float2(radius), (coords[1] - coords[3]) / float2(radius))))) + (((X[1].x - y) * (X[3].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar));
    Mx[10] = _3324 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _3573 = (((rsqrt(1.0 + ((X[1].y + X[4].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[4].x) * (X[1].x - X[4].x)) / ((localVar + X[1].y) + X[4].y)) + dot((coords[1] - coords[4]) / float2(radius), (coords[1] - coords[4]) / float2(radius))))) + (((X[1].x - y) * (X[4].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar));
    Mx[11] = _3573 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _3822 = (((rsqrt(1.0 + ((X[1].y + X[5].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[5].x) * (X[1].x - X[5].x)) / ((localVar + X[1].y) + X[5].y)) + dot((coords[1] - coords[5]) / float2(radius), (coords[1] - coords[5]) / float2(radius))))) + (((X[1].x - y) * (X[5].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar));
    Mx[12] = _3822 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _4071 = (((rsqrt(1.0 + ((X[1].y + X[6].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[6].x) * (X[1].x - X[6].x)) / ((localVar + X[1].y) + X[6].y)) + dot((coords[1] - coords[6]) / float2(radius), (coords[1] - coords[6]) / float2(radius))))) + (((X[1].x - y) * (X[6].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar));
    Mx[13] = _4071 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _4320 = (((rsqrt(1.0 + ((X[1].y + X[7].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[7].x) * (X[1].x - X[7].x)) / ((localVar + X[1].y) + X[7].y)) + dot((coords[1] - coords[7]) / float2(radius), (coords[1] - coords[7]) / float2(radius))))) + (((X[1].x - y) * (X[7].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[1].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[1].x - X[8].x) * (X[1].x - X[8].x)) / ((localVar + X[1].y) + X[8].y)) + dot((coords[1] - coords[8]) / float2(radius), (coords[1] - coords[8]) / float2(radius))))) + (((X[1].x - y) * (X[8].x - y)) / localVar));
    Mx[14] = _4320 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _4524 = ((rsqrt(1.0 + (X[2].y / localVar)) * exp((-0.5) * ((((X[2].x - y) * (X[2].x - y)) / (localVar + X[2].y)) + dot((coords[2] - offset) / float2(radius), (coords[2] - offset) / float2(radius))))) - (rsqrt(1.0 + (X[8].y / localVar)) * exp((-0.5) * ((((X[8].x - y) * (X[8].x - y)) / (localVar + X[8].y)) + dot((coords[8] - offset) / float2(radius), (coords[8] - offset) / float2(radius)))))) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar));
    b[2] = _4524 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _4773 = (((rsqrt(1.0 + ((X[2].y + X[2].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[2].x) * (X[2].x - X[2].x)) / ((localVar + X[2].y) + X[2].y)) + dot((coords[2] - coords[2]) / float2(radius), (coords[2] - coords[2]) / float2(radius))))) + (((X[2].x - y) * (X[2].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar));
    Mx[15] = _4773 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _5022 = (((rsqrt(1.0 + ((X[2].y + X[3].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[3].x) * (X[2].x - X[3].x)) / ((localVar + X[2].y) + X[3].y)) + dot((coords[2] - coords[3]) / float2(radius), (coords[2] - coords[3]) / float2(radius))))) + (((X[2].x - y) * (X[3].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar));
    Mx[16] = _5022 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _5271 = (((rsqrt(1.0 + ((X[2].y + X[4].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[4].x) * (X[2].x - X[4].x)) / ((localVar + X[2].y) + X[4].y)) + dot((coords[2] - coords[4]) / float2(radius), (coords[2] - coords[4]) / float2(radius))))) + (((X[2].x - y) * (X[4].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar));
    Mx[17] = _5271 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _5520 = (((rsqrt(1.0 + ((X[2].y + X[5].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[5].x) * (X[2].x - X[5].x)) / ((localVar + X[2].y) + X[5].y)) + dot((coords[2] - coords[5]) / float2(radius), (coords[2] - coords[5]) / float2(radius))))) + (((X[2].x - y) * (X[5].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar));
    Mx[18] = _5520 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _5769 = (((rsqrt(1.0 + ((X[2].y + X[6].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[6].x) * (X[2].x - X[6].x)) / ((localVar + X[2].y) + X[6].y)) + dot((coords[2] - coords[6]) / float2(radius), (coords[2] - coords[6]) / float2(radius))))) + (((X[2].x - y) * (X[6].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar));
    Mx[19] = _5769 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _6018 = (((rsqrt(1.0 + ((X[2].y + X[7].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[7].x) * (X[2].x - X[7].x)) / ((localVar + X[2].y) + X[7].y)) + dot((coords[2] - coords[7]) / float2(radius), (coords[2] - coords[7]) / float2(radius))))) + (((X[2].x - y) * (X[7].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[2].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[2].x - X[8].x) * (X[2].x - X[8].x)) / ((localVar + X[2].y) + X[8].y)) + dot((coords[2] - coords[8]) / float2(radius), (coords[2] - coords[8]) / float2(radius))))) + (((X[2].x - y) * (X[8].x - y)) / localVar));
    Mx[20] = _6018 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _6222 = ((rsqrt(1.0 + (X[3].y / localVar)) * exp((-0.5) * ((((X[3].x - y) * (X[3].x - y)) / (localVar + X[3].y)) + dot((coords[3] - offset) / float2(radius), (coords[3] - offset) / float2(radius))))) - (rsqrt(1.0 + (X[8].y / localVar)) * exp((-0.5) * ((((X[8].x - y) * (X[8].x - y)) / (localVar + X[8].y)) + dot((coords[8] - offset) / float2(radius), (coords[8] - offset) / float2(radius)))))) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar));
    b[3] = _6222 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _6471 = (((rsqrt(1.0 + ((X[3].y + X[3].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[3].x) * (X[3].x - X[3].x)) / ((localVar + X[3].y) + X[3].y)) + dot((coords[3] - coords[3]) / float2(radius), (coords[3] - coords[3]) / float2(radius))))) + (((X[3].x - y) * (X[3].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar));
    Mx[21] = _6471 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _6720 = (((rsqrt(1.0 + ((X[3].y + X[4].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[4].x) * (X[3].x - X[4].x)) / ((localVar + X[3].y) + X[4].y)) + dot((coords[3] - coords[4]) / float2(radius), (coords[3] - coords[4]) / float2(radius))))) + (((X[3].x - y) * (X[4].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar));
    Mx[22] = _6720 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _6969 = (((rsqrt(1.0 + ((X[3].y + X[5].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[5].x) * (X[3].x - X[5].x)) / ((localVar + X[3].y) + X[5].y)) + dot((coords[3] - coords[5]) / float2(radius), (coords[3] - coords[5]) / float2(radius))))) + (((X[3].x - y) * (X[5].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar));
    Mx[23] = _6969 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _7218 = (((rsqrt(1.0 + ((X[3].y + X[6].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[6].x) * (X[3].x - X[6].x)) / ((localVar + X[3].y) + X[6].y)) + dot((coords[3] - coords[6]) / float2(radius), (coords[3] - coords[6]) / float2(radius))))) + (((X[3].x - y) * (X[6].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar));
    Mx[24] = _7218 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _7467 = (((rsqrt(1.0 + ((X[3].y + X[7].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[7].x) * (X[3].x - X[7].x)) / ((localVar + X[3].y) + X[7].y)) + dot((coords[3] - coords[7]) / float2(radius), (coords[3] - coords[7]) / float2(radius))))) + (((X[3].x - y) * (X[7].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[3].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[3].x - X[8].x) * (X[3].x - X[8].x)) / ((localVar + X[3].y) + X[8].y)) + dot((coords[3] - coords[8]) / float2(radius), (coords[3] - coords[8]) / float2(radius))))) + (((X[3].x - y) * (X[8].x - y)) / localVar));
    Mx[25] = _7467 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _7671 = ((rsqrt(1.0 + (X[4].y / localVar)) * exp((-0.5) * ((((X[4].x - y) * (X[4].x - y)) / (localVar + X[4].y)) + dot((coords[4] - offset) / float2(radius), (coords[4] - offset) / float2(radius))))) - (rsqrt(1.0 + (X[8].y / localVar)) * exp((-0.5) * ((((X[8].x - y) * (X[8].x - y)) / (localVar + X[8].y)) + dot((coords[8] - offset) / float2(radius), (coords[8] - offset) / float2(radius)))))) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar));
    b[4] = _7671 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _7920 = (((rsqrt(1.0 + ((X[4].y + X[4].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[4].x) * (X[4].x - X[4].x)) / ((localVar + X[4].y) + X[4].y)) + dot((coords[4] - coords[4]) / float2(radius), (coords[4] - coords[4]) / float2(radius))))) + (((X[4].x - y) * (X[4].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar));
    Mx[26] = _7920 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _8169 = (((rsqrt(1.0 + ((X[4].y + X[5].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[5].x) * (X[4].x - X[5].x)) / ((localVar + X[4].y) + X[5].y)) + dot((coords[4] - coords[5]) / float2(radius), (coords[4] - coords[5]) / float2(radius))))) + (((X[4].x - y) * (X[5].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar));
    Mx[27] = _8169 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _8418 = (((rsqrt(1.0 + ((X[4].y + X[6].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[6].x) * (X[4].x - X[6].x)) / ((localVar + X[4].y) + X[6].y)) + dot((coords[4] - coords[6]) / float2(radius), (coords[4] - coords[6]) / float2(radius))))) + (((X[4].x - y) * (X[6].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar));
    Mx[28] = _8418 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _8667 = (((rsqrt(1.0 + ((X[4].y + X[7].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[7].x) * (X[4].x - X[7].x)) / ((localVar + X[4].y) + X[7].y)) + dot((coords[4] - coords[7]) / float2(radius), (coords[4] - coords[7]) / float2(radius))))) + (((X[4].x - y) * (X[7].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[4].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[4].x - X[8].x) * (X[4].x - X[8].x)) / ((localVar + X[4].y) + X[8].y)) + dot((coords[4] - coords[8]) / float2(radius), (coords[4] - coords[8]) / float2(radius))))) + (((X[4].x - y) * (X[8].x - y)) / localVar));
    Mx[29] = _8667 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _8871 = ((rsqrt(1.0 + (X[5].y / localVar)) * exp((-0.5) * ((((X[5].x - y) * (X[5].x - y)) / (localVar + X[5].y)) + dot((coords[5] - offset) / float2(radius), (coords[5] - offset) / float2(radius))))) - (rsqrt(1.0 + (X[8].y / localVar)) * exp((-0.5) * ((((X[8].x - y) * (X[8].x - y)) / (localVar + X[8].y)) + dot((coords[8] - offset) / float2(radius), (coords[8] - offset) / float2(radius)))))) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar));
    b[5] = _8871 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _9120 = (((rsqrt(1.0 + ((X[5].y + X[5].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[5].x) * (X[5].x - X[5].x)) / ((localVar + X[5].y) + X[5].y)) + dot((coords[5] - coords[5]) / float2(radius), (coords[5] - coords[5]) / float2(radius))))) + (((X[5].x - y) * (X[5].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar));
    Mx[30] = _9120 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _9369 = (((rsqrt(1.0 + ((X[5].y + X[6].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[6].x) * (X[5].x - X[6].x)) / ((localVar + X[5].y) + X[6].y)) + dot((coords[5] - coords[6]) / float2(radius), (coords[5] - coords[6]) / float2(radius))))) + (((X[5].x - y) * (X[6].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar));
    Mx[31] = _9369 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _9618 = (((rsqrt(1.0 + ((X[5].y + X[7].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[7].x) * (X[5].x - X[7].x)) / ((localVar + X[5].y) + X[7].y)) + dot((coords[5] - coords[7]) / float2(radius), (coords[5] - coords[7]) / float2(radius))))) + (((X[5].x - y) * (X[7].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[5].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[5].x - X[8].x) * (X[5].x - X[8].x)) / ((localVar + X[5].y) + X[8].y)) + dot((coords[5] - coords[8]) / float2(radius), (coords[5] - coords[8]) / float2(radius))))) + (((X[5].x - y) * (X[8].x - y)) / localVar));
    Mx[32] = _9618 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _9822 = ((rsqrt(1.0 + (X[6].y / localVar)) * exp((-0.5) * ((((X[6].x - y) * (X[6].x - y)) / (localVar + X[6].y)) + dot((coords[6] - offset) / float2(radius), (coords[6] - offset) / float2(radius))))) - (rsqrt(1.0 + (X[8].y / localVar)) * exp((-0.5) * ((((X[8].x - y) * (X[8].x - y)) / (localVar + X[8].y)) + dot((coords[8] - offset) / float2(radius), (coords[8] - offset) / float2(radius)))))) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar));
    b[6] = _9822 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _10071 = (((rsqrt(1.0 + ((X[6].y + X[6].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[6].x) * (X[6].x - X[6].x)) / ((localVar + X[6].y) + X[6].y)) + dot((coords[6] - coords[6]) / float2(radius), (coords[6] - coords[6]) / float2(radius))))) + (((X[6].x - y) * (X[6].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar));
    Mx[33] = _10071 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _10320 = (((rsqrt(1.0 + ((X[6].y + X[7].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[7].x) * (X[6].x - X[7].x)) / ((localVar + X[6].y) + X[7].y)) + dot((coords[6] - coords[7]) / float2(radius), (coords[6] - coords[7]) / float2(radius))))) + (((X[6].x - y) * (X[7].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[6].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[6].x - X[8].x) * (X[6].x - X[8].x)) / ((localVar + X[6].y) + X[8].y)) + dot((coords[6] - coords[8]) / float2(radius), (coords[6] - coords[8]) / float2(radius))))) + (((X[6].x - y) * (X[8].x - y)) / localVar));
    Mx[34] = _10320 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _10524 = ((rsqrt(1.0 + (X[7].y / localVar)) * exp((-0.5) * ((((X[7].x - y) * (X[7].x - y)) / (localVar + X[7].y)) + dot((coords[7] - offset) / float2(radius), (coords[7] - offset) / float2(radius))))) - (rsqrt(1.0 + (X[8].y / localVar)) * exp((-0.5) * ((((X[8].x - y) * (X[8].x - y)) / (localVar + X[8].y)) + dot((coords[8] - offset) / float2(radius), (coords[8] - offset) / float2(radius)))))) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar));
    b[7] = _10524 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    float _10773 = (((rsqrt(1.0 + ((X[7].y + X[7].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[7].x) * (X[7].x - X[7].x)) / ((localVar + X[7].y) + X[7].y)) + dot((coords[7] - coords[7]) / float2(radius), (coords[7] - coords[7]) / float2(radius))))) + (((X[7].x - y) * (X[7].x - y)) / localVar)) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar))) - ((rsqrt(1.0 + ((X[7].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[7].x - X[8].x) * (X[7].x - X[8].x)) / ((localVar + X[7].y) + X[8].y)) + dot((coords[7] - coords[8]) / float2(radius), (coords[7] - coords[8]) / float2(radius))))) + (((X[7].x - y) * (X[8].x - y)) / localVar));
    Mx[35] = _10773 + ((rsqrt(1.0 + ((X[8].y + X[8].y) / localVar)) * exp((-0.5) * ((((X[8].x - X[8].x) * (X[8].x - X[8].x)) / ((localVar + X[8].y) + X[8].y)) + dot((coords[8] - coords[8]) / float2(radius), (coords[8] - coords[8]) / float2(radius))))) + (((X[8].x - y) * (X[8].x - y)) / localVar));
    b[1] -= ((b[0] * Mx[1]) / Mx[0]);
    Mx[8] -= ((Mx[1] * Mx[1]) / Mx[0]);
    Mx[9] -= ((Mx[2] * Mx[1]) / Mx[0]);
    Mx[10] -= ((Mx[3] * Mx[1]) / Mx[0]);
    Mx[11] -= ((Mx[4] * Mx[1]) / Mx[0]);
    Mx[12] -= ((Mx[5] * Mx[1]) / Mx[0]);
    Mx[13] -= ((Mx[6] * Mx[1]) / Mx[0]);
    Mx[14] -= ((Mx[7] * Mx[1]) / Mx[0]);
    b[2] -= ((b[0] * Mx[2]) / Mx[0]);
    Mx[15] -= ((Mx[2] * Mx[2]) / Mx[0]);
    Mx[16] -= ((Mx[3] * Mx[2]) / Mx[0]);
    Mx[17] -= ((Mx[4] * Mx[2]) / Mx[0]);
    Mx[18] -= ((Mx[5] * Mx[2]) / Mx[0]);
    Mx[19] -= ((Mx[6] * Mx[2]) / Mx[0]);
    Mx[20] -= ((Mx[7] * Mx[2]) / Mx[0]);
    b[3] -= ((b[0] * Mx[3]) / Mx[0]);
    Mx[21] -= ((Mx[3] * Mx[3]) / Mx[0]);
    Mx[22] -= ((Mx[4] * Mx[3]) / Mx[0]);
    Mx[23] -= ((Mx[5] * Mx[3]) / Mx[0]);
    Mx[24] -= ((Mx[6] * Mx[3]) / Mx[0]);
    Mx[25] -= ((Mx[7] * Mx[3]) / Mx[0]);
    b[4] -= ((b[0] * Mx[4]) / Mx[0]);
    Mx[26] -= ((Mx[4] * Mx[4]) / Mx[0]);
    Mx[27] -= ((Mx[5] * Mx[4]) / Mx[0]);
    Mx[28] -= ((Mx[6] * Mx[4]) / Mx[0]);
    Mx[29] -= ((Mx[7] * Mx[4]) / Mx[0]);
    b[5] -= ((b[0] * Mx[5]) / Mx[0]);
    Mx[30] -= ((Mx[5] * Mx[5]) / Mx[0]);
    Mx[31] -= ((Mx[6] * Mx[5]) / Mx[0]);
    Mx[32] -= ((Mx[7] * Mx[5]) / Mx[0]);
    b[6] -= ((b[0] * Mx[6]) / Mx[0]);
    Mx[33] -= ((Mx[6] * Mx[6]) / Mx[0]);
    Mx[34] -= ((Mx[7] * Mx[6]) / Mx[0]);
    b[7] -= ((b[0] * Mx[7]) / Mx[0]);
    Mx[35] -= ((Mx[7] * Mx[7]) / Mx[0]);
    b[2] -= ((b[1] * Mx[9]) / Mx[8]);
    Mx[15] -= ((Mx[9] * Mx[9]) / Mx[8]);
    Mx[16] -= ((Mx[10] * Mx[9]) / Mx[8]);
    Mx[17] -= ((Mx[11] * Mx[9]) / Mx[8]);
    Mx[18] -= ((Mx[12] * Mx[9]) / Mx[8]);
    Mx[19] -= ((Mx[13] * Mx[9]) / Mx[8]);
    Mx[20] -= ((Mx[14] * Mx[9]) / Mx[8]);
    b[3] -= ((b[1] * Mx[10]) / Mx[8]);
    Mx[21] -= ((Mx[10] * Mx[10]) / Mx[8]);
    Mx[22] -= ((Mx[11] * Mx[10]) / Mx[8]);
    Mx[23] -= ((Mx[12] * Mx[10]) / Mx[8]);
    Mx[24] -= ((Mx[13] * Mx[10]) / Mx[8]);
    Mx[25] -= ((Mx[14] * Mx[10]) / Mx[8]);
    b[4] -= ((b[1] * Mx[11]) / Mx[8]);
    Mx[26] -= ((Mx[11] * Mx[11]) / Mx[8]);
    Mx[27] -= ((Mx[12] * Mx[11]) / Mx[8]);
    Mx[28] -= ((Mx[13] * Mx[11]) / Mx[8]);
    Mx[29] -= ((Mx[14] * Mx[11]) / Mx[8]);
    b[5] -= ((b[1] * Mx[12]) / Mx[8]);
    Mx[30] -= ((Mx[12] * Mx[12]) / Mx[8]);
    Mx[31] -= ((Mx[13] * Mx[12]) / Mx[8]);
    Mx[32] -= ((Mx[14] * Mx[12]) / Mx[8]);
    b[6] -= ((b[1] * Mx[13]) / Mx[8]);
    Mx[33] -= ((Mx[13] * Mx[13]) / Mx[8]);
    Mx[34] -= ((Mx[14] * Mx[13]) / Mx[8]);
    b[7] -= ((b[1] * Mx[14]) / Mx[8]);
    Mx[35] -= ((Mx[14] * Mx[14]) / Mx[8]);
    b[3] -= ((b[2] * Mx[16]) / Mx[15]);
    Mx[21] -= ((Mx[16] * Mx[16]) / Mx[15]);
    Mx[22] -= ((Mx[17] * Mx[16]) / Mx[15]);
    Mx[23] -= ((Mx[18] * Mx[16]) / Mx[15]);
    Mx[24] -= ((Mx[19] * Mx[16]) / Mx[15]);
    Mx[25] -= ((Mx[20] * Mx[16]) / Mx[15]);
    b[4] -= ((b[2] * Mx[17]) / Mx[15]);
    Mx[26] -= ((Mx[17] * Mx[17]) / Mx[15]);
    Mx[27] -= ((Mx[18] * Mx[17]) / Mx[15]);
    Mx[28] -= ((Mx[19] * Mx[17]) / Mx[15]);
    Mx[29] -= ((Mx[20] * Mx[17]) / Mx[15]);
    b[5] -= ((b[2] * Mx[18]) / Mx[15]);
    Mx[30] -= ((Mx[18] * Mx[18]) / Mx[15]);
    Mx[31] -= ((Mx[19] * Mx[18]) / Mx[15]);
    Mx[32] -= ((Mx[20] * Mx[18]) / Mx[15]);
    b[6] -= ((b[2] * Mx[19]) / Mx[15]);
    Mx[33] -= ((Mx[19] * Mx[19]) / Mx[15]);
    Mx[34] -= ((Mx[20] * Mx[19]) / Mx[15]);
    b[7] -= ((b[2] * Mx[20]) / Mx[15]);
    Mx[35] -= ((Mx[20] * Mx[20]) / Mx[15]);
    b[4] -= ((b[3] * Mx[22]) / Mx[21]);
    Mx[26] -= ((Mx[22] * Mx[22]) / Mx[21]);
    Mx[27] -= ((Mx[23] * Mx[22]) / Mx[21]);
    Mx[28] -= ((Mx[24] * Mx[22]) / Mx[21]);
    Mx[29] -= ((Mx[25] * Mx[22]) / Mx[21]);
    b[5] -= ((b[3] * Mx[23]) / Mx[21]);
    Mx[30] -= ((Mx[23] * Mx[23]) / Mx[21]);
    Mx[31] -= ((Mx[24] * Mx[23]) / Mx[21]);
    Mx[32] -= ((Mx[25] * Mx[23]) / Mx[21]);
    b[6] -= ((b[3] * Mx[24]) / Mx[21]);
    Mx[33] -= ((Mx[24] * Mx[24]) / Mx[21]);
    Mx[34] -= ((Mx[25] * Mx[24]) / Mx[21]);
    b[7] -= ((b[3] * Mx[25]) / Mx[21]);
    Mx[35] -= ((Mx[25] * Mx[25]) / Mx[21]);
    b[5] -= ((b[4] * Mx[27]) / Mx[26]);
    Mx[30] -= ((Mx[27] * Mx[27]) / Mx[26]);
    Mx[31] -= ((Mx[28] * Mx[27]) / Mx[26]);
    Mx[32] -= ((Mx[29] * Mx[27]) / Mx[26]);
    b[6] -= ((b[4] * Mx[28]) / Mx[26]);
    Mx[33] -= ((Mx[28] * Mx[28]) / Mx[26]);
    Mx[34] -= ((Mx[29] * Mx[28]) / Mx[26]);
    b[7] -= ((b[4] * Mx[29]) / Mx[26]);
    Mx[35] -= ((Mx[29] * Mx[29]) / Mx[26]);
    b[6] -= ((b[5] * Mx[31]) / Mx[30]);
    Mx[33] -= ((Mx[31] * Mx[31]) / Mx[30]);
    Mx[34] -= ((Mx[32] * Mx[31]) / Mx[30]);
    b[7] -= ((b[5] * Mx[32]) / Mx[30]);
    Mx[35] -= ((Mx[32] * Mx[32]) / Mx[30]);
    b[7] -= ((b[6] * Mx[34]) / Mx[33]);
    Mx[35] -= ((Mx[34] * Mx[34]) / Mx[33]);
    for (int i_1 = 0; i_1 < 8; i_1++)
    {
        if (i_1 > 6)
        {
            int _12194 = 7 - i_1;
            b[_12194] -= (Mx[((min((7 - i_1), 1) * 8) + max((7 - i_1), 1)) - ((min((7 - i_1), 1) * (min((7 - i_1), 1) + 1)) / 2)] * b[1]);
        }
        if (i_1 > 5)
        {
            int _12227 = 7 - i_1;
            b[_12227] -= (Mx[((min((7 - i_1), 2) * 8) + max((7 - i_1), 2)) - ((min((7 - i_1), 2) * (min((7 - i_1), 2) + 1)) / 2)] * b[2]);
        }
        if (i_1 > 4)
        {
            int _12260 = 7 - i_1;
            b[_12260] -= (Mx[((min((7 - i_1), 3) * 8) + max((7 - i_1), 3)) - ((min((7 - i_1), 3) * (min((7 - i_1), 3) + 1)) / 2)] * b[3]);
        }
        if (i_1 > 3)
        {
            int _12293 = 7 - i_1;
            b[_12293] -= (Mx[((min((7 - i_1), 4) * 8) + max((7 - i_1), 4)) - ((min((7 - i_1), 4) * (min((7 - i_1), 4) + 1)) / 2)] * b[4]);
        }
        if (i_1 > 2)
        {
            int _12326 = 7 - i_1;
            b[_12326] -= (Mx[((min((7 - i_1), 5) * 8) + max((7 - i_1), 5)) - ((min((7 - i_1), 5) * (min((7 - i_1), 5) + 1)) / 2)] * b[5]);
        }
        if (i_1 > 1)
        {
            int _12359 = 7 - i_1;
            b[_12359] -= (Mx[((min((7 - i_1), 6) * 8) + max((7 - i_1), 6)) - ((min((7 - i_1), 6) * (min((7 - i_1), 6) + 1)) / 2)] * b[6]);
        }
        if (i_1 > 0)
        {
            int _12392 = 7 - i_1;
            b[_12392] -= (Mx[((min((7 - i_1), 7) * 8) + max((7 - i_1), 7)) - ((min((7 - i_1), 7) * (min((7 - i_1), 7) + 1)) / 2)] * b[7]);
        }
        int _12421 = 7 - i_1;
        b[_12421] /= Mx[((min((7 - i_1), (7 - i_1)) * 8) + max((7 - i_1), (7 - i_1))) - ((min((7 - i_1), (7 - i_1)) * (min((7 - i_1), (7 - i_1)) + 1)) / 2)];
        interp += ((X[7 - i_1] - X[8]) * b[7 - i_1]);
    }
    return interp.zwxx;
}

kernel void smpv_KrigBilateral_2(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float> smpv_tex2 [[texture(2)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], sampler smpv_tex2Smplr [[sampler(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex1, smpv_tex1Smplr, smpv_tex2, smpv_tex2Smplr), uint2(p));
    }
}
