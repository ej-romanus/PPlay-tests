// Translated from ../shaders/CfL_Prediction.glsl (see original for license)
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

constant spvUnsafeArray<float2, 4> _143 = spvUnsafeArray<float2, 4>({ float2(0.0), float2(2.0, 0.0), float2(0.0, 2.0), float2(2.0) });
constant spvUnsafeArray<int, 16> _416 = spvUnsafeArray<int, 16>({ -1, 0, 1, 2, -1, 0, 1, 2, -1, 0, 1, 2, -1, 0, 1, 2 });
constant spvUnsafeArray<int, 16> _423 = spvUnsafeArray<int, 16>({ -1, -1, -1, -1, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2 });
constant spvUnsafeArray<int, 4> _482 = spvUnsafeArray<int, 4>({ 5, 6, 9, 10 });
constant spvUnsafeArray<int, 4> _492 = spvUnsafeArray<int, 4>({ 1, 2, 13, 14 });
constant spvUnsafeArray<int, 4> _501 = spvUnsafeArray<int, 4>({ 4, 7, 8, 11 });
constant spvUnsafeArray<int, 12> _572 = spvUnsafeArray<int, 12>({ 1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14 });
constant spvUnsafeArray<int, 8> _731 = spvUnsafeArray<int, 8>({ 1, 2, 5, 6, 9, 10, 13, 14 });
constant spvUnsafeArray<int, 8> _744 = spvUnsafeArray<int, 8>({ 4, 5, 6, 7, 8, 9, 10, 11 });

static inline __attribute__((always_inline))
float comp_wd(thread const float2& v)
{
    float d = fast::min(length(v), 2.0);
    float d2 = d * d;
    float d3 = d2 * d;
    if (d < 1.0)
    {
        return ((1.25 * d3) - (2.25 * d2)) + 1.0;
    }
    else
    {
        return ((((-0.75) * d3) + (3.75 * d2)) - (6.0 * d)) + 3.0;
    }
}

