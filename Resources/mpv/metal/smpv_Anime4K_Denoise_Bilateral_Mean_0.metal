// Translated from ../shaders/Anime4K_Denoise_Bilateral_Mean.glsl (see original for license)
#pragma clang diagnostic ignored "-Wmissing-prototypes"

#include <metal_stdlib>
#include <simd/simd.h>

using namespace metal;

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

static inline __attribute__((always_inline))
float4 gaussian_vec(thread const float4& x, thread const float4& s, thread const float4& m)
{
    float4 scaled = (x - m) / s;
    return exp((scaled * (-0.5)) * scaled);
}

static inline __attribute__((always_inline))
float gaussian(thread const float& x, thread const float& s, thread const float& m)
{
    float scaled = (x - m) / s;
    return exp(((-0.5) * scaled) * scaled);
}

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image)
{
    float4 sum = float4(0.0);
    float4 n = float4(0.0);
    float4 vc = smpv_tex0.sample(smpv_tex0Smplr, ((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))), level(0.0));
    float4 is = powr(vc + float4(9.9999997473787516355514526367188e-05), float4(1.0)) * 0.100000001490116119384765625;
    float ss = 1.0;
    for (int i = 0; i < 25; i++)
    {
        float2 ipos = float2(float(spvSMod(i, 5) - 2), float((i / 5) - 2));
        float4 v = smpv_tex0.sample(smpv_tex0Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (ipos * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))))), level(0.0));
        float4 param = v;
        float4 param_1 = is;
        float4 param_2 = vc;
        float param_3 = length(ipos);
        float param_4 = ss;
        float param_5 = 0.0;
        float4 d = gaussian_vec(param, param_1, param_2) * gaussian(param_3, param_4, param_5);
        sum += (d * v);
        n += d;
    }
    return sum / n;
}

kernel void smpv_Anime4K_Denoise_Bilateral_Mean_0(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex0, smpv_tex0Smplr, gl_GlobalInvocationID, out_image), uint2(p));
    }
}
