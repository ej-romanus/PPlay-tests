#pragma once
// Pure C++17 core for extracting matched SDR (BT.709) and HDR10 (BT.2020 PQ -> Display P3 PQ) frame pairs,
// matching the exact maths and .npz output schema of PPlay's frames.py script. No platform or FFmpeg headers.

#include <algorithm>
#include <array>
#include <cctype>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <functional>
#include <map>
#include <numeric>
#include <set>
#include <string>
#include <thread>
#include <vector>

namespace hdrframes {

constexpr int kW = 128;
constexpr int kH = 64;
constexpr int kMost = 240;
constexpr int kSigW = 32;
constexpr int kSigH = 16;
constexpr int kSigLen = kSigW * kSigH;
constexpr int kEdgeW = 320;
constexpr int kEdgeH = 180;

// Exact inverse of P3_TO_2020 = [[0.753833, 0.198597, 0.047570],
//                                 [0.045744, 0.941777, 0.012479],
//                                 [-0.001210, 0.017602, 0.983608]].
constexpr double kInvP3To2020[3][3] = {
    { 1.343578368910, -0.282179205108, -0.061399163802},
    {-0.065297683527,  1.075788194043, -0.010490510516},
    { 0.002821347175, -0.019598722895,  1.016777375721},
};

struct Box {
    double top = 0, bottom = 1, left = 0, right = 1;
    bool isFull() const { return top == 0.0 && bottom == 1.0 && left == 0.0 && right == 1.0; }
};

struct Move {
    double scale = 1.0;   // tb ≈ scale * ta + offset (1.0 normally; ~25/23.976 for PAL vs NTSC)
    double offset = 0.0;
    double predictOrdinary(double hdrTime) const { return (hdrTime - offset) / scale; }
};

using Signature = std::array<float, kSigLen>;

inline double nits(double p) {
    p = std::clamp(p, 0.0, 1.0);
    const double p1 = std::pow(p, 1.0 / 78.84375);
    const double num = std::max(0.0, p1 - 0.8359375);
    const double den = 18.8515625 - 18.6875 * p1;
    if (den <= 0.0) return 10000.0;
    return 10000.0 * std::pow(num / den, 1.0 / 0.1593017578125);
}

inline double pq(double light) {
    const double clamped = std::clamp(light, 0.0, 10000.0);
    const double p = std::pow(clamped / 10000.0, 0.1593017578125);
    return std::pow((0.8359375 + 18.8515625 * p) / (1.0 + 18.6875 * p), 78.84375);
}

// L1-resident piecewise-linear LUTs for ST 2084 nits() and pq() (< 0.1 uint16 LSB max error across 0..10,000 nits).
namespace detail {

struct PQLUTs {
    static constexpr int kNitsSize = 4096;
    static constexpr int kNitsFine = 256;
    static constexpr double kNitsFineMax = 0.02;
    // IEEE-754 float exponent [107..140] covers 2^-20 (~1e-6 nits) through 2^14 (16384 nits), 128 steps/octave.
    static constexpr int kMinExp = 107;
    static constexpr int kMaxExp = 140;
    static constexpr int kMantBits = 7;
    static constexpr int kMantSteps = 1 << kMantBits;
    static constexpr int kPQSize = (kMaxExp - kMinExp + 1) * kMantSteps + 1;

    std::array<double, kNitsSize + 1> nitsCoarse{};
    std::array<double, kNitsFine + 1> nitsFine{};
    std::array<float, kPQSize> pqTable{};

    PQLUTs() {
        for (int i = 0; i <= kNitsSize; ++i) nitsCoarse[i] = nits((double)i / kNitsSize);
        for (int i = 0; i <= kNitsFine; ++i) nitsFine[i] = nits((double)i / kNitsFine * kNitsFineMax);
        for (int idx = 0; idx < kPQSize; ++idx) {
            const int exp = kMinExp + (idx >> kMantBits);
            const int mant = idx & (kMantSteps - 1);
            const uint32_t bits = ((uint32_t)exp << 23) | ((uint32_t)mant << (23 - kMantBits));
            float f = 0.f;
            std::memcpy(&f, &bits, 4);
            pqTable[idx] = (float)pq((double)f);
        }
    }

    inline double fastNits(double p) const {
        if (!(p > 0.0)) return 0.0;
        if (p >= 1.0) return 10000.0;
        if (p < kNitsFineMax) {
            const double x = p * (kNitsFine / kNitsFineMax);
            const int i = (int)x;
            const double f = x - i;
            return nitsFine[i] + (nitsFine[i + 1] - nitsFine[i]) * f;
        }
        const double x = p * kNitsSize;
        const int i = (int)x;
        const double f = x - i;
        return nitsCoarse[i] + (nitsCoarse[i + 1] - nitsCoarse[i]) * f;
    }

    inline double fastPQ(double light) const {
        if (!(light > 0.0)) return 0.0;
        if (light >= 10000.0) return 1.0;
        if (light < 1e-6) return pq(light);
        const float lf = (float)light;
        uint32_t bits = 0;
        std::memcpy(&bits, &lf, 4);
        const int exp = (int)((bits >> 23) & 0xFFu);
        if (exp < kMinExp) return pq(light);
        const int mantFull = (int)(bits & 0x7FFFFFu);
        const int mantHi = mantFull >> (23 - kMantBits);
        const int idx = (exp - kMinExp) * kMantSteps + mantHi;
        if (idx + 1 >= kPQSize) return 1.0;
        const float frac = (float)(mantFull & ((1 << (23 - kMantBits)) - 1)) * (1.f / (float)(1 << (23 - kMantBits)));
        return (double)(pqTable[idx] + (pqTable[idx + 1] - pqTable[idx]) * frac);
    }
};

inline const PQLUTs &pqLUTs() {
    static const PQLUTs inst;
    return inst;
}

} // namespace detail

// Precomputed 4x4 sub-sample index lookup table for zero-allocation plane downsampling.
struct SampleGrid {
    int srcW = 0, srcH = 0, outW = 0, outH = 0;
    std::vector<int> ys; // length outH * 4
    std::vector<int> xs; // length outW * 4

