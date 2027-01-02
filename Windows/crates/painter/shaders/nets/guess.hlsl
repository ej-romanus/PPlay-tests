// NNEDI3 guesses the dot between two rows, or two columns, from the 8x4 around it. Each neuron has a guess and says how much it counts here. Its weights
// add up to nothing, so it can see the dots without their average.
#define ZERO 0
#include "common.hlsl"

cbuffer Weights : register(b1) { float4 weights[NEURONS / 4 * 66]; };
#if SOURCE == 1
Texture2D<float> picture : register(t8);
#else
Texture2DArray<float> images0 : register(t0);
#endif
RWTexture2DArray<float> made : register(u0);

float seen(int2 at) {
    at = clamp(at, 0, places - 1);
#if SOURCE == 1
    return picture.Load(int3(at, 0));
#else
    return images0.Load(int4(at, 0, 0));
#endif
}

[numthreads(8, 8, 1)]
void main(uint3 group : SV_GroupID, uint3 thread : SV_GroupThreadID) {
    const int2 at = int2(group.xy) * 8 + int2(thread.xy);
    if (any(at >= places)) return;
    float4 v[8];
    float sum = 0, squares = 0;
    [unroll] for (int i = 0; i < 8; i++) {
#if COLUMNS
        const int2 from = at + int2((i >> 1) - 1, (i & 1) * 4 - 3);
        v[i] = float4(seen(from), seen(from + int2(0, 1)), seen(from + int2(0, 2)), seen(from + int2(0, 3)));
#else
        const int2 from = at + int2(i - 3, -1);
        v[i] = float4(seen(from), seen(from + int2(0, 1)), seen(from + int2(0, 2)), seen(from + int2(0, 3)));
#endif
        sum += dot(v[i], 1.0);
    }
    const float mean = sum / 32;
    [unroll] for (int j = 0; j < 8; j++) { v[j] -= mean; squares += dot(v[j], v[j]); }
    const float spread = sqrt(squares / 32);
    // Nothing to guess where all is the same.
    if (spread < 3.5e-4) { made[uint3(at, 0)] = mean; return; }
    num4 s[8];
    [unroll] for (int k = 0; k < 8; k++) s[k] = num4(v[k] / spread);
    float guessed = 0, all_of_them = 0;
    [loop] for (uint n = 0; n < NEURONS / 4; n++) {
        const uint w = n * 64, b = NEURONS / 4 * 64 + n * 2;
        num4 counts = num4(weights[b]), guesses = num4(weights[b + 1]);
        [unroll] for (uint q = 0; q < 8; q++) {
            const uint c = w + q * 8, g = c + 4;
            counts += num4(weights[c]) * s[q].x + num4(weights[c + 1]) * s[q].y + num4(weights[c + 2]) * s[q].z + num4(weights[c + 3]) * s[q].w;
            guesses += num4(weights[g]) * s[q].x + num4(weights[g + 1]) * s[q].y + num4(weights[g + 2]) * s[q].z + num4(weights[g + 3]) * s[q].w;
        }
        const float4 c = exp(float4(counts));
        all_of_them += dot(c, 1.0);
        guessed += dot(c, float4(guesses / (1.0 + abs(guesses))));
    }
    made[uint3(at, 0)] = saturate(mean + 5 * guessed / all_of_them * spread);
}
