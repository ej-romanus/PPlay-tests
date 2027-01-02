// Puts the rows that NNEDI3 guessed between those that there are, and then all of it half a row further up, where the film is. The same for columns.
#define ZERO 0
#define HALF 0
#include "common.hlsl"

#if SOURCE == 1
Texture2D<float> picture : register(t8);
#else
Texture2DArray<float> images1 : register(t1);
#endif
Texture2DArray<float> guesses : register(t0);
#if END == 0
RWTexture2DArray<float> made : register(u0);
#else
RWTexture2D<float> made : register(u0);
#endif

// `places` are those of the larger picture.
static const float Between[4] = { 0.6188774, -0.1660114, 0.0597641, -0.0126302 };
static const int2 Before = COLUMNS ? int2(places.x >> 1, places.y) : int2(places.x, places.y >> 1);

float seen(int2 at, int by) {
#if COLUMNS
    int place = at.x + by;
    const bool is_guess = place & 1;
    const int2 from = clamp(int2(place >> 1, at.y), 0, Before - 1);
#else
    int place = at.y + by;
    const bool is_guess = place & 1;
    const int2 from = clamp(int2(at.x, place >> 1), 0, Before - 1);
#endif
#if SOURCE == 1
    const float there = picture.Load(int3(from, 0));
#else
    const float there = images1.Load(int4(from, 0, 0));
#endif
    return is_guess ? guesses.Load(int4(from, 0, 0)) : there;
}

[numthreads(8, 8, 1)]
void main(uint3 group : SV_GroupID, uint3 thread : SV_GroupThreadID) {
    const int2 at = int2(group.xy) * 8 + int2(thread.xy);
    if (any(at >= places)) return;
    const float one = seen(at, -1), two = seen(at, 0);
    float sum = (one + two) * Between[0];
    [unroll] for (int k = 1; k < 4; k++) sum += Between[k] * (seen(at, -1 - k) + seen(at, k));
    sum = lerp(sum, clamp(sum, min(one, two), max(one, two)), 0.8);
#if END == 0
    made[uint3(at, 0)] = sum;
#else
    made[at] = sum;
#endif
}