    static SampleGrid make(int width, int height, int outW, int outH, const Box *box) {
        SampleGrid g;
        g.srcW = width; g.srcH = height; g.outW = outW; g.outH = outH;
        g.ys.resize((size_t)outH * 4);
        g.xs.resize((size_t)outW * 4);
        const double top = box ? box->top : 0.0;
        const double bottom = box ? box->bottom : 1.0;
        const double left = box ? box->left : 0.0;
        const double right = box ? box->right : 1.0;
        for (int i = 0; i < outH * 4; ++i) {
            const double pos = (top + (i + 0.5) / (outH * 4.0) * (bottom - top)) * height;
            g.ys[i] = std::clamp((int)std::floor(pos), 0, height - 1);
        }
        for (int i = 0; i < outW * 4; ++i) {
            const double pos = (left + (i + 0.5) / (outW * 4.0) * (right - left)) * width;
            g.xs[i] = std::clamp((int)std::floor(pos), 0, width - 1);
        }
        return g;
    }
};

// Averages 4x4 sub-samples per output cell, scaled to 8-bit units.
// For MSB-aligned 10-bit CoreVideo P010 buffers, pass bits=10 and rightShift=6.
inline void downsamplePlaneInto(const uint8_t *data, int strideBytes, int bits, int rightShift,
                                const SampleGrid &g, std::vector<float> &out) {
    out.resize((size_t)g.outW * (size_t)g.outH);
    if (!data || g.srcW <= 0 || g.srcH <= 0 || g.outW <= 0 || g.outH <= 0) {
        std::fill(out.begin(), out.end(), 0.f);
        return;
    }
    const float scale = 1.f / (16.f * float(1 << (bits - 8)));
    const int *ys = g.ys.data();
    const int *xs = g.xs.data();
    const ptrdiff_t stride = (ptrdiff_t)strideBytes;

    if (bits == 8) {
        for (int oy = 0; oy < g.outH; ++oy) {
            const uint8_t *r0 = data + (ptrdiff_t)ys[oy * 4 + 0] * stride;
            const uint8_t *r1 = data + (ptrdiff_t)ys[oy * 4 + 1] * stride;
            const uint8_t *r2 = data + (ptrdiff_t)ys[oy * 4 + 2] * stride;
            const uint8_t *r3 = data + (ptrdiff_t)ys[oy * 4 + 3] * stride;
            float *dst = out.data() + (size_t)oy * g.outW;
            for (int ox = 0; ox < g.outW; ++ox) {
                const int x0 = xs[ox * 4 + 0], x1 = xs[ox * 4 + 1], x2 = xs[ox * 4 + 2], x3 = xs[ox * 4 + 3];
                const int sum =
                    (int)r0[x0] + r0[x1] + r0[x2] + r0[x3] +
                    (int)r1[x0] + r1[x1] + r1[x2] + r1[x3] +
                    (int)r2[x0] + r2[x1] + r2[x2] + r2[x3] +
                    (int)r3[x0] + r3[x1] + r3[x2] + r3[x3];
                dst[ox] = (float)sum * scale;
            }
        }
    } else if (rightShift == 0) {
        for (int oy = 0; oy < g.outH; ++oy) {
            const uint16_t *r0 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 0] * stride);
            const uint16_t *r1 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 1] * stride);
            const uint16_t *r2 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 2] * stride);
            const uint16_t *r3 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 3] * stride);
            float *dst = out.data() + (size_t)oy * g.outW;
            for (int ox = 0; ox < g.outW; ++ox) {
                const int x0 = xs[ox * 4 + 0], x1 = xs[ox * 4 + 1], x2 = xs[ox * 4 + 2], x3 = xs[ox * 4 + 3];
                const int sum =
                    (int)r0[x0] + r0[x1] + r0[x2] + r0[x3] +
                    (int)r1[x0] + r1[x1] + r1[x2] + r1[x3] +
                    (int)r2[x0] + r2[x1] + r2[x2] + r2[x3] +
                    (int)r3[x0] + r3[x1] + r3[x2] + r3[x3];
                dst[ox] = (float)sum * scale;
            }
        }
    } else {
        for (int oy = 0; oy < g.outH; ++oy) {
            const uint16_t *r0 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 0] * stride);
            const uint16_t *r1 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 1] * stride);
            const uint16_t *r2 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 2] * stride);
            const uint16_t *r3 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 3] * stride);
            float *dst = out.data() + (size_t)oy * g.outW;
            for (int ox = 0; ox < g.outW; ++ox) {
                const int x0 = xs[ox * 4 + 0], x1 = xs[ox * 4 + 1], x2 = xs[ox * 4 + 2], x3 = xs[ox * 4 + 3];
                const int sum =
                    (int)(r0[x0] >> rightShift) + (r0[x1] >> rightShift) + (r0[x2] >> rightShift) + (r0[x3] >> rightShift) +
                    (int)(r1[x0] >> rightShift) + (r1[x1] >> rightShift) + (r1[x2] >> rightShift) + (r1[x3] >> rightShift) +
                    (int)(r2[x0] >> rightShift) + (r2[x1] >> rightShift) + (r2[x2] >> rightShift) + (r2[x3] >> rightShift) +
                    (int)(r3[x0] >> rightShift) + (r3[x1] >> rightShift) + (r3[x2] >> rightShift) + (r3[x3] >> rightShift);
                dst[ox] = (float)sum * scale;
            }
        }
    }
}

// Rescales full-range (0..255) Y/CbCr float planes to limited-range (16..235 / 16..240) so all downstream math matches BT.709/2020.
inline void rescaleFullRangeLuma(std::vector<float> &y) {
    constexpr float k = 219.f / 255.f;
    for (float &v : y) v = 16.f + v * k;
}

inline void rescaleFullRangeChroma(std::vector<float> &c) {
    constexpr float k = 224.f / 255.f;
    for (float &v : c) v = 128.f + (v - 128.f) * k;
}

