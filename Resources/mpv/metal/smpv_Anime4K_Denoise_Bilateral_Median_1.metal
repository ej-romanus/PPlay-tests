// Translated from ../shaders/Anime4K_Denoise_Bilateral_Median.glsl (see original for license)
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

// Implementation of signed integer mod accurate to SPIR-V specification
template<typename Tx, typename Ty>
inline Tx spvSMod(Tx x, Ty y)
{
    Tx remainder = x - y * (x / y);
    return select(Tx(remainder + y), remainder, remainder == 0 || (x >= 0) == (y >= 0));
}

constant uint3 gl_WorkGroupSize [[maybe_unused]] = uint3(8u, 8u, 1u);

struct Dimensions
{
    float2 input_size;
    float2 target_size;
};

constant float4 _124 = {};

static inline __attribute__((always_inline))
float gaussian(thread const float& x, thread const float& s, thread const float& m)
{
    float scaled = (x - m) / s;
    return exp(((-0.5) * scaled) * scaled);
}

static inline __attribute__((always_inline))
float4 getMedian(thread const spvUnsafeArray<float4, 9>& v, thread const spvUnsafeArray<float, 9>& w, thread const float& n)
{
    for (int i = 0; i < 9; i++)
    {
        float w_above = 0.0;
        float w_below = 0.0;
        for (int j = 0; j < 9; j++)
        {
            if (v[j].x > v[i].x)
            {
                w_above += w[j];
            }
            else
            {
                if (v[j].x < v[i].x)
                {
                    w_below += w[j];
                }
            }
        }
        bool _107 = ((n - w_above) / n) >= 0.5;
        bool _114;
        if (_107)
        {
            _114 = (w_below / n) <= 0.5;
        }
        else
        {
            _114 = _107;
        }
        if (_114)
        {
            return v[i];
        }
    }
}

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex1, sampler smpv_tex1Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr)
{
    float n = 0.0;
    float vc = smpv_tex1.sample(smpv_tex1Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0)).x;
    float is = powr(vc + 9.9999997473787516355514526367188e-05, 1.0) * 0.100000001490116119384765625;
    float ss = 1.0;
    spvUnsafeArray<float4, 9> histogram_v;
    spvUnsafeArray<float, 9> histogram_l;
    spvUnsafeArray<float, 9> histogram_w;
    for (int i = 0; i < 9; i++)
    {
        float2 ipos = float2(float(spvSMod(i, 3) - 1), float((i / 3) - 1));
        histogram_v[i] = smpv_tex0.sample(smpv_tex0Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (ipos * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))), level(0.0));
        histogram_l[i] = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (ipos * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).x;
        float param = histogram_l[i];
        float param_1 = is;
        float param_2 = vc;
        float param_3 = length(ipos);
        float param_4 = ss;
        float param_5 = 0.0;
        histogram_w[i] = gaussian(param, param_1, param_2) * gaussian(param_3, param_4, param_5);
        n += histogram_w[i];
    }
    if (false)
    {
        n = 0.0;
        spvUnsafeArray<float, 9> histogram_wn;
        for (int i_1 = 0; i_1 < 9; i_1++)
        {
            histogram_wn[i_1] = 0.0;
        }
        for (int i_2 = 0; i_2 < 9; i_2++)
        {
            float param_6 = 0.0;
            float param_7 = 0.0;
            float param_8 = 0.0;
            histogram_wn[i_2] += (gaussian(param_6, param_7, param_8) * histogram_w[i_2]);
            int _294 = i_2 + 1;
            for (int j = _294; j < 9; j++)
            {
                float param_9 = histogram_l[j];
                float param_10 = 0.0;
                float param_11 = histogram_l[i_2];
                float d = gaussian(param_9, param_10, param_11);
                histogram_wn[j] += (d * histogram_w[i_2]);
                histogram_wn[i_2] += (d * histogram_w[j]);
            }
            n += histogram_wn[i_2];
        }
        spvUnsafeArray<float4, 9> param_12 = histogram_v;
        spvUnsafeArray<float, 9> param_13 = histogram_wn;
        float param_14 = n;
        return getMedian(param_12, param_13, param_14);
    }
    spvUnsafeArray<float4, 9> param_15 = histogram_v;
    spvUnsafeArray<float, 9> param_16 = histogram_w;
    float param_17 = n;
    return getMedian(param_15, param_16, param_17);
}

kernel void smpv_Anime4K_Denoise_Bilateral_Median_1(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex1, smpv_tex1Smplr, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr), uint2(p));
    }
}