static inline __attribute__((always_inline))
float4 hook(texture2d<float> smpv_tex1, sampler smpv_tex1Smplr, thread uint3& gl_GlobalInvocationID, texture2d<float, access::write> out_image, texture2d<float> smpv_tex0, sampler smpv_tex0Smplr, texture2d<float> smpv_tex2, sampler smpv_tex2Smplr)
{
    float ar_strength = 0.800000011920928955078125;
    float2 mix_coeff = float2(0.800000011920928955078125);
    float2 corr_exponent = float2(4.0);
    float4 output_pix = float4(0.0, 0.0, 0.0, 1.0);
    float luma_zero = smpv_tex1.sample(smpv_tex1Smplr, (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) + (float2(0.0) * (float2(1.0) / float2(int2(smpv_tex1.get_width(), smpv_tex1.get_height()))))), level(0.0)).x;
    float2 pp = (((float2(gl_GlobalInvocationID.xy) + float2(0.5)) / float2(int2(out_image.get_width(), out_image.get_height()))) * float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height()))) - float2(0.5);
    float2 fp = floor(pp);
    pp -= fp;
    spvUnsafeArray<float4, 4> luma_quads;
    spvUnsafeArray<spvUnsafeArray<float4, 2>, 4> chroma_quads;
    for (int i = 0; i < 4; i++)
    {
        luma_quads[i] = smpv_tex2.gather(smpv_tex2Smplr, ((fp + _143[i]) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())))), int2(0), component::x);
        chroma_quads[i][0] = smpv_tex0.gather(smpv_tex0Smplr, ((fp + _143[i]) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())))), int2(0), component::x);
        chroma_quads[i][1] = smpv_tex0.gather(smpv_tex0Smplr, ((fp + _143[i]) * (float2(1.0) / float2(int2(smpv_tex0.get_width(), smpv_tex0.get_height())))), int2(0), component::y);
    }
    spvUnsafeArray<float2, 16> chroma_pixels;
    chroma_pixels[0] = float2(chroma_quads[0][0].w, chroma_quads[0][1].w);
    chroma_pixels[1] = float2(chroma_quads[0][0].z, chroma_quads[0][1].z);
    chroma_pixels[2] = float2(chroma_quads[1][0].w, chroma_quads[1][1].w);
    chroma_pixels[3] = float2(chroma_quads[1][0].z, chroma_quads[1][1].z);
    chroma_pixels[4] = float2(chroma_quads[0][0].x, chroma_quads[0][1].x);
    chroma_pixels[5] = float2(chroma_quads[0][0].y, chroma_quads[0][1].y);
    chroma_pixels[6] = float2(chroma_quads[1][0].x, chroma_quads[1][1].x);
    chroma_pixels[7] = float2(chroma_quads[1][0].y, chroma_quads[1][1].y);
    chroma_pixels[8] = float2(chroma_quads[2][0].w, chroma_quads[2][1].w);
    chroma_pixels[9] = float2(chroma_quads[2][0].z, chroma_quads[2][1].z);
    chroma_pixels[10] = float2(chroma_quads[3][0].w, chroma_quads[3][1].w);
    chroma_pixels[11] = float2(chroma_quads[3][0].z, chroma_quads[3][1].z);
    chroma_pixels[12] = float2(chroma_quads[2][0].x, chroma_quads[2][1].x);
    chroma_pixels[13] = float2(chroma_quads[2][0].y, chroma_quads[2][1].y);
    chroma_pixels[14] = float2(chroma_quads[3][0].x, chroma_quads[3][1].x);
    chroma_pixels[15] = float2(chroma_quads[3][0].y, chroma_quads[3][1].y);
    spvUnsafeArray<float, 16> luma_pixels;
    luma_pixels[0] = luma_quads[0].w;
    luma_pixels[1] = luma_quads[0].z;
    luma_pixels[2] = luma_quads[1].w;
    luma_pixels[3] = luma_quads[1].z;
    luma_pixels[4] = luma_quads[0].x;
    luma_pixels[5] = luma_quads[0].y;
    luma_pixels[6] = luma_quads[1].x;
    luma_pixels[7] = luma_quads[1].y;
    luma_pixels[8] = luma_quads[2].w;
    luma_pixels[9] = luma_quads[2].z;
    luma_pixels[10] = luma_quads[3].w;
    luma_pixels[11] = luma_quads[3].z;
    luma_pixels[12] = luma_quads[2].x;
    luma_pixels[13] = luma_quads[2].y;
    luma_pixels[14] = luma_quads[3].x;
    luma_pixels[15] = luma_quads[3].y;
    float wt = 0.0;
    float2 ct = float2(0.0);
    float2 chroma_min = fast::min(fast::min(fast::min(chroma_pixels[5], chroma_pixels[6]), chroma_pixels[9]), chroma_pixels[10]);
    float2 chroma_max = fast::max(fast::max(fast::max(chroma_pixels[5], chroma_pixels[6]), chroma_pixels[9]), chroma_pixels[10]);
    spvUnsafeArray<float, 16> wd;
    for (int i_1 = 0; i_1 < 16; i_1++)
    {
        float2 param = float2(float(_416[i_1]), float(_423[i_1])) - pp;
        wd[i_1] = comp_wd(param);
        wt += wd[i_1];
        ct += (chroma_pixels[i_1] * wd[i_1]);
    }
    float2 chroma_spatial = ct / float2(wt);
    chroma_spatial = fast::clamp(mix(chroma_spatial, fast::clamp(chroma_spatial, chroma_min, chroma_max), float2(ar_strength)), float2(0.0), float2(1.0));
    float luma_sum_4 = 0.0;
    float luma_sum_4y = 0.0;
    float luma_sum_4x = 0.0;
    float2 chroma_sum_4 = float2(0.0);
    float2 chroma_sum_4y = float2(0.0);
    float2 chroma_sum_4x = float2(0.0);
    for (int i_2 = 0; i_2 < 4; i_2++)
    {
        luma_sum_4 += luma_pixels[_482[i_2]];
        luma_sum_4y += luma_pixels[_492[i_2]];
        luma_sum_4x += luma_pixels[_501[i_2]];
        chroma_sum_4 += chroma_pixels[_482[i_2]];
        chroma_sum_4y += chroma_pixels[_492[i_2]];
        chroma_sum_4x += chroma_pixels[_501[i_2]];
    }
    float luma_avg_12 = ((luma_sum_4 + luma_sum_4y) + luma_sum_4x) / 12.0;
    float luma_min_12 = luma_pixels[1];
    float luma_max_12 = luma_pixels[1];
    float luma_var_12 = 0.0;
    float2 chroma_avg_12 = ((chroma_sum_4 + chroma_sum_4y) + chroma_sum_4x) / float2(12.0);
    float2 chroma_var_12 = float2(0.0);
    float2 luma_chroma_cov_12 = float2(0.0);
    for (int i_3 = 0; i_3 < 12; i_3++)
    {
        luma_min_12 = fast::min(luma_min_12, luma_pixels[_572[i_3]]);
        luma_max_12 = fast::max(luma_max_12, luma_pixels[_572[i_3]]);
        luma_var_12 += powr(luma_pixels[_572[i_3]] - luma_avg_12, 2.0);
        chroma_var_12 += powr(chroma_pixels[_572[i_3]] - chroma_avg_12, float2(2.0));
        luma_chroma_cov_12 += ((chroma_pixels[_572[i_3]] - chroma_avg_12) * (luma_pixels[_572[i_3]] - luma_avg_12));
    }
    float2 corr = fast::clamp(abs(luma_chroma_cov_12 / fast::max(sqrt(chroma_var_12 * luma_var_12), float2(9.9999999747524270787835121154785e-07))), float2(0.0), float2(1.0));
    mix_coeff = powr(corr, corr_exponent) * mix_coeff;
    float luma_range_12 = fast::max(luma_max_12 - luma_min_12, 9.9999999747524270787835121154785e-07);
    float extrapolation = fast::max(fast::max(luma_zero - luma_max_12, luma_min_12 - luma_zero), 0.0) / luma_range_12;
    mix_coeff *= fast::clamp((8.0 - extrapolation) / 4.0, 0.0, 1.0);
    float2 alpha_12 = luma_chroma_cov_12 / float2(fast::max(luma_var_12, 9.9999999747524270787835121154785e-07));
    float2 beta_12 = chroma_avg_12 - (alpha_12 * luma_avg_12);
    float2 chroma_pred_12 = fast::clamp((alpha_12 * luma_zero) + beta_12, float2(0.0), float2(1.0));
    float luma_avg_8y = (luma_sum_4 + luma_sum_4y) / 8.0;
    float luma_avg_8x = (luma_sum_4 + luma_sum_4x) / 8.0;
    float luma_var_8y = 0.0;
    float luma_var_8x = 0.0;
    float2 chroma_avg_8y = (chroma_sum_4 + chroma_sum_4y) / float2(8.0);
    float2 chroma_avg_8x = (chroma_sum_4 + chroma_sum_4x) / float2(8.0);
    float2 luma_chroma_cov_8y = float2(0.0);
    float2 luma_chroma_cov_8x = float2(0.0);
    for (int i_4 = 0; i_4 < 8; i_4++)
    {
        luma_var_8y += powr(luma_pixels[_731[i_4]] - luma_avg_8y, 2.0);
        luma_var_8x += powr(luma_pixels[_744[i_4]] - luma_avg_8x, 2.0);
        luma_chroma_cov_8y += ((chroma_pixels[_731[i_4]] - chroma_avg_8y) * (luma_pixels[_731[i_4]] - luma_avg_8y));
        luma_chroma_cov_8x += ((chroma_pixels[_744[i_4]] - chroma_avg_8x) * (luma_pixels[_744[i_4]] - luma_avg_8x));
    }
    float2 alpha_8y = luma_chroma_cov_8y / float2(fast::max(luma_var_8y, 9.9999999747524270787835121154785e-07));
    float2 alpha_8x = luma_chroma_cov_8x / float2(fast::max(luma_var_8x, 9.9999999747524270787835121154785e-07));
    float2 beta_8y = chroma_avg_8y - (alpha_8y * luma_avg_8y);
    float2 beta_8x = chroma_avg_8x - (alpha_8x * luma_avg_8x);
    float2 chroma_pred_8y = fast::clamp((alpha_8y * luma_zero) + beta_8y, float2(0.0), float2(1.0));
    float2 chroma_pred_8x = fast::clamp((alpha_8x * luma_zero) + beta_8x, float2(0.0), float2(1.0));
    float2 chroma_pred_8 = mix(chroma_pred_8y, chroma_pred_8x, float2(0.5));
    float2 _849 = mix(chroma_spatial, mix(chroma_pred_12, chroma_pred_8, float2(0.5)), mix_coeff);
    output_pix.x = _849.x;
    output_pix.y = _849.y;
    float4 _854 = output_pix;
    float2 _858 = fast::clamp(_854.xy, float2(0.0), float2(1.0));
    output_pix.x = _858.x;
    output_pix.y = _858.y;
    return output_pix;
}

kernel void smpv_CfL_Prediction_2(texture2d<float> smpv_tex0 [[texture(0)]], texture2d<float> smpv_tex1 [[texture(1)]], texture2d<float> smpv_tex2 [[texture(2)]], texture2d<float, access::write> out_image [[texture(16)]], sampler smpv_tex0Smplr [[sampler(0)]], sampler smpv_tex1Smplr [[sampler(1)]], sampler smpv_tex2Smplr [[sampler(2)]], uint3 gl_GlobalInvocationID [[thread_position_in_grid]])
{
    int2 p = int2(gl_GlobalInvocationID.xy);
    if (all(p < int2(out_image.get_width(), out_image.get_height())))
    {
        out_image.write(hook(smpv_tex1, smpv_tex1Smplr, gl_GlobalInvocationID, out_image, smpv_tex0, smpv_tex0Smplr, smpv_tex2, smpv_tex2Smplr), uint2(p));
    }
}