// Single-pass downsampler for interleaved CbCr planes (CoreVideo NV12 8-bit or P010 10-bit with rightShift=6).
inline void downsampleBiPlanarUVInto(const uint8_t *data, int strideBytes, int bits, int rightShift,
                                     const SampleGrid &g, std::vector<float> &outU, std::vector<float> &outV) {
    const size_t total = (size_t)g.outW * (size_t)g.outH;
    outU.resize(total);
    outV.resize(total);
    if (!data || g.srcW <= 0 || g.srcH <= 0 || g.outW <= 0 || g.outH <= 0) {
        std::fill(outU.begin(), outU.end(), 128.f);
        std::fill(outV.begin(), outV.end(), 128.f);
        return;
    }
    const float scale = 1.f / (16.f * float(1 << (bits - 8)));
    const int *ys = g.ys.data();
    const int *xs = g.xs.data();
    const ptrdiff_t stride = (ptrdiff_t)strideBytes;

    if (bits == 8) {
        for (int oy = 0; oy < g.outH; ++oy) {
            const uint8_t *r0 = data + (ptrdiff_t)ys[oy * 4 + 0] * stride;
            const uint8_t *r1 = data + (ptrdiff_t)ys[oy * 4 + 1] * stride;
            const uint8_t *r2 = data + (ptrdiff_t)ys[oy * 4 + 2] * stride;
            const uint8_t *r3 = data + (ptrdiff_t)ys[oy * 4 + 3] * stride;
            float *du = outU.data() + (size_t)oy * g.outW;
            float *dv = outV.data() + (size_t)oy * g.outW;
            for (int ox = 0; ox < g.outW; ++ox) {
                const int x0 = xs[ox * 4 + 0] * 2, x1 = xs[ox * 4 + 1] * 2, x2 = xs[ox * 4 + 2] * 2, x3 = xs[ox * 4 + 3] * 2;
                const int su =
                    (int)r0[x0] + r0[x1] + r0[x2] + r0[x3] +
                    (int)r1[x0] + r1[x1] + r1[x2] + r1[x3] +
                    (int)r2[x0] + r2[x1] + r2[x2] + r2[x3] +
                    (int)r3[x0] + r3[x1] + r3[x2] + r3[x3];
                const int sv =
                    (int)r0[x0 + 1] + r0[x1 + 1] + r0[x2 + 1] + r0[x3 + 1] +
                    (int)r1[x0 + 1] + r1[x1 + 1] + r1[x2 + 1] + r1[x3 + 1] +
                    (int)r2[x0 + 1] + r2[x1 + 1] + r2[x2 + 1] + r2[x3 + 1] +
                    (int)r3[x0 + 1] + r3[x1 + 1] + r3[x2 + 1] + r3[x3 + 1];
                du[ox] = (float)su * scale;
                dv[ox] = (float)sv * scale;
            }
        }
    } else {
        for (int oy = 0; oy < g.outH; ++oy) {
            const uint16_t *r0 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 0] * stride);
            const uint16_t *r1 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 1] * stride);
            const uint16_t *r2 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 2] * stride);
            const uint16_t *r3 = reinterpret_cast<const uint16_t *>(data + (ptrdiff_t)ys[oy * 4 + 3] * stride);
            float *du = outU.data() + (size_t)oy * g.outW;
            float *dv = outV.data() + (size_t)oy * g.outW;
            for (int ox = 0; ox < g.outW; ++ox) {
                const int x0 = xs[ox * 4 + 0] * 2, x1 = xs[ox * 4 + 1] * 2, x2 = xs[ox * 4 + 2] * 2, x3 = xs[ox * 4 + 3] * 2;
                const int su =
                    (int)(r0[x0] >> rightShift) + (r0[x1] >> rightShift) + (r0[x2] >> rightShift) + (r0[x3] >> rightShift) +
                    (int)(r1[x0] >> rightShift) + (r1[x1] >> rightShift) + (r1[x2] >> rightShift) + (r1[x3] >> rightShift) +
                    (int)(r2[x0] >> rightShift) + (r2[x1] >> rightShift) + (r2[x2] >> rightShift) + (r2[x3] >> rightShift) +
                    (int)(r3[x0] >> rightShift) + (r3[x1] >> rightShift) + (r3[x2] >> rightShift) + (r3[x3] >> rightShift);
                const int sv =
                    (int)(r0[x0 + 1] >> rightShift) + (r0[x1 + 1] >> rightShift) + (r0[x2 + 1] >> rightShift) + (r0[x3 + 1] >> rightShift) +
                    (int)(r1[x0 + 1] >> rightShift) + (r1[x1 + 1] >> rightShift) + (r1[x2 + 1] >> rightShift) + (r1[x3 + 1] >> rightShift) +
                    (int)(r2[x0 + 1] >> rightShift) + (r2[x1 + 1] >> rightShift) + (r2[x2 + 1] >> rightShift) + (r2[x3 + 1] >> rightShift) +
                    (int)(r3[x0 + 1] >> rightShift) + (r3[x1 + 1] >> rightShift) + (r3[x2 + 1] >> rightShift) + (r3[x3 + 1] >> rightShift);
                du[ox] = (float)su * scale;
                dv[ox] = (float)sv * scale;
            }
        }
    }
}

// Convenience wrapper matching original signature.
inline std::vector<float> downsamplePlane(const uint8_t *data, int width, int height, int strideBytes,
                                          int bits, int outW, int outH, const Box *box, int rightShift = 0) {
    std::vector<float> out;
    const SampleGrid g = SampleGrid::make(width, height, outW, outH, box);
    downsamplePlaneInto(data, strideBytes, bits, rightShift, g, out);
    return out;
}

// Downsamples a float 320x180 luma look directly to 128x64 inside box (for zero-extra-seek Tier-0 probes).
inline std::vector<float> downsampleFloatPlane(const std::vector<float> &src, int srcW, int srcH,
                                               int outW, int outH, const Box *box) {
    std::vector<float> out((size_t)outW * outH, 0.f);
    if ((int)src.size() != srcW * srcH) return out;
    const SampleGrid g = SampleGrid::make(srcW, srcH, outW, outH, box);
    for (int oy = 0; oy < outH; ++oy) {
        const float *r0 = src.data() + (size_t)g.ys[oy * 4 + 0] * srcW;
        const float *r1 = src.data() + (size_t)g.ys[oy * 4 + 1] * srcW;
        const float *r2 = src.data() + (size_t)g.ys[oy * 4 + 2] * srcW;
        const float *r3 = src.data() + (size_t)g.ys[oy * 4 + 3] * srcW;
        float *dst = out.data() + (size_t)oy * outW;
        for (int ox = 0; ox < outW; ++ox) {
            const int x0 = g.xs[ox * 4 + 0], x1 = g.xs[ox * 4 + 1], x2 = g.xs[ox * 4 + 2], x3 = g.xs[ox * 4 + 3];
            const float sum =
                r0[x0] + r0[x1] + r0[x2] + r0[x3] +
                r1[x0] + r1[x1] + r1[x2] + r1[x3] +
                r2[x0] + r2[x1] + r2[x2] + r2[x3] +
                r3[x0] + r3[x1] + r3[x2] + r3[x3];
            dst[ox] = sum * (1.f / 16.f);
        }
    }
    return out;
}

// Converts downsampled 128x64 Y, U, V planes (in 8-bit limited-range scale) to packed uint16 RGB [0..65535].
// For HDR10 (BT.2020 PQ), transforms via linear nits into Display P3 PQ using L1 LUTs (<0.1 LSB from exact pow).
inline std::vector<uint16_t> planesToPictureU16(const std::vector<float> &ys,
                                                const std::vector<float> &us,
                                                const std::vector<float> &vs,
                                                bool isHDR) {
    const size_t n = (size_t)kW * kH;
    std::vector<uint16_t> out(n * 3, 0);
    const double kr = isHDR ? 0.2627 : 0.2126;
    const double kb = isHDR ? 0.0593 : 0.0722;
    const double kg = 1.0 - kr - kb;
    const auto &luts = detail::pqLUTs();

    for (size_t i = 0; i < n; ++i) {
        const double y = ((double)ys[i] - 16.0) / 219.0;
        const double u = ((double)us[i] - 128.0) / 224.0;
        const double v = ((double)vs[i] - 128.0) / 224.0;
        const double ru = y + 2.0 * (1.0 - kr) * v;
        const double bu = y + 2.0 * (1.0 - kb) * u;
        double r = std::clamp(ru, 0.0, 1.0);
        double b = std::clamp(bu, 0.0, 1.0);
        double g = std::clamp((y - kr * ru - kb * bu) / kg, 0.0, 1.0);

        if (isHDR) {
            const double nr = luts.fastNits(r), ng = luts.fastNits(g), nb = luts.fastNits(b);
            const double pr = kInvP3To2020[0][0] * nr + kInvP3To2020[0][1] * ng + kInvP3To2020[0][2] * nb;
            const double pg = kInvP3To2020[1][0] * nr + kInvP3To2020[1][1] * ng + kInvP3To2020[1][2] * nb;
            const double pb = kInvP3To2020[2][0] * nr + kInvP3To2020[2][1] * ng + kInvP3To2020[2][2] * nb;
            r = luts.fastPQ(pr);
            g = luts.fastPQ(pg);
            b = luts.fastPQ(pb);
        }
        out[i * 3 + 0] = (uint16_t)std::clamp<long>(std::lround(r * 65535.0), 0, 65535);
        out[i * 3 + 1] = (uint16_t)std::clamp<long>(std::lround(g * 65535.0), 0, 65535);
        out[i * 3 + 2] = (uint16_t)std::clamp<long>(std::lround(b * 65535.0), 0, 65535);
    }
    return out;
}

// Compact 16-bit fixed-point YUV cache for HDR keyframes (48 KB/frame, lossless for 10/12-bit).
struct CachedPlanes {
    std::vector<uint16_t> y, u, v; // stored as round(val8 * 256.0f)

    static CachedPlanes encode(const std::vector<float> &yf, const std::vector<float> &uf, const std::vector<float> &vf) {
        CachedPlanes p;
        const size_t n = yf.size();
        p.y.resize(n); p.u.resize(n); p.v.resize(n);
        for (size_t i = 0; i < n; ++i) {
            p.y[i] = (uint16_t)std::clamp<int>((int)std::lround(yf[i] * 256.f), 0, 65535);
            p.u[i] = (uint16_t)std::clamp<int>((int)std::lround(uf[i] * 256.f), 0, 65535);
            p.v[i] = (uint16_t)std::clamp<int>((int)std::lround(vf[i] * 256.f), 0, 65535);
        }
        return p;
    }

    std::vector<uint16_t> toPictureU16(bool isHDR) const {
        const size_t n = y.size();
        std::vector<float> yf(n), uf(n), vf(n);
        constexpr float inv = 1.f / 256.f;
        for (size_t i = 0; i < n; ++i) {
            yf[i] = (float)y[i] * inv;
            uf[i] = (float)u[i] * inv;
            vf[i] = (float)v[i] * inv;
        }
        return planesToPictureU16(yf, uf, vf, isHDR);
    }
};

// Detects active picture rectangle (excluding black bars) from a set of 320x180 luma samples.
inline bool detectEdges(const std::vector<std::vector<float>> &looks, bool isHDR, Box &outBox, std::string &problem) {
    if (looks.empty()) {
        problem = "Nearly everything in this film is black.";
        return false;
    }
    const size_t total = (size_t)kEdgeW * kEdgeH;
    std::vector<float> most(total, 0.f);
    for (const auto &look : looks) {
        if (look.size() != total) continue;
        for (size_t i = 0; i < total; ++i) most[i] = std::max(most[i], look[i]);
    }
    const float thresh = 16.f + (isHDR ? 14.f : 6.f);
    std::vector<int> down, across;
    for (int y = 0; y < kEdgeH; ++y) {
        int lit = 0;
        const float *row = most.data() + (size_t)y * kEdgeW;
        for (int x = 0; x < kEdgeW; ++x) lit += row[x] > thresh ? 1 : 0;
        if (lit > kEdgeW * 0.25) down.push_back(y);
    }
    for (int x = 0; x < kEdgeW; ++x) {
        int lit = 0;
        for (int y = 0; y < kEdgeH; ++y) lit += most[(size_t)y * kEdgeW + x] > thresh ? 1 : 0;
        if (lit > kEdgeH * 0.25) across.push_back(x);
    }
    if (down.size() < 60 || across.size() < 100) {
        problem = "Nearly everything in this film is black.";
        return false;
    }
    auto side = [](int first, int last, int size) -> std::pair<double, double> {
        return {first > 1 ? (double)first / size : 0.0, last < size - 2 ? (double)(last + 1) / size : 1.0};
    };
    const auto [top, bottom] = side(down.front(), down.back(), kEdgeH);
    const auto [left, right] = side(across.front(), across.back(), kEdgeW);
    outBox = {top, bottom, left, right};
    return true;
}

// Brightness-invariant 32x16 normalized signature from a 128x64 luma frame (float32, vectorizable).
inline bool signature(const std::vector<float> &light, Signature &out) {
    if (light.size() != (size_t)kW * kH) return false;
    float mean = 0.f;
    for (int by = 0; by < kSigH; ++by) {
        const float *r0 = light.data() + (size_t)(by * 4 + 0) * kW;
        const float *r1 = light.data() + (size_t)(by * 4 + 1) * kW;
        const float *r2 = light.data() + (size_t)(by * 4 + 2) * kW;
        const float *r3 = light.data() + (size_t)(by * 4 + 3) * kW;
        for (int bx = 0; bx < kSigW; ++bx) {
            const int x = bx * 4;
            float sum = 0.f;
            for (int i = 0; i < 4; ++i) {
                sum += std::sqrt(std::max(0.f, r0[x + i] - 16.f))
                     + std::sqrt(std::max(0.f, r1[x + i] - 16.f))
                     + std::sqrt(std::max(0.f, r2[x + i] - 16.f))
                     + std::sqrt(std::max(0.f, r3[x + i] - 16.f));
            }
            const float val = sum * (1.f / 16.f);
            out[(size_t)by * kSigW + bx] = val;
            mean += val;
        }
    }
    mean *= (1.f / (float)kSigLen);
    float s0 = 0.f, s1 = 0.f, s2 = 0.f, s3 = 0.f;
    for (int i = 0; i < kSigLen; i += 4) {
        const float v0 = out[i + 0] - mean; out[i + 0] = v0; s0 += v0 * v0;
        const float v1 = out[i + 1] - mean; out[i + 1] = v1; s1 += v1 * v1;
        const float v2 = out[i + 2] - mean; out[i + 2] = v2; s2 += v2 * v2;
        const float v3 = out[i + 3] - mean; out[i + 3] = v3; s3 += v3 * v3;
    }
    const float norm = std::sqrt((s0 + s1) + (s2 + s3));
    if (norm <= 1.5f) return false;
    const float inv = 1.f / norm;
    for (float &v : out) v *= inv;
    return true;
}

// 4-accumulator unrolled dot product for auto-vectorization (NEON/SSE).
inline float dotSig(const Signature &a, const Signature &b) {
    float s0 = 0.f, s1 = 0.f, s2 = 0.f, s3 = 0.f;
    for (int i = 0; i < kSigLen; i += 4) {
        s0 += a[i + 0] * b[i + 0];
        s1 += a[i + 1] * b[i + 1];
        s2 += a[i + 2] * b[i + 2];
        s3 += a[i + 3] * b[i + 3];
    }
    return (s0 + s1) + (s2 + s3);
}

// Finds up to 4 temporal offsets (tb - scale * ta) for a given playback speed scale.
inline std::vector<Move> findMovesForScale(const std::vector<double> &ta, const std::vector<Signature> &a,
                                           const std::vector<double> &tb, const std::vector<Signature> &b,
                                           double scale, size_t minVotesFloor, std::string &problem) {
    std::vector<size_t> matchI;
    std::vector<double> apart;
    for (size_t i = 0; i < a.size(); ++i) {
        for (size_t j = 0; j < b.size(); ++j) {
            if (dotSig(a[i], b[j]) > 0.93f) {
                matchI.push_back(i);
                apart.push_back(tb[j] - scale * ta[i]);
            }
        }
    }
    if (matchI.size() < minVotesFloor) {
        problem = "The two copies don’t look like the same film.";
        return {};
    }

    std::vector<Move> found;
    std::vector<uint8_t> left(apart.size(), 1);
    const size_t minVotes = std::max<size_t>(minVotesFloor, (size_t)std::ceil(0.02 * (double)ta.size()));

    for (int round = 0; round < 4; ++round) {
        size_t remaining = 0;
        for (uint8_t v : left) remaining += v;
        if (remaining < minVotesFloor) break;

        std::map<long, std::set<size_t>> votes;
        for (size_t k = 0; k < apart.size(); ++k) {
            if (!left[k]) continue;
            const long cell = std::lround(apart[k] / 2.0);
            votes[cell - 1].insert(matchI[k]);
            votes[cell].insert(matchI[k]);
            votes[cell + 1].insert(matchI[k]);
        }
        long bestCell = 0;
        size_t bestCount = 0;
        for (const auto &kv : votes) {
            if (kv.second.size() > bestCount) {
                bestCount = kv.second.size();
                bestCell = kv.first;
            }
        }
        if (bestCount < minVotes) break;

        std::vector<double> cluster;
        for (size_t k = 0; k < apart.size(); ++k) {
            if (std::abs(apart[k] - (double)bestCell * 2.0) <= 4.0) {
                if (left[k]) cluster.push_back(apart[k]);
                left[k] = 0;
            }
        }
        if (!cluster.empty()) {
            std::sort(cluster.begin(), cluster.end());
            const size_t mid = cluster.size() / 2;
            const double med = (cluster.size() % 2 == 1) ? cluster[mid] : 0.5 * (cluster[mid - 1] + cluster[mid]);
            found.push_back(Move{scale, med});
        }
    }
    if (found.empty()) problem = "The two copies don’t run alike.";
    return found;
}

// Finds up to 4 temporal moves, automatically trying PAL/NTSC 25 vs 23.976 fps speed-drift if 1:1 fails.
inline std::vector<Move> findMoves(const std::vector<double> &ta, const std::vector<Signature> &a,
                                   const std::vector<double> &tb, const std::vector<Signature> &b,
                                   size_t minVotesFloor, std::string &problem) {
    auto found = findMovesForScale(ta, a, tb, b, 1.0, minVotesFloor, problem);
    if (!found.empty()) return found;
    constexpr double kPALToNTSC = 25.0 / 23.976023976;
    constexpr double kNTSCToPAL = 23.976023976 / 25.0;
    for (double scale : {kPALToNTSC, kNTSCToPAL}) {
        std::string ignore;
        auto alt = findMovesForScale(ta, a, tb, b, scale, minVotesFloor, ignore);
        if (!alt.empty()) return alt;
    }
    return {};
}

// Backwards-compatible wrapper returning plain offsets (scale=1.0).
inline std::vector<double> findOffsets(const std::vector<double> &ta, const std::vector<Signature> &a,
                                       const std::vector<double> &tb, const std::vector<Signature> &b,
                                       std::string &problem) {
    auto moves = findMovesForScale(ta, a, tb, b, 1.0, 8, problem);
    std::vector<double> out;
    out.reserve(moves.size());
    for (const auto &m : moves) out.push_back(m.offset);
    return out;
}

// Tier-0 fast lock: checks if the 24 black-bar probes already lock a single global offset with no uncovered gap.
inline bool tryFastProbeLock(const std::vector<double> &ta, const std::vector<Signature> &a,
                             const std::vector<double> &tb, const std::vector<Signature> &b,
                             Move &outMove) {
    if (a.size() < 12 || b.size() < 12) return false;
    std::string ignore;
    auto moves = findMovesForScale(ta, a, tb, b, 1.0, 8, ignore);
    if (moves.size() != 1) return false;
    const Move cand = moves[0];
    int matched = 0;
    int maxMissRun = 0, missRun = 0;
    for (size_t j = 0; j < b.size(); ++j) {
        bool hit = false;
        for (size_t i = 0; i < a.size(); ++i) {
            if (std::abs((tb[j] - ta[i]) - cand.offset) <= 4.0 && dotSig(a[i], b[j]) > 0.93f) {
                hit = true;
                break;
            }
        }
        if (hit) {
            ++matched;
            missRun = 0;
        } else {
            ++missRun;
            if (missRun > maxMissRun) maxMissRun = missRun;
        }
    }
    const int minMatched = std::max(8, (int)std::ceil(0.55 * (double)b.size()));
    if (matched >= minMatched && maxMissRun <= 2) {
        outMove = cand;
        return true;
    }
    return false;
}

// Selects up to int(most * 1.25) temporally spread, visually distinct indices into tb/b.
inline std::vector<size_t> choosePickIndices(const std::vector<double> &tb, const std::vector<Signature> &b, int most = kMost) {
    if (tb.empty()) return {};
    const int n1 = std::min<int>((int)tb.size(), most * 2);
    std::vector<size_t> picks;
    std::vector<Signature> seen;
    for (int idx = 0; idx < n1; ++idx) {
        const size_t k = n1 > 1 ? (size_t)((double)idx * (double)(tb.size() - 1) / (double)(n1 - 1)) : 0;
        bool fresh = true;
        const size_t start = seen.size() > 3 ? seen.size() - 3 : 0;
        for (size_t s = start; s < seen.size(); ++s) {
            if (dotSig(b[k], seen[s]) >= 0.985f) { fresh = false; break; }
        }
        if (fresh) {
            picks.push_back(k);
            seen.push_back(b[k]);
        }
    }
    if (picks.empty()) return {};
    const int n2 = std::min<int>((int)picks.size(), (int)(most * 1.25));
    std::vector<size_t> out;
    int lastIdx = -1;
    for (int idx = 0; idx < n2; ++idx) {
        const int k = n2 > 1 ? (int)((double)idx * (double)(picks.size() - 1) / (double)(n2 - 1)) : 0;
        if (k != lastIdx) {
            out.push_back(picks[k]);
            lastIdx = k;
        }
    }
    return out;
}

// Convenience wrapper returning timestamps.
inline std::vector<double> choosePicks(const std::vector<double> &tb, const std::vector<Signature> &b, int most = kMost) {
    auto idxs = choosePickIndices(tb, b, most);
    std::vector<double> out;
    out.reserve(idxs.size());
    for (size_t k : idxs) out.push_back(tb[k]);
    return out;
}

// Matches frames.py's filename slug: re.sub('[^a-z0-9]+', '-', name.lower()).strip('-')[:48] or 'film'.
inline std::string sanitizeName(const std::string &raw, size_t most = 48) {
    std::string s;
    bool dash = false;
    for (unsigned char c : raw) {
        const unsigned char low = (unsigned char)std::tolower(c);
        if ((low >= 'a' && low <= 'z') || (low >= '0' && low <= '9')) {
            if (dash && !s.empty()) s.push_back('-');
            s.push_back((char)low);
            dash = false;
        } else {
            dash = true;
        }
    }
    if (s.size() > most) s.resize(most);
    while (!s.empty() && s.back() == '-') s.pop_back();
    return s.empty() ? "film" : s;
}

// MARK: - NumPy .npy (v1.0) & .npz (ZIP32) serialization

namespace detail {

inline uint32_t crc32(const uint8_t *data, size_t len) {
    static const std::array<uint32_t, 256> table = [] {
        std::array<uint32_t, 256> t{};
        for (uint32_t i = 0; i < 256; ++i) {
            uint32_t c = i;
            for (int k = 0; k < 8; ++k) c = (c & 1) ? (0xEDB88320u ^ (c >> 1)) : (c >> 1);
            t[i] = c;
        }
        return t;
    }();
    uint32_t c = 0xFFFFFFFFu;
    for (size_t i = 0; i < len; ++i) c = table[(c ^ data[i]) & 0xFFu] ^ (c >> 8);
    return c ^ 0xFFFFFFFFu;
}

inline void put16(std::vector<uint8_t> &b, uint16_t v) {
    b.push_back((uint8_t)(v & 0xFFu));
    b.push_back((uint8_t)((v >> 8) & 0xFFu));
}

inline void put32(std::vector<uint8_t> &b, uint32_t v) {
    b.push_back((uint8_t)(v & 0xFFu));
    b.push_back((uint8_t)((v >> 8) & 0xFFu));
    b.push_back((uint8_t)((v >> 16) & 0xFFu));
    b.push_back((uint8_t)((v >> 24) & 0xFFu));
}

inline uint16_t get16(const uint8_t *p) { return (uint16_t)p[0] | ((uint16_t)p[1] << 8); }
inline uint32_t get32(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

inline std::vector<uint8_t> makeNPY(const std::string &descr, const std::string &shapeTuple,
                                    const uint8_t *payload, size_t payloadSize) {
    std::string header = "{'descr': '" + descr + "', 'fortran_order': False, 'shape': " + shapeTuple + ", }";
    const size_t unpadded = 10 + header.size() + 1;
    const size_t pad = (64 - (unpadded % 64)) % 64;
    header.append(pad, ' ');
    header.push_back('\n');

    std::vector<uint8_t> out;
    out.reserve(10 + header.size() + payloadSize);
    static const uint8_t magic[8] = {0x93, 'N', 'U', 'M', 'P', 'Y', 0x01, 0x00};
    out.insert(out.end(), magic, magic + 8);
    put16(out, (uint16_t)header.size());
    out.insert(out.end(), header.begin(), header.end());
    if (payload && payloadSize > 0) out.insert(out.end(), payload, payload + payloadSize);
    return out;
}

/// What a zip says about one of the files in it.
struct Central {
    std::string name;
    uint16_t method;
    uint32_t crc, compSize, rawSize, offset;
};

/// Goes before each file.
inline void putHeader(std::vector<uint8_t> &zip, const Central &c) {
    put32(zip, 0x04034b50u);
    put16(zip, 20);
    put16(zip, 0);
    put16(zip, c.method);
    put16(zip, 0);
    put16(zip, 0);
    put32(zip, c.crc);
    put32(zip, c.compSize);
    put32(zip, c.rawSize);
    put16(zip, (uint16_t)c.name.size());
    put16(zip, 0);
    zip.insert(zip.end(), c.name.begin(), c.name.end());
}

/// Goes after all of them, from `at` on.
inline void putDirectory(std::vector<uint8_t> &zip, const std::vector<Central> &dir, uint32_t at) {
    const size_t before = zip.size();
    for (const auto &c : dir) {
        put32(zip, 0x02014b50u);
        put16(zip, 20);
        put16(zip, 20);
        put16(zip, 0);
        put16(zip, c.method);
        put16(zip, 0);
        put16(zip, 0);
        put32(zip, c.crc);
        put32(zip, c.compSize);
        put32(zip, c.rawSize);
        put16(zip, (uint16_t)c.name.size());
        put16(zip, 0);
        put16(zip, 0);
        put16(zip, 0);
        put16(zip, 0);
        put32(zip, 0);
        put32(zip, c.offset);
        zip.insert(zip.end(), c.name.begin(), c.name.end());
    }
    const uint32_t size = (uint32_t)(zip.size() - before);
    put32(zip, 0x06054b50u);
    put16(zip, 0);
    put16(zip, 0);
    put16(zip, (uint16_t)dir.size());
    put16(zip, (uint16_t)dir.size());
    put32(zip, size);
    put32(zip, at);
    put16(zip, 0);
}

} // namespace detail

struct Dataset {
    std::vector<std::vector<uint16_t>> sdr;
    std::vector<std::vector<uint16_t>> hdr;
    std::vector<float> t;
    std::vector<float> at;
    std::vector<float> like;
    std::string film;
    bool drawn = false;
};

using DeflateFn = std::function<bool(const uint8_t *, size_t, std::vector<uint8_t> &)>;
using InflateFn = std::function<bool(const uint8_t *, size_t, size_t, std::vector<uint8_t> &)>;

// Encodes Dataset into a standard NumPy .npz archive (byte-compatible with np.load).
inline std::vector<uint8_t> encodeNPZ(const Dataset &ds, const DeflateFn &deflate = nullptr) {
    const size_t n = ds.sdr.size();
    const size_t frameElems = (size_t)kH * kW * 3;
    std::vector<uint16_t> sFlat; sFlat.reserve(n * frameElems);
    std::vector<uint16_t> hFlat; hFlat.reserve(n * frameElems);
    for (size_t i = 0; i < n; ++i) {
        sFlat.insert(sFlat.end(), ds.sdr[i].begin(), ds.sdr[i].end());
        hFlat.insert(hFlat.end(), ds.hdr[i].begin(), ds.hdr[i].end());
    }

    std::vector<uint32_t> u32;
    for (unsigned char c : ds.film) u32.push_back((uint32_t)c);
    if (u32.empty()) u32.push_back(0);
    const std::string filmDescr = "<U" + std::to_string(u32.size());
    const uint8_t drawnByte = ds.drawn ? 1 : 0;

    struct Entry { std::string name; std::vector<uint8_t> raw; };
    std::vector<Entry> entries;
    entries.push_back({"s.npy", detail::makeNPY("<u2", "(" + std::to_string(n) + ", 64, 128, 3)",
                                                reinterpret_cast<const uint8_t *>(sFlat.data()), sFlat.size() * 2)});
    entries.push_back({"h.npy", detail::makeNPY("<u2", "(" + std::to_string(n) + ", 64, 128, 3)",
                                                reinterpret_cast<const uint8_t *>(hFlat.data()), hFlat.size() * 2)});
    entries.push_back({"t.npy", detail::makeNPY("<f4", "(" + std::to_string(n) + ",)",
                                                reinterpret_cast<const uint8_t *>(ds.t.data()), ds.t.size() * 4)});
    entries.push_back({"at.npy", detail::makeNPY("<f4", "(" + std::to_string(n) + ",)",
                                                 reinterpret_cast<const uint8_t *>(ds.at.data()), ds.at.size() * 4)});
    entries.push_back({"like.npy", detail::makeNPY("<f4", "(" + std::to_string(n) + ",)",
                                                   reinterpret_cast<const uint8_t *>(ds.like.data()), ds.like.size() * 4)});
    entries.push_back({"film.npy", detail::makeNPY(filmDescr, "()",
                                                   reinterpret_cast<const uint8_t *>(u32.data()), u32.size() * 4)});
    entries.push_back({"drawn.npy", detail::makeNPY("|b1", "()", &drawnByte, 1)});

    std::vector<detail::Central> dir;
    std::vector<uint8_t> zip;

    // The two with the pictures are nearly all of it, so they are packed side by side.
    std::vector<uint32_t> crcs(entries.size());
    std::vector<std::vector<uint8_t>> packed(entries.size());
    std::vector<uint8_t> fits(entries.size(), 0);
    auto pack = [&](size_t i) {
        crcs[i] = detail::crc32(entries[i].raw.data(), entries[i].raw.size());
        fits[i] = deflate && deflate(entries[i].raw.data(), entries[i].raw.size(), packed[i]) && packed[i].size() < entries[i].raw.size();
    };
    std::thread beside(pack, 0);
    for (size_t i = 1; i < entries.size(); ++i) pack(i);
    beside.join();

    for (size_t i = 0; i < entries.size(); ++i) {
        const auto &e = entries[i];
        const uint32_t crc = crcs[i];
        const std::vector<uint8_t> &comp = packed[i];
        uint16_t method = 0;
        const uint8_t *body = e.raw.data();
        size_t bodySize = e.raw.size();
        if (fits[i]) {
            method = 8;
            body = comp.data();
            bodySize = comp.size();
        }
        dir.push_back({e.name, method, crc, (uint32_t)bodySize, (uint32_t)e.raw.size(), (uint32_t)zip.size()});
        detail::putHeader(zip, dir.back());
        zip.insert(zip.end(), body, body + bodySize);
    }

    detail::putDirectory(zip, dir, (uint32_t)zip.size());
    return zip;
}

// MARK: - Single pictures, for training the anime network

/// An .npz that is written piece by piece, so only the pieces at hand are in memory. One thread at a time may add to it.
class NPZFile {
public:
    struct Piece {
        uint16_t method = 0;
        uint32_t crc = 0, rawSize = 0;
        std::vector<uint8_t> body;
    };

    /// Takes most of the time, and several threads can do it at once.
    static Piece pack(std::vector<uint8_t> npy, const DeflateFn &deflate = nullptr) {
        Piece piece;
        piece.crc = detail::crc32(npy.data(), npy.size());
        piece.rawSize = (uint32_t)npy.size();
        if (deflate && deflate(npy.data(), npy.size(), piece.body) && piece.body.size() < npy.size()) piece.method = 8;
        else piece.body = std::move(npy);
        return piece;
    }

    explicit NPZFile(const char *path) : _out(path, std::ios::binary | std::ios::trunc) {}

    bool add(const std::string &name, const Piece &piece) {
        _dir.push_back({name, piece.method, piece.crc, (uint32_t)piece.body.size(), piece.rawSize, (uint32_t)_size});
        std::vector<uint8_t> head;
        detail::putHeader(head, _dir.back());
        return write(head) && write(piece.body);
    }

    /// Without this it isn't an .npz yet.
    bool close() {
        std::vector<uint8_t> tail;
        detail::putDirectory(tail, _dir, (uint32_t)_size);
        const bool wrote = write(tail);
        _out.close();
        return wrote && !_out.fail();
    }

    int64_t size() const { return _size; }

private:
    bool write(const std::vector<uint8_t> &bytes) {
        _out.write(reinterpret_cast<const char *>(bytes.data()), (std::streamsize)bytes.size());
        _size += (int64_t)bytes.size();
        return _out.good();
    }

    std::ofstream _out;
    std::vector<detail::Central> _dir;
    int64_t _size = 0;
};

/// A whole picture as the film has it.
struct FilmPicture {
    /// Both are .npy already: Y as (height, width), and Cb and Cr in turns as (height / 2, width / 2, 2).
    std::vector<uint8_t> y, c;
    int bits = 8;
    bool full = false;
    /// As films number it: 1 is BT.709, and 2 that the film doesn't say.
    int matrix = 2;
    /// How bright it is on the whole, from black at 0 to white at 1.
    double light = 0.0;
};

/// Below this it is a fade or a black screen, and teaches nothing.
constexpr double kNearBlack = 0.04;

/// Copies a 4:2:0 picture without changing a value. `cr` is null where Cb and Cr lie in turns in `cb` already. With `shift`, the bits are
/// at the upper end of their 16, as Apple's decoder has them.
template <typename Sample>
void copyPicture(const uint8_t *y, ptrdiff_t yStride, const uint8_t *cb, ptrdiff_t cbStride, const uint8_t *cr, ptrdiff_t crStride,
                 int width, int height, int shift, FilmPicture &out) {
    const int cw = (width + 1) / 2, ch = (height + 1) / 2;
    const char *kind = sizeof(Sample) == 2 ? "<u2" : "|u1";
    out.y = detail::makeNPY(kind, "(" + std::to_string(height) + ", " + std::to_string(width) + ")", nullptr,
                            (size_t)width * height * sizeof(Sample));
    out.c = detail::makeNPY(kind, "(" + std::to_string(ch) + ", " + std::to_string(cw) + ", 2)", nullptr,
                            (size_t)cw * ch * 2 * sizeof(Sample));
    std::vector<Sample> line((size_t)std::max(width, cw * 2));
    auto put = [&](std::vector<uint8_t> &to, int count) {
        if (shift) for (int x = 0; x < count; ++x) line[x] = (Sample)(line[x] >> shift);
        const auto *bytes = reinterpret_cast<const uint8_t *>(line.data());
        to.insert(to.end(), bytes, bytes + (size_t)count * sizeof(Sample));
    };
    const double black = out.full ? 0.0 : 16.0, white = out.full ? 255.0 : 235.0;
    double sum = 0.0;
    int64_t seen = 0;
    for (int row = 0; row < height; ++row) {
        std::memcpy(line.data(), y + row * yStride, (size_t)width * sizeof(Sample));
        put(out.y, width);
        if (row % 4 == 0) for (int x = 0; x < width; x += 4, ++seen) sum += line[x];
    }
    out.light = (sum / (double)std::max<int64_t>(1, seen) / (double)(1 << (out.bits - 8)) - black) / (white - black);
    for (int row = 0; row < ch; ++row) {
        if (!cr) {
            std::memcpy(line.data(), cb + row * cbStride, (size_t)cw * 2 * sizeof(Sample));
        } else {
            const auto *u = reinterpret_cast<const Sample *>(cb + row * cbStride);
            const auto *v = reinterpret_cast<const Sample *>(cr + row * crStride);
            for (int x = 0; x < cw; ++x) {
                line[x * 2] = u[x];
                line[x * 2 + 1] = v[x];
            }
        }
        put(out.c, cw * 2);
    }
}

/// What goes behind the pictures: when each was, in seconds, and what they have in common.
inline bool addFacts(NPZFile &file, const std::vector<float> &times, const FilmPicture &like, const std::string &film) {
    auto add = [&](const char *name, const char *kind, const std::string &shape, const void *values, size_t bytes) {
        return file.add(name, NPZFile::pack(detail::makeNPY(kind, shape, static_cast<const uint8_t *>(values), bytes)));
    };
    const int32_t bits = like.bits, matrix = like.matrix;
    const uint8_t full = like.full ? 1 : 0;
    const std::vector<uint32_t> letters(film.begin(), film.end());
    return add("t.npy", "<f4", "(" + std::to_string(times.size()) + ",)", times.data(), times.size() * 4) &&
           add("bits.npy", "<i4", "()", &bits, 4) && add("full.npy", "|b1", "()", &full, 1) && add("matrix.npy", "<i4", "()", &matrix, 4) &&
           add("film.npy", ("<U" + std::to_string(letters.size())).c_str(), "()", letters.data(), letters.size() * 4);
}

struct Summary {
    std::string film;
    int pairs = 0;
    float meanLike = 0.f;
    bool drawn = false;
    bool valid = false;
};

// Inspects a saved .npz file (ours or Python frames.py's) without loading the pixel arrays into memory.
inline Summary readNPZSummary(const std::vector<uint8_t> &zip, const InflateFn &inflate = nullptr) {
    Summary out;
    if (zip.size() < 22) return out;
    size_t eocd = zip.size() - 22;
    const size_t minPos = zip.size() > 65557 ? zip.size() - 65557 : 0;
    bool found = false;
    for (size_t pos = eocd;; --pos) {
        if (detail::get32(zip.data() + pos) == 0x06054b50u) { eocd = pos; found = true; break; }
        if (pos == minPos) break;
    }
    if (!found) return out;

    const uint16_t count = detail::get16(zip.data() + eocd + 10);
    const uint32_t cdOffset = detail::get32(zip.data() + eocd + 16);
    if (cdOffset >= zip.size()) return out;

    auto extractEntry = [&](uint16_t method, uint32_t compSize, uint32_t rawSize, uint32_t localOff,
                            std::vector<uint8_t> &raw) -> bool {
        if (localOff + 30 > zip.size() || detail::get32(zip.data() + localOff) != 0x04034b50u) return false;
        const uint16_t nLen = detail::get16(zip.data() + localOff + 26);
        const uint16_t eLen = detail::get16(zip.data() + localOff + 28);
        const size_t dataOff = (size_t)localOff + 30 + nLen + eLen;
        if (dataOff + compSize > zip.size()) return false;
        if (method == 0) {
            raw.assign(zip.begin() + dataOff, zip.begin() + dataOff + compSize);
            return true;
        }
        if (method == 8 && inflate) return inflate(zip.data() + dataOff, compSize, rawSize, raw);
        return false;
    };

    auto parseNPYHeader = [](const std::vector<uint8_t> &raw, std::string &header, size_t &dataOff) -> bool {
        if (raw.size() < 10 || std::memcmp(raw.data(), "\x93NUMPY", 6) != 0) return false;
        const uint8_t major = raw[6];
        size_t hLen = 0;
        if (major == 1) {
            hLen = detail::get16(raw.data() + 8);
            dataOff = 10 + hLen;
        } else if (major == 2 && raw.size() >= 12) {
            hLen = detail::get32(raw.data() + 8);
            dataOff = 12 + hLen;
        } else {
            return false;
        }
        if (dataOff > raw.size()) return false;
        header.assign(reinterpret_cast<const char *>(raw.data() + (major == 1 ? 10 : 12)), hLen);
        return true;
    };

    size_t pos = cdOffset;
    bool sawLike = false;
    for (uint16_t idx = 0; idx < count; ++idx) {
        if (pos + 46 > zip.size() || detail::get32(zip.data() + pos) != 0x02014b50u) break;
        const uint16_t method = detail::get16(zip.data() + pos + 10);
        const uint32_t compSize = detail::get32(zip.data() + pos + 20);
        const uint32_t rawSize = detail::get32(zip.data() + pos + 24);
        const uint16_t nLen = detail::get16(zip.data() + pos + 28);
        const uint16_t eLen = detail::get16(zip.data() + pos + 30);
        const uint16_t cLen = detail::get16(zip.data() + pos + 32);
        const uint32_t localOff = detail::get32(zip.data() + pos + 42);
        if (pos + 46 + nLen > zip.size()) break;
        const std::string name(reinterpret_cast<const char *>(zip.data() + pos + 46), nLen);
        pos += 46 + nLen + eLen + cLen;

        if (name == "like.npy" || name == "film.npy" || name == "drawn.npy") {
            std::vector<uint8_t> raw;
            if (!extractEntry(method, compSize, rawSize, localOff, raw)) continue;
            std::string hdr;
            size_t dataOff = 0;
            if (!parseNPYHeader(raw, hdr, dataOff)) continue;

            if (name == "like.npy") {
                const size_t n = (raw.size() - dataOff) / 4;
                out.pairs = (int)n;
                double sum = 0.0;
                for (size_t i = 0; i < n; ++i) {
                    float v = 0.f;
                    std::memcpy(&v, raw.data() + dataOff + i * 4, 4);
                    sum += v;
                }
                out.meanLike = n > 0 ? (float)(sum / (double)n) : 0.f;
                sawLike = true;
            } else if (name == "drawn.npy" && dataOff < raw.size()) {
                out.drawn = raw[dataOff] != 0;
            } else if (name == "film.npy") {
                const size_t chars = (raw.size() - dataOff) / 4;
                out.film.clear();
                for (size_t i = 0; i < chars; ++i) {
                    const uint32_t cp = detail::get32(raw.data() + dataOff + i * 4);
                    if (cp == 0) break;
                    if (cp < 128) out.film.push_back((char)cp);
                }
            }
        }
    }
    out.valid = sawLike && out.pairs > 0;
    return out;
}

} // namespace hdrframes
